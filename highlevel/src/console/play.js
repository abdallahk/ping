// The Highlevel console: the play button. A dry run of one entry point, played
// back over its workflow: which cards were reached, what each did, where it
// ended. `highlevel try` does the playing, in memory: nothing is written, sent
// or started.
'use strict';

const STATUS_WORDS = { 200: t('OK'), 201: t('Created'), 204: t('No content'), 401: t('Not signed in'), 403: t('Not allowed'), 404: t('Not found'), 409: t('Refused'), 422: t('Validation failed'), 429: t('Too many requests'), 500: t('Server error: the code would throw') };
const REGION_WORDS = { entered: t('running'), done: t('done'), undone: t('its writes are undone'), failed: t('failed'), queued: t('handed to the queue'), dropped: t('never started'), sent: t('sent'), skipped: t('skipped') };

const runs = () => (S.runs || (S.runs = {}));
const runOf = (id) => runs()[id] || (runs()[id] = { args: {}, result: null, error: null, form: null, shown: 0, busy: false, timer: null });
const entryItem = (id) => entryGroups().flatMap((g) => g.items).find((item) => item.id === id);
const playOn = (item) => !!(S.drawer && S.drawer.type === 'play' && S.drawer.item === item.id);

/// What `highlevel try` is asked to play.
function entryText(play, args) {
  const id = args.id == null ? '' : String(args.id);
  if (play.kind === 'job') return 'job ' + play.job;
  if (play.kind === 'command') return 'command ' + play.command + (args.queue ? ' --queue' : '');
  if (play.kind === 'schedule') return 'schedule';
  if (play.kind === 'event') return 'event ' + play.event + (id ? ' ' + id : '');
  return play.method + ' ' + (id ? play.path.replace(/\{[^}]+\}/, id) : play.path);
}

/// How a run ended, in a word, and whether that is good news.
function endOf(result, item) {
  const o = result.outcome || {};
  if (o.kind === 'command') return { text: t('exit {code}', { code: o.exit }), tone: o.exit === 0 ? 'ok' : 'bad', words: String(o.output || o.message || '').trim() };
  if (o.kind === 'schedule') {
    const due = o.due || [];
    const mine = item && item.play.kind === 'schedule' ? taskName(result, item.play) : null;
    const others = due.map((name) => dueText(result, name)).join('; ');
    if (!due.length) return { text: t('nothing due'), tone: 'no', words: t('Nothing is due in that minute.') };
    if (mine && !due.includes(mine)) return { text: t('not due'), tone: 'no', words: t('This one is not due in that minute: {tasks} is.', { tasks: others }) };
    return { text: t('due'), tone: 'ok', words: t('Due: {tasks}.', { tasks: others }) };
  }
  if (o.kind === 'response') return { text: String(o.status), tone: o.status >= 500 ? 'bad' : o.status >= 400 ? 'no' : 'ok', words: STATUS_WORDS[o.status] || '' };
  if (o.kind === 'failed') return { text: t('failed'), tone: o.broke ? 'bad' : 'no', words: o.message || '' };
  if (o.kind === 'returned') return { text: t('gave back'), tone: 'ok', words: o.shown || '' };
  return { text: t('done'), tone: 'ok', words: '' };
}

// ---------------------------------------------------------------- playing

async function playEntry(item, args) {
  const run = runOf(item.id);
  if (run.busy) return;
  if (args) run.args = args;
  clearInterval(run.timer);
  run.timer = null;
  run.busy = true;
  const pressed = document.querySelector('#' + item.id + ' .play');
  if (pressed) pressed.classList.add('busy');
  if (item.play.kind === 'schedule' && !run.args.now) {
    const next = await nextDueOf(item.play, run);
    if (next) run.args.now = next;
  }
  const sent = { entry: entryText(item.play, run.args) };
  for (const key of ['as', 'data', 'records', 'pretend', 'now']) {
    if (run.args[key] != null && run.args[key] !== '') sent[key] = run.args[key];
  }
  let answer;
  try {
    answer = await tool('try', sent);
  } catch (e) {
    answer = { ok: false, text: t('The console is not answering. Is `highlevel console` still running?') };
  }
  run.busy = false;
  if (answer.ok && answer.data && answer.data.trace) {
    run.result = answer.data;
    run.error = null;
    run.form = null;
    run.shown = 0;
  } else {
    // A scenario that cannot be played at all: the run before it stays on the board.
    run.error = problems(answer)[0].text;
  }
  openPanel('play', { item: item.id }, item.id);
  if (!run.error) playback(item.id);
}

/// Light the cards up one after another, in the order things happened.
function playback(id) {
  const run = runs()[id];
  if (!run || !run.result) return;
  const total = run.result.trace.length;
  const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  clearInterval(run.timer);
  run.timer = null;
  if (still || total < 2) {
    run.shown = total;
    repaint(id);
    return;
  }
  // About two seconds, however long the run: a long one moves several steps at a time.
  const stride = Math.ceil(total / 60);
  const every = Math.max(35, Math.min(130, 2200 / Math.ceil(total / stride)));
  run.shown = 0;
  repaint(id);
  run.timer = setInterval(() => {
    run.shown = Math.min(total, run.shown + stride);
    if (run.shown >= total) {
      clearInterval(run.timer);
      run.timer = null;
    }
    repaint(id);
  }, every);
}

function repaint(id) {
  const article = document.getElementById(id);
  const run = runs()[id];
  if (article && run && run.result) paintRun(article, run);
}

function clearRun(id) {
  const run = runs()[id];
  if (run) clearInterval(run.timer);
  delete runs()[id];
  if (S.drawer && S.drawer.type === 'play' && S.drawer.item === id) S.drawer = null;
  redrawDrawer();
  render();
}

/// The entries changed: what was played may no longer be how the app works.
function forgetRuns() {
  for (const run of Object.values(runs())) {
    clearInterval(run.timer);
    run.timer = null;
    run.result = null;
    run.form = null;
    run.error = null;
  }
}

// ---------------------------------------------------------------- the run over the cards

function ranLine(state, text, times, all) {
  return h('div', { class: 'ran', title: all && all.length > 1 ? all.join('\n') : null },
    h('i', { class: 'ran-mark' }), h('span', { class: 'ran-text' }, text), times > 1 && h('b', { class: 'ran-times' }, '×' + times));
}

/// Mark every card with what the run did there, up to as far as it has been played.
function paintRun(article, run) {
  const trace = run.result.trace || [];
  const shown = Math.min(run.shown, trace.length);
  for (const el of article.querySelectorAll('.ran')) el.remove();
  for (const el of article.querySelectorAll('[data-ran]')) el.removeAttribute('data-ran');
  article.classList.add('played');
  article.dataset.played = shown >= trace.length ? 'done' : 'playing';

  const places = new Map();
  for (const el of article.querySelectorAll('[data-at]')) {
    for (const key of el.dataset.at.split(' ')) {
      if (!places.has(key)) places.set(key, []);
      places.get(key).push(el);
    }
  }
  const told = new Map();
  const tell = (el, event, text) => {
    const was = told.get(el) || { times: 0, all: [], given: null, how: '' };
    if (event.state === 'entered') {
      was.times += 1;
      was.given = event.given || [];
      was.how = event.how || '';
    } else if (!el.classList.contains('region')) {
      was.times += 1;
    }
    was.state = event.state;
    was.text = text;
    if (text) was.all.push(event.round ? t('round {round}: {text}', { round: event.round, text }) : text);
    told.set(el, was);
  };

  // The way in is where it starts: it is reached whenever anything is.
  if (shown > 0 && !trace.some((event) => event.at === 'trigger')) for (const el of places.get('trigger') || []) tell(el, { state: 'done' }, '');
  for (const event of trace.slice(0, shown)) {
    for (const el of places.get(event.at) || []) {
      if (el.classList.contains('fork')) {
        // An `if`: the branch that was taken is the one that is lit.
        const taken = event.branch && el.querySelector(':scope > .region[data-branch="' + event.branch + '"]');
        const then = el.querySelector(':scope > .region[data-branch="then"]');
        if (taken) tell(taken, { state: 'done' }, event.branch === 'then' ? t('it is so') : t('it is not so'));
        else if (then) tell(then, { state: event.state === 'failed' ? 'failed' : 'skipped' }, event.state === 'failed' ? event.result : t('it is not so: passed over'));
      } else if (el.classList.contains('region')) {
        const was = told.get(el) || {};
        const given = event.state === 'entered' ? event.given || [] : was.given || [];
        const how = event.state === 'entered' ? event.how || '' : was.how || '';
        let text = event.result || REGION_WORDS[event.state] || event.state;
        if (!event.result && event.state === 'done' && event.kind) text = [t('done'), how, given.length ? t('given {values}', { values: t.join(given) }) : ''].filter(Boolean).join(' · ');
        if (event.state === 'entered') text = [t('running'), how, given.length ? t('given {values}', { values: t.join(given) }) : ''].filter(Boolean).join(' · ');
        tell(el, event, text);
      } else {
        tell(el, event, event.result || '');
      }
    }
  }
  for (const [el, was] of told) {
    el.dataset.ran = was.state;
    if (!was.text && was.times < 2) continue;
    const line = ranLine(was.state, was.text || REGION_WORDS[was.state] || was.state, was.times, was.all);
    if (el.classList.contains('region')) el.querySelector(':scope > .region-head').append(line);
    else el.append(line);
  }
}

/// The play button of a workflow, and how its last dry run ended.
function PlayCap(item) {
  if (!item.play) return null;
  const run = runs()[item.id];
  const end = run && run.result ? endOf(run.result, item) : null;
  return [
    h('button', { class: 'play' + (run && run.busy ? ' busy' : ''), type: 'button', title: t('Dry run: play it on sample records. Nothing is written, sent or started.'), 'aria-label': t('Dry run: {name}', { name: item.title }),
      onclick: (e) => { e.stopPropagation(); playEntry(item); } }, h('i', { class: 'tri' })),
    end && h('button', { class: 'ran-chip tone-' + end.tone, type: 'button', title: end.words ? t('Open the dry run: {outcome}', { outcome: end.words }) : t('Open the dry run'), onclick: (e) => { e.stopPropagation(); openPanel('play', { item: item.id }, item.id); } }, end.text),
    end && h('button', { class: 'ran-clear', type: 'button', title: t('Clear the dry run'), 'aria-label': t('Clear the dry run'), onclick: (e) => { e.stopPropagation(); clearRun(item.id); } }, '×'),
  ];
}

// ---------------------------------------------------------------- the scenario

/// The option of `highlevel try` a part of the scenario is, beside its name.
const Opt = (name) => h('code', { class: 'opt', title: 'highlevel try ' + name }, name);

const asText = (value) => (value == null ? '' : typeof value === 'string' ? value : JSON.stringify(value));

/// What is typed, as the value that is sent: a number for a number, a list for a list.
function sentValue(text, type) {
  const t = String(text).trim();
  if (t === '') return undefined;
  if (type === 'boolean' && (t === 'true' || t === 'false')) return t === 'true';
  if (/^(integer|decimal|money|id|\w+ id)$/.test(type || '') && /^-?\d+(\.\d+)?$/.test(t)) return Number(t);
  // Tags are typed as words with commas between them.
  if (type === 'tags' && !t.startsWith('[')) return t.split(',').map((x) => x.trim()).filter(Boolean);
  if (/^[[{]/.test(t)) {
    try { return JSON.parse(t); } catch (e) { /* sent as it is typed */ }
  }
  return text;
}

function recordLabel(model, row) {
  const by = model === 'User' ? 'name' : nameField(model);
  const name = by !== 'id' && row[by] != null ? ' ' + row[by] : '';
  return '#' + row.id + name;
}

/// The scenario as it can be changed: what the last run was played with.
function formOf(item, run) {
  if (run.form) return run.form;
  const r = run.result;
  const sc = (r && r.scenario) || {};
  const form = { as: '', id: '', data: {}, pretend: {}, now: run.args.now || '', records: null, queue: !!run.args.queue };
  if (item.play.kind === 'http') form.as = run.args.as || (sc.as ? String(sc.as.id) : 'guest');
  form.id = run.args.id != null && run.args.id !== '' ? String(run.args.id) : r && r.entry.id != null ? String(r.entry.id) : '';
  const typeOf = (name) => (((r && r.entry.inputs) || []).find((i) => i.name === name) || {}).type;
  for (const [name, value] of Object.entries(sc.data || {})) {
    if (item.play.kind === 'event' && name === 'id') continue;
    // A command's options are chosen by themselves, not typed.
    if (item.play.kind === 'command' && name.startsWith('--')) continue;
    form.data[name] = typeOf(name) === 'tags' && Array.isArray(value) && value.every((x) => typeof x === 'string' && !x.includes(',')) ? value.join(', ') : asText(value);
  }
  for (const p of (r && r.pretended) || []) {
    const given = run.args.pretend && p.function in run.args.pretend ? run.args.pretend[p.function] : p.returns;
    form.pretend[p.function] = given === undefined ? '' : JSON.stringify(given);
  }
  for (const [name, value] of Object.entries(run.args.pretend || {})) {
    if (!(name in form.pretend)) form.pretend[name] = JSON.stringify(value);
  }
  run.form = form;
  return form;
}

/// Read the form into what is played, or say what is wrong with it.
function argsOf(item, run) {
  const form = formOf(item, run);
  const r = run.result;
  const inputs = (r && r.entry.inputs) || [];
  const args = {};
  if (item.play.kind === 'http' && form.as) args.as = form.as;
  if (item.play.record && form.id !== '') args.id = form.id;
  if (item.play.kind === 'command' && form.queue) args.queue = true;
  if (r && item.play.kind !== 'command' && item.play.kind !== 'schedule') {
    const data = {};
    for (const [name, text] of Object.entries(form.data)) {
      const input = inputs.find((i) => i.name === name);
      const value = sentValue(text, input ? input.type : 'any');
      if (value !== undefined) data[name] = value;
    }
    args.data = data;
  }
  const pretend = {};
  for (const [name, text] of Object.entries(form.pretend)) {
    if (String(text).trim() === '') continue;
    try { pretend[name] = JSON.parse(text); } catch (e) { pretend[name] = text; }
  }
  if (Object.keys(pretend).length) args.pretend = pretend;
  if (form.now.trim()) args.now = form.now.trim();
  if (form.records != null) {
    try {
      args.records = JSON.parse(form.records);
    } catch (e) {
      return { error: t('The records are not JSON: {error}', { error: e.message }) };
    }
  } else if (run.args.records) {
    args.records = run.args.records;
  }
  return { args };
}

function InputControl(input, form, records) {
  const set = (v) => { form.data[input.name] = v; };
  const value = form.data[input.name] == null ? '' : form.data[input.name];
  const more = { 'data-input': input.name };
  const withOdd = (options) => (value !== '' && !options.some((o) => String(o[0]) === String(value)) ? [...options, [value, value]] : options);
  if (input.values) return select(value, withOdd([['', t('Not sent')], ...input.values.map((v) => [v, v])]), set, more);
  if (input.type === 'boolean') return select(value, withOdd([['', t('Not sent')], ['true', t('Yes')], ['false', t('No')]]), set, more);
  const of = /^(\w+) id$/.exec(input.type || '');
  if (of && records[of[1]]) return select(value, withOdd([['', t('Not sent')], ...records[of[1]].map((row) => [String(row.id), recordLabel(of[1], row)])]), set, more);
  // What each kind is typed as: a file by its name, pairs as JSON.
  const hint = { tags: t('new, sale'), keyvalue: '{"color": "Oak"}', file: 'guide.pdf', image: 'photo.jpg', richtext: '<p>Formatted text</p>' }[input.type] || input.type;
  return input.type === 'longtext' || input.type === 'richtext'
    ? h('textarea', { rows: 2, spellcheck: 'false', placeholder: input.type === 'richtext' ? hint : null, oninput: (e) => set(e.target.value), ...more }, value)
    : h('input', { type: 'text', value, spellcheck: 'false', autocomplete: 'off', placeholder: hint, oninput: (e) => set(e.target.value), ...more });
}

function ScenarioForm(item, run) {
  const r = run.result;
  const form = formOf(item, run);
  const sc = (r && r.scenario) || {};
  const records = sc.records || {};
  const play = item.play;
  const inputs = [...((r && r.entry.inputs) || [])].filter((i) => !(play.kind === 'event' && i.name === 'id') && !(play.kind === 'command' && i.name.startsWith('--')));
  for (const name of Object.keys(form.data)) if (!inputs.some((i) => i.name === name)) inputs.push({ name, type: 'any', required: false });
  const rows = (records[play.model] || []).map((row) => [String(row.id), recordLabel(play.model, row)]);
  const known = rows.some((o) => o[0] === form.id);
  const which = play.record && r && [...rows, ...(play.kind === 'http' ? [['0', t('One that does not exist')]] : []), ...(form.id && form.id !== '0' && !known ? [[form.id, '#' + form.id]] : [])];
  const pretended = Object.keys(form.pretend);
  const why = (name) => ((r && r.pretended) || []).find((p) => p.function === name);
  return h('div', { class: 'scenario' },
    play.kind === 'http' && r && field([t('Who calls'), Opt('--as')], select(form.as, [...(sc.users || []).map((u) => [String(u.id), u.name]), ['guest', t('Nobody: no token is sent')]], (v) => { form.as = v; }, { 'data-scenario': 'as' })),
    play.kind === 'command' && field(t('How it is run'), select(form.queue ? 'queue' : '', [['', t('In place, as the command runs it')], ['queue', t('Handed to a queue worker: --queue')]], (v) => { form.queue = v === 'queue'; redrawDrawer(); }, { 'data-scenario': 'queue' }),
      code(commandLine(play.command) + (form.queue ? ' --queue' : ''))),
    which && field(play.kind === 'event' ? t('Which {model} it happens to', { model: lower(play.model) }) : t('Which {model}', { model: lower(play.model) }), select(form.id, which, (v) => { form.id = v; }, { 'data-scenario': 'id' })),
    inputs.length ? h('div', { class: 'sent' },
      h('div', { class: 'field-label' }, play.kind === 'http' ? (r.entry.method === 'GET' ? t('What is asked: the query string') : t('What is sent: the request body')) : t('What it is given: its arguments'), Opt('--data')),
      inputs.map((input) => h('label', { class: 'sent-row' },
        h('span', { class: 'sent-name' }, input.name, input.required && h('i', { class: 'req' }, '*')),
        InputControl(input, form, records))),
      h('span', { class: 'hint' }, t('Exactly this is sent: what is left empty is left out.'))) : null,
    pretended.length ? h('div', { class: 'sent' },
      h('div', { class: 'field-label' }, t('What stands in for code that cannot run: its stubs'), Opt('--pretend')),
      pretended.map((name) => h('label', { class: 'sent-row' },
        h('span', { class: 'sent-name mono' }, name, why(name) && why(name).times > 1 ? ' ×' + why(name).times : ''),
        h('input', { type: 'text', value: form.pretend[name], spellcheck: 'false', autocomplete: 'off', placeholder: t('what it returns, as JSON'), 'data-pretend': name, oninput: (e) => { form.pretend[name] = e.target.value; } }))),
      h('span', { class: 'hint' }, t('Code written by hand, and reads of the cache, the network and files, are not run. Say what each gives back.'))) : null,
    play.kind === 'schedule'
      ? field([t('At what minute, in UTC'), Opt('--now')], h('input', { type: 'text', value: form.now, spellcheck: 'false', autocomplete: 'off', placeholder: t('the next minute it is due'), 'data-scenario': 'now', oninput: (e) => { form.now = e.target.value; } }),
        [t('Every task due in that minute runs, each read on the clock of its own time zone. Left empty, the next minute this one is due.'), localText(run, form.now)])
      : field([t('At what moment'), Opt('--now')], h('input', { type: 'text', value: form.now, spellcheck: 'false', autocomplete: 'off', placeholder: sc.now || '2026-03-14 09:30', 'data-scenario': 'now', oninput: (e) => { form.now = e.target.value; } })),
    r && h('details', { class: 'more' }, h('summary', {}, t('The records it starts from'), Opt('--records')),
      h('p', { class: 'hint' }, t('Three sample records of every model, and a user for every role. Change them to set the scene: a relation is the id it points to.')),
      h('textarea', { class: 'records mono', rows: 12, spellcheck: 'false', 'data-scenario': 'records', oninput: (e) => { form.records = e.target.value; } }, form.records != null ? form.records : JSON.stringify(records, null, 2))));
}

// ---------------------------------------------------------------- what happened

const Json = (value) => h('pre', { class: 'json' }, JSON.stringify(value, null, 2));

function OutcomeBox(result, item) {
  const o = result.outcome || {};
  const e = result.entry || {};
  const end = endOf(result, item);
  const who = result.scenario && result.scenario.as;
  const queued = !!(result.scenario && result.scenario.data && result.scenario.data['--queue']);
  const asked = e.kind === 'http' ? [h('b', { class: 'method m-' + String(e.method).toLowerCase() }, e.method), ' ', h('span', { class: 'path' }, e.address)]
    : e.kind === 'event' ? [moment(e.on, 'recordIs', { record: e.model + ' #' + e.id })]
      : e.kind === 'command' ? t('{command} is run', { command: h('span', { class: 'path' }, commandLine(e.command) + (queued ? ' --queue' : '')) })
        : e.kind === 'schedule' ? [t('The scheduler, at {time} UTC', { time: String(e.at || '').slice(0, 16) })]
          : [t('{name} is started', { name: e.job || e.action || '' })];
  return h('div', { class: 'outcome tone-' + end.tone },
    h('div', { class: 'outcome-asked' }, asked, e.kind === 'http' && h('span', { class: 'muted' }, who ? ' ' + t('as {name}', { name: who.name }) : ' ' + t('with no token'))),
    h('div', { class: 'outcome-end' }, h('b', { class: 'outcome-status' }, o.kind === 'response' ? o.status : title(end.text)), h('span', {}, o.kind === 'command' ? (o.exit === 0 ? t('It succeeds.') : t('It fails.')) : o.kind === 'response' ? end.words : o.kind === 'failed' && !o.broke && o.status ? end.words + ' (' + o.status + ')' : end.words)),
    o.kind === 'command' && (o.output || o.message) && h('pre', { class: 'json' }, String(o.output || o.message).replace(/\n$/, '')),
    typeof o.broke === 'string' && h('p', { class: 'outcome-broke' }, o.broke),
    o.broke === true && h('p', { class: 'outcome-broke' }, t('The code would throw here, and the job or action would fail.')),
    o.kind === 'response' && (o.body == null ? h('p', { class: 'muted' }, t('No body.')) : Json(o.body)),
    o.kind === 'returned' && o.value != null && typeof o.value === 'object' && Json(o.value));
}

function changeText(changes) {
  return t.join(Object.entries(changes || {}).map(([name, pair]) => name + ' ' + asText(pair[0] == null ? t('nothing') : pair[0]) + ' → ' + asText(pair[1] == null ? t('nothing') : pair[1])));
}

function Effects(result) {
  const fx = result.effects || {};
  const li = (kind, undone, ...kids) => h('li', { class: 'fx fx-' + kind + (undone ? ' undone' : '') }, h('i', { class: 'glyph' }), h('div', {}, kids));
  const rows = [];
  for (const w of fx.writes || []) {
    const record = lower(w.model) + ' #' + w.id;
    const verb = { created: t('Stores {record}', { record }), updated: t('Changes {record}', { record }), deleted: t('Deletes {record}', { record }) }[w.what] || w.what + ' ' + record;
    rows.push(li('write', w.undone, h('b', {}, verb), w.what === 'updated' && h('span', { class: 'mono' }, ' ' + changeText(w.changes)),
      w.what === 'created' && w.record && h('details', { class: 'more' }, h('summary', {}, t('the record')), Json(w.record)),
      w.undone && h('span', { class: 'fx-note bad' }, t('undone: the transaction was rolled back'))));
  }
  for (const note of fx.told || []) {
    const dropped = note.state === 'dropped';
    const channels = (note.via || []).map((v) => (v === 'mail' ? t('by mail') : t('kept in the app'))).reduce((a, b) => (a ? t('{a} and {b}', { a, b }) : b), '');
    rows.push(li('tell', dropped, h('b', {}, t('Tells {who}', { who: String(note.to).replace(/^\w+ #\d+ \((.*)\)$/, '$1') })), ' ', h('span', { class: 'muted' }, t('{notification}, {channels}', { notification: note.notification, channels })),
      note.subject && h('div', { class: 'mail' }, h('div', { class: 'mail-subject' }, note.subject), (note.lines || []).map((line) => h('p', {}, line)), note.action && h('p', {}, h('span', { class: 'mail-button' }, note.action.text), ' ', h('span', { class: 'muted mono' }, note.action.url))),
      note.data && Object.keys(note.data).length ? h('div', { class: 'mono muted' }, JSON.stringify(note.data)) : null,
      dropped && h('span', { class: 'fx-note bad' }, t('never sent: the writes were undone'))));
  }
  for (const j of fx.jobs || []) {
    const bad = j.state !== 'done';
    rows.push(li('start', j.state === 'dropped', h('b', {}, t('Runs {job}', { job: j.job })), ' ', h('span', { class: 'muted' }, [j.how, (j.given || []).length ? t('given {values}', { values: t.join(j.given) }) : ''].filter(Boolean).join(', ')),
      bad && h('span', { class: 'fx-note bad' }, (j.state === 'failed' ? t('fails: {message}', { message: j.message || j.state }) : j.message || j.state) + (j.retries ? ' ' + t.n(j.retries, 'It would be tried {n} times.', 'It would be tried {n} times.') : ''))));
  }
  for (const l of fx.logs || []) rows.push(li('log', false, h('b', {}, t('Logs')), ' ', h('span', { class: 'muted' }, l.level + ' '), '“' + l.message + '”'));
  for (const o of (fx.other || []).filter((x) => x.request)) rows.push(li('other', false, h('b', {}, t('Sends')), ' ', h('span', { class: 'mono' }, o.request.method + ' ' + o.request.url), h('span', { class: 'fx-note' }, t('not sent: a reply is stood in for'))));
  for (const o of (fx.other || []).filter((x) => !x.request)) rows.push(li('other', false, h('b', {}, t('Calls')), ' ', h('span', { class: 'mono' }, o.function + '(' + (o.args || []).map(asText).join(', ') + ')'), o.native && h('span', { class: 'fx-note' }, t('written by hand: not run here'))));
  return rows.length ? h('ul', { class: 'fxs' }, rows) : para(t('Nothing is written, sent or started.'));
}

/// The run as a list, every round of every loop: a line leads to its card.
function TraceList(item, result) {
  const go = (at) => {
    const article = document.getElementById(item.id);
    const el = article && [...article.querySelectorAll('[data-at]')].find((x) => x.dataset.at.split(' ').includes(at));
    if (el) focusOn(el);
  };
  return h('ol', { class: 'trace' }, (result.trace || []).map((event) => {
    const depth = Math.min(4, (event.at.match(/>/g) || []).length);
    const name = event.step || event.at.split('>').pop();
    const words = event.state === 'entered'
      ? [t('starts'), event.how, (event.given || []).length ? t('given {values}', { values: t.join(event.given) }) : ''].filter(Boolean).join(' · ')
      : event.result || (event.kind && event.kind !== 'gate' ? REGION_WORDS[event.state] : '') || '';
    return h('li', { class: 'trace-row', 'data-ran': event.state, style: 'padding-left:' + depth * 12 + 'px', onclick: () => go(event.at) },
      h('i', { class: 'ran-mark' }),
      h('span', { class: 'trace-step' + (event.kind === 'gate' || event.kind === 'trigger' || event.kind === 'answer' ? '' : ' mono') }, name, event.round && h('span', { class: 'trace-round' }, t('round {round}', { round: event.round }))),
      words && h('span', { class: 'trace-result' }, words));
  }));
}

DRAWERS.play = (d) => {
  const item = entryItem(d.item);
  if (!item || !item.play) return DRAWERS.missing();
  const run = runOf(item.id);
  const r = run.result;
  const again = () => {
    const read = argsOf(item, run);
    if (read.error) { showError([{ text: read.error }]); return; }
    showError(null);
    playEntry(item, read.args);
  };
  return {
    over: t('Dry run'),
    title: item.title,
    body: [
      para(t('Played in memory, on sample records. Nothing is written, sent or started, and the app does not have to be running.')),
      run.error && h('div', { class: 'refused' }, h('p', {}, t('It cannot be played like this:')), h('p', {}, run.error)),
      r && OutcomeBox(r, item),
      r && sec(t('What it would do'), Effects(r)),
      sec(r ? t('Try it another way') : t('The scenario'), ScenarioForm(item, run)),
      r && sec(t('Step by step'), TraceList(item, r)),
    ],
    foot: [
      button([h('i', { class: 'tri' }), r ? t('Play again') : t('Play')], again, 'primary play-again'),
      r && button(t('Watch it again'), () => playback(item.id), ''),
      button(t('Clear'), () => clearRun(item.id), 'quiet'),
    ],
  };
};

// ---------------------------------------------------------------- the scheduler's clock

/// The name the scheduler gives one of its tasks: by its place among them all.
function taskName(result, play) {
  const tasks = (result.entry && result.entry.tasks) || [];
  const at = tasks.findIndex((t) => t.job === play.job && t.when === play.when && (!play.timezone || t.timezone === play.timezone));
  return at < 0 ? null : 'highlevel:' + play.job + ':' + (at + 1);
}

/// A task that is due, as a person reads it: its job and its cadence.
function dueText(result, name) {
  const tasks = (result.entry && result.entry.tasks) || [];
  const task = tasks[Number((/:(\d+)$/.exec(name) || [])[1]) - 1];
  return task ? (task.timezone && task.timezone !== 'UTC' ? t('{job}, {when} in {zone}', { job: task.job, when: task.when, zone: task.timezone }) : t('{job}, {when}', { job: task.job, when: task.when })) : name;
}

const MONTH_NAMES = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
const WEEKDAY_NAMES = ['SUN', 'MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT'];

/// A cron expression as the dry run reads it (`src/dry/schedule.rs`): the
/// values each field names, whether the last day of the month is named, and
/// whether a day of the month and a weekday are both given, when either will do.
function parseCron(text) {
  const parts = String(text || '').trim().split(/\s+/);
  if (parts.length !== 5) return null;
  const [minute, hour, day, month, weekday] = parts;
  const any = (f) => f === '*' || f === '?';
  const bits = (field, low, high, names) => {
    const value = (t) => {
      const at = (names || []).indexOf(t.toUpperCase());
      const n = at >= 0 ? at + low : /^\d+$/.test(t) ? Number(t) : NaN;
      return n >= low && n <= high ? n : null;
    };
    const out = new Set();
    for (const part of field.split(',')) {
      const slash = part.indexOf('/');
      const range = slash < 0 ? part : part.slice(0, slash);
      const step = slash < 0 ? 1 : /^\d+$/.test(part.slice(slash + 1)) ? Number(part.slice(slash + 1)) : 0;
      if (step < 1) return null;
      let from;
      let to;
      if (range === '*' || range === '?') [from, to] = [low, high];
      else if (range.includes('-')) [from, to] = range.split('-', 2).map(value);
      else {
        from = value(range);
        to = step > 1 ? high : from;
      }
      if (from == null || to == null) return null;
      for (let n = from; n <= to; n += step) out.add(n);
    }
    return out;
  };
  const days = day.split(',');
  const last = days.some((p) => p.toUpperCase() === 'L');
  const dates = days.filter((p) => p.toUpperCase() !== 'L');
  const fields = [bits(minute, 0, 59), bits(hour, 0, 23), dates.length ? bits(dates.join(','), 1, 31) : new Set(), bits(month, 1, 12, MONTH_NAMES), bits(weekday, 0, 7, WEEKDAY_NAMES)];
  if (fields.some((f) => !f)) return null;
  // Sunday is 0 or 7.
  if (fields[4].has(7)) fields[4].add(0);
  return { fields, last, either: !any(day) && !any(weekday) };
}

const zoneClocks = {};

/// The clock of a time zone at a moment: its date, hour and minute.
function clockIn(zone, ms) {
  const format = zoneClocks[zone] || (zoneClocks[zone] = new Intl.DateTimeFormat('en-US', { timeZone: zone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' }));
  const p = Object.fromEntries(format.formatToParts(new Date(ms)).map((x) => [x.type, x.value]));
  const [year, month, day] = [Number(p.year), Number(p.month), Number(p.day)];
  return {
    month, day, hour: Number(p.hour) % 24, minute: Number(p.minute),
    weekday: new Date(Date.UTC(year, month - 1, day)).getUTCDay(),
    lastDay: new Date(Date.UTC(year, month, 0)).getUTCDate() === day,
  };
}

/// The first minute after `from` that a cron names on a zone's clock, within
/// a little over a year: whole days and hours that cannot be are stepped over.
function nextDue(cron, zone, from) {
  const c = parseCron(cron);
  if (!c) return null;
  try { clockIn(zone, from); } catch (e) { return null; }
  const [minutes, hours, dates, months, weekdays] = c.fields;
  const minute = 60000;
  const end = from + 400 * 86400000;
  for (let t = Math.floor(from / minute) * minute + minute; t < end;) {
    const k = clockIn(zone, t);
    const byDate = dates.has(k.day) || (c.last && k.lastDay);
    const byWeekday = weekdays.has(k.weekday);
    const day = months.has(k.month) && (c.either ? byDate || byWeekday : byDate && byWeekday);
    // To 23:00 first, not to midnight: a day the clocks change is an hour short or long.
    if (!day) t += (k.hour < 23 ? (23 - k.hour) * 60 - k.minute : 60 - k.minute) * minute;
    else if (!hours.has(k.hour)) t += (60 - k.minute) * minute;
    else if (!minutes.has(k.minute)) t += minute;
    else return t;
  }
  return null;
}

const utcText = (ms) => new Date(ms).toISOString().slice(0, 16).replace('T', ' ');

/// The next minute a schedule is due, in UTC, as the dry run takes a moment.
async function nextDueOf(play, run) {
  let answer;
  try { answer = await tool('schedule_list'); } catch (e) { return null; }
  const tasks = (answer.ok && answer.data && answer.data.schedules) || [];
  const task = tasks.find((t) => t.job === play.job && t.when === play.when && (!play.timezone || t.timezone === play.timezone));
  if (!task || task.paused) return null;
  run.task = task;
  const at = nextDue(task.cron, task.timezone || 'UTC', Date.now());
  return at == null ? null : utcText(at);
}

/// A minute in UTC on the clock of the schedule's own zone, when that is another.
function localText(run, now) {
  const task = run.task;
  const at = Date.parse(String(now || '').trim().replace(' ', 'T') + 'Z');
  if (!task || !task.timezone || task.timezone === 'UTC' || Number.isNaN(at)) return '';
  try {
    const k = clockIn(task.timezone, at);
    const pad = (n) => String(n).padStart(2, '0');
    return ' ' + t('In {zone} that is {day} {time}.', { zone: task.timezone, day: [t('Sunday'), t('Monday'), t('Tuesday'), t('Wednesday'), t('Thursday'), t('Friday'), t('Saturday')][k.weekday], time: pad(k.hour) + ':' + pad(k.minute) });
  } catch (e) {
    return '';
  }
}
