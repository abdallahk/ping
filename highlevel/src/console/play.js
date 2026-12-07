// The Highlevel console: the play button. A dry run of one entry point, played
// back over its workflow: which cards were reached, what each did, where it
// ended. `highlevel try` does the playing, in memory: nothing is written, sent
// or started.
'use strict';

const STATUS_WORDS = { 200: 'OK', 201: 'Created', 204: 'Done, with nothing to say', 401: 'Not signed in', 403: 'Not allowed', 404: 'No such record', 409: 'Refused', 422: 'What was sent does not fit', 429: 'Too many tries', 500: 'The code would throw' };
const REGION_WORDS = { entered: 'running', done: 'done', undone: 'its writes are undone', failed: 'failed', queued: 'handed to the queue', dropped: 'never started', sent: 'sent', skipped: 'skipped' };

const runs = () => (S.runs || (S.runs = {}));
const runOf = (id) => runs()[id] || (runs()[id] = { args: {}, result: null, error: null, form: null, shown: 0, busy: false, timer: null });
const entryItem = (id) => entryGroups().flatMap((g) => g.items).find((item) => item.id === id);
const playOn = (item) => !!(S.drawer && S.drawer.type === 'play' && S.drawer.item === item.id);

/// What `highlevel try` is asked to play.
function entryText(play, args) {
  const id = args.id == null ? '' : String(args.id);
  if (play.kind === 'job') return 'job ' + play.job;
  if (play.kind === 'event') return 'event ' + play.event + (id ? ' ' + id : '');
  return play.method + ' ' + (id ? play.path.replace(/\{[^}]+\}/, id) : play.path);
}

/// How a run ended, in a word, and whether that is good news.
function endOf(result) {
  const o = result.outcome || {};
  if (o.kind === 'response') return { text: String(o.status), tone: o.status >= 500 ? 'bad' : o.status >= 400 ? 'no' : 'ok', words: STATUS_WORDS[o.status] || '' };
  if (o.kind === 'failed') return { text: 'failed', tone: o.broke ? 'bad' : 'no', words: o.message || '' };
  if (o.kind === 'returned') return { text: 'gave back', tone: 'ok', words: o.shown || '' };
  return { text: 'done', tone: 'ok', words: '' };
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
  const sent = { entry: entryText(item.play, run.args) };
  for (const key of ['as', 'data', 'records', 'pretend', 'now']) {
    if (run.args[key] != null && run.args[key] !== '') sent[key] = run.args[key];
  }
  let answer;
  try {
    answer = await tool('try', sent);
  } catch (e) {
    answer = { ok: false, text: 'The console is not answering. Is `highlevel console` still running?' };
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
    if (text) was.all.push((event.round ? 'round ' + event.round + ': ' : '') + text);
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
        if (taken) tell(taken, { state: 'done' }, event.branch === 'then' ? 'it is so' : 'it is not so');
        else if (then) tell(then, { state: event.state === 'failed' ? 'failed' : 'skipped' }, event.state === 'failed' ? event.result : 'it is not so: passed over');
      } else if (el.classList.contains('region')) {
        const was = told.get(el) || {};
        const given = event.state === 'entered' ? event.given || [] : was.given || [];
        const how = event.state === 'entered' ? event.how || '' : was.how || '';
        let text = event.result || REGION_WORDS[event.state] || event.state;
        if (!event.result && event.state === 'done' && event.kind) text = ['done', how, given.length ? 'given ' + given.join(', ') : ''].filter(Boolean).join(' · ');
        if (event.state === 'entered') text = ['running', how, given.length ? 'given ' + given.join(', ') : ''].filter(Boolean).join(' · ');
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
  const end = run && run.result ? endOf(run.result) : null;
  return [
    h('button', { class: 'play' + (run && run.busy ? ' busy' : ''), type: 'button', title: 'Dry run: play it on sample records. Nothing is written, sent or started.', 'aria-label': 'Dry run: ' + item.title,
      onclick: (e) => { e.stopPropagation(); playEntry(item); } }, h('i', { class: 'tri' })),
    end && h('button', { class: 'ran-chip tone-' + end.tone, type: 'button', title: 'Open the dry run' + (end.words ? ': ' + end.words : ''), onclick: (e) => { e.stopPropagation(); openPanel('play', { item: item.id }, item.id); } }, end.text),
    end && h('button', { class: 'ran-clear', type: 'button', title: 'Clear the dry run', 'aria-label': 'Clear the dry run', onclick: (e) => { e.stopPropagation(); clearRun(item.id); } }, '×'),
  ];
}

// ---------------------------------------------------------------- the scenario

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
  const form = { as: '', id: '', data: {}, pretend: {}, now: run.args.now || '', records: null };
  if (item.play.kind === 'http') form.as = run.args.as || (sc.as ? String(sc.as.id) : 'guest');
  form.id = run.args.id != null && run.args.id !== '' ? String(run.args.id) : r && r.entry.id != null ? String(r.entry.id) : '';
  const typeOf = (name) => (((r && r.entry.inputs) || []).find((i) => i.name === name) || {}).type;
  for (const [name, value] of Object.entries(sc.data || {})) {
    if (item.play.kind === 'event' && name === 'id') continue;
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
  if (r) {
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
      return { error: 'The records are not JSON: ' + e.message };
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
  if (input.values) return select(value, withOdd([['', 'Not sent'], ...input.values.map((v) => [v, v])]), set, more);
  if (input.type === 'boolean') return select(value, withOdd([['', 'Not sent'], ['true', 'Yes'], ['false', 'No']]), set, more);
  const of = /^(\w+) id$/.exec(input.type || '');
  if (of && records[of[1]]) return select(value, withOdd([['', 'Not sent'], ...records[of[1]].map((row) => [String(row.id), recordLabel(of[1], row)])]), set, more);
  // What each kind is typed as: a file by its name, pairs as JSON.
  const hint = { tags: 'new, sale', keyvalue: '{"color": "Oak"}', file: 'guide.pdf', image: 'photo.jpg', richtext: '<p>Formatted text</p>' }[input.type] || input.type;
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
  const inputs = [...((r && r.entry.inputs) || [])].filter((i) => !(play.kind === 'event' && i.name === 'id'));
  for (const name of Object.keys(form.data)) if (!inputs.some((i) => i.name === name)) inputs.push({ name, type: 'any', required: false });
  const rows = (records[play.model] || []).map((row) => [String(row.id), recordLabel(play.model, row)]);
  const known = rows.some((o) => o[0] === form.id);
  const which = play.record && r && [...rows, ...(play.kind === 'http' ? [['0', 'One that does not exist']] : []), ...(form.id && form.id !== '0' && !known ? [[form.id, '#' + form.id]] : [])];
  const pretended = Object.keys(form.pretend);
  const why = (name) => ((r && r.pretended) || []).find((p) => p.function === name);
  return h('div', { class: 'scenario' },
    play.kind === 'http' && r && field('Who calls', select(form.as, [...(sc.users || []).map((u) => [String(u.id), u.name]), ['guest', 'Nobody: no token is sent']], (v) => { form.as = v; }, { 'data-scenario': 'as' })),
    which && field(play.kind === 'event' ? 'Which ' + lower(play.model) + ' it happens to' : 'Which ' + lower(play.model), select(form.id, which, (v) => { form.id = v; }, { 'data-scenario': 'id' })),
    inputs.length ? h('div', { class: 'sent' },
      h('div', { class: 'field-label' }, play.kind === 'http' ? (r.entry.method === 'GET' ? 'What is asked in the query' : 'What is sent') : 'What it is given'),
      inputs.map((input) => h('label', { class: 'sent-row' },
        h('span', { class: 'sent-name' }, input.name, input.required && h('i', { class: 'req' }, '*')),
        InputControl(input, form, records))),
      h('span', { class: 'hint' }, 'Exactly this is sent: what is left empty is left out.')) : null,
    pretended.length ? h('div', { class: 'sent' },
      h('div', { class: 'field-label' }, 'What stands in for code that cannot run'),
      pretended.map((name) => h('label', { class: 'sent-row' },
        h('span', { class: 'sent-name mono' }, name, why(name) && why(name).times > 1 ? ' ×' + why(name).times : ''),
        h('input', { type: 'text', value: form.pretend[name], spellcheck: 'false', autocomplete: 'off', placeholder: 'what it returns, as JSON', 'data-pretend': name, oninput: (e) => { form.pretend[name] = e.target.value; } }))),
      h('span', { class: 'hint' }, 'Code written by hand, and reads of the cache, the network and files, are not run. Say what each gives back.')) : null,
    field('At what moment', h('input', { type: 'text', value: form.now, spellcheck: 'false', autocomplete: 'off', placeholder: sc.now || '2026-03-14 09:30', 'data-scenario': 'now', oninput: (e) => { form.now = e.target.value; } })),
    r && h('details', { class: 'more' }, h('summary', {}, 'The records it starts from'),
      h('p', { class: 'hint' }, 'Three sample records of every entity, and a user for every role. Change them to set the scene: a relation is the id it points to.'),
      h('textarea', { class: 'records mono', rows: 12, spellcheck: 'false', 'data-scenario': 'records', oninput: (e) => { form.records = e.target.value; } }, form.records != null ? form.records : JSON.stringify(records, null, 2))));
}

// ---------------------------------------------------------------- what happened

const Json = (value) => h('pre', { class: 'json' }, JSON.stringify(value, null, 2));

function OutcomeBox(result) {
  const o = result.outcome || {};
  const e = result.entry || {};
  const end = endOf(result);
  const who = result.scenario && result.scenario.as;
  const asked = e.kind === 'http' ? [h('b', { class: 'method m-' + String(e.method).toLowerCase() }, e.method), ' ', h('span', { class: 'path' }, e.address)]
    : e.kind === 'event' ? [e.model + ' #' + e.id + ' is ' + e.on] : [(e.job || e.action || '') + ' is started'];
  return h('div', { class: 'outcome tone-' + end.tone },
    h('div', { class: 'outcome-asked' }, asked, e.kind === 'http' && h('span', { class: 'muted' }, who ? ' as ' + who.name : ' with no token')),
    h('div', { class: 'outcome-end' }, h('b', { class: 'outcome-status' }, o.kind === 'response' ? o.status : title(end.text)), h('span', {}, o.kind === 'response' ? end.words : o.kind === 'failed' && !o.broke && o.status ? end.words + ' (' + o.status + ')' : end.words)),
    typeof o.broke === 'string' && h('p', { class: 'outcome-broke' }, o.broke),
    o.broke === true && h('p', { class: 'outcome-broke' }, 'The code would throw here, and the job or action would fail.'),
    o.kind === 'response' && (o.body == null ? h('p', { class: 'muted' }, 'No body.') : Json(o.body)),
    o.kind === 'returned' && o.value != null && typeof o.value === 'object' && Json(o.value));
}

function changeText(changes) {
  return Object.entries(changes || {}).map(([name, pair]) => name + ' ' + asText(pair[0] == null ? 'nothing' : pair[0]) + ' → ' + asText(pair[1] == null ? 'nothing' : pair[1])).join(', ');
}

function Effects(result) {
  const fx = result.effects || {};
  const li = (kind, undone, ...kids) => h('li', { class: 'fx fx-' + kind + (undone ? ' undone' : '') }, h('i', { class: 'glyph' }), h('div', {}, kids));
  const rows = [];
  for (const w of fx.writes || []) {
    const verb = { created: 'Stores ', updated: 'Changes ', deleted: 'Deletes ' }[w.what] || w.what + ' ';
    rows.push(li('write', w.undone, h('b', {}, verb + lower(w.model) + ' #' + w.id), w.what === 'updated' && h('span', { class: 'mono' }, ' ' + changeText(w.changes)),
      w.what === 'created' && w.record && h('details', { class: 'more' }, h('summary', {}, 'the record'), Json(w.record)),
      w.undone && h('span', { class: 'fx-note bad' }, 'undone: the transaction was rolled back')));
  }
  for (const t of fx.told || []) {
    const dropped = t.state === 'dropped';
    rows.push(li('tell', dropped, h('b', {}, 'Tells ' + String(t.to).replace(/^\w+ #\d+ \((.*)\)$/, '$1')), ' ', h('span', { class: 'muted' }, t.notification + ', ' + (t.via || []).map((v) => (v === 'mail' ? 'by mail' : 'kept in the app')).join(' and ')),
      t.subject && h('div', { class: 'mail' }, h('div', { class: 'mail-subject' }, t.subject), (t.lines || []).map((line) => h('p', {}, line)), t.action && h('p', {}, h('span', { class: 'mail-button' }, t.action.text), ' ', h('span', { class: 'muted mono' }, t.action.url))),
      t.data && Object.keys(t.data).length ? h('div', { class: 'mono muted' }, JSON.stringify(t.data)) : null,
      dropped && h('span', { class: 'fx-note bad' }, 'never sent: the writes were undone')));
  }
  for (const j of fx.jobs || []) {
    const bad = j.state !== 'done';
    rows.push(li('start', j.state === 'dropped', h('b', {}, 'Runs ' + j.job), ' ', h('span', { class: 'muted' }, [j.how, (j.given || []).length ? 'given ' + j.given.join(', ') : ''].filter(Boolean).join(', ')),
      bad && h('span', { class: 'fx-note bad' }, (j.state === 'failed' ? 'fails: ' : '') + (j.message || j.state) + (j.retries ? ' It would be tried ' + j.retries + ' times.' : ''))));
  }
  for (const l of fx.logs || []) rows.push(li('log', false, h('b', {}, 'Logs '), h('span', { class: 'muted' }, l.level + ' '), '“' + l.message + '”'));
  for (const o of fx.other || []) rows.push(li('other', false, h('b', {}, 'Calls '), h('span', { class: 'mono' }, o.function + '(' + (o.args || []).map(asText).join(', ') + ')'), o.native && h('span', { class: 'fx-note' }, 'written by hand: not run here')));
  return rows.length ? h('ul', { class: 'fxs' }, rows) : para('Nothing is written, sent or started.');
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
      ? ['starts', event.how, (event.given || []).length ? 'given ' + event.given.join(', ') : ''].filter(Boolean).join(' · ')
      : event.result || (event.kind && event.kind !== 'gate' ? REGION_WORDS[event.state] : '') || '';
    return h('li', { class: 'trace-row', 'data-ran': event.state, style: 'padding-left:' + depth * 12 + 'px', onclick: () => go(event.at) },
      h('i', { class: 'ran-mark' }),
      h('span', { class: 'trace-step' + (event.kind === 'gate' || event.kind === 'trigger' || event.kind === 'answer' ? '' : ' mono') }, name, event.round && h('span', { class: 'trace-round' }, 'round ' + event.round)),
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
    over: 'Dry run',
    title: item.title,
    body: [
      para('Played in memory, on sample records. Nothing is written, sent or started, and the app does not have to be running.'),
      run.error && h('div', { class: 'refused' }, h('p', {}, 'It cannot be played like this:'), h('p', {}, run.error)),
      r && OutcomeBox(r),
      r && sec('What it would do', Effects(r)),
      sec(r ? 'Try it another way' : 'The scenario', ScenarioForm(item, run)),
      r && sec('Step by step', TraceList(item, r)),
    ],
    foot: [
      button([h('i', { class: 'tri' }), r ? 'Play again' : 'Play'], again, 'primary play-again'),
      r && button('Watch it again', () => playback(item.id), ''),
      button('Clear', () => clearRun(item.id), 'quiet'),
    ],
  };
};
