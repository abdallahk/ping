// The Highlevel console: the page. It draws the app from its entries and
// changes it only by calling the same operations the command line runs.
'use strict';

const TOKEN = document.querySelector('meta[name="highlevel-token"]').content;
const root = document.getElementById('app');

const OPS = ['list', 'show', 'create', 'update', 'delete'];
const TYPES = ['text', 'longtext', 'richtext', 'integer', 'decimal', 'money', 'boolean', 'date', 'datetime', 'email', 'enum', 'tags', 'keyvalue', 'file', 'image', 'belongs_to', 'has_many'];
const TYPE_WORDS = {
  text: t('Text'), longtext: t('Long text'), richtext: t('Formatted text'), integer: t('Whole number'), decimal: t('Decimal'), money: t('Money'), boolean: t('Yes / no'),
  date: t('Date'), datetime: t('Date and time'), email: t('Email'), enum: t('One of a list'), tags: t('Tags'), keyvalue: t('Names and values'), file: t('File'), image: t('Image'),
  belongs_to: t('Belongs to'), has_many: t('Has many'),
};

// S is everything the page knows. `state` is the server's answer; the rest is
// what is open on the page.
const S = { state: null, rev: null, entries: [], drawer: null, wizard: null, toast: null, busy: false, agent: null, runs: {} };

// ---------------------------------------------------------------- elements

function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs || {})) {
    if (value == null || value === false) continue;
    if (key === 'class') el.className = value;
    else if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
    else if (key === 'value') el.value = value;
    else if (key === 'checked' || key === 'disabled' || key === 'selected' || key === 'open') el[key] = !!value;
    else el.setAttribute(key, value === true ? '' : value);
  }
  for (const kid of kids.flat(Infinity)) {
    if (kid != null && kid !== false) el.append(kid.nodeType ? kid : String(kid));
  }
  return el;
}

const button = (label, onclick, kind, more) => h('button', { type: 'button', class: 'btn ' + (kind || ''), onclick, ...(more || {}) }, label);
const tag = (text, kind) => h('span', { class: 'tag ' + (kind || '') }, text);
const code = (text) => h('code', {}, text);

function select(value, options, onchange, more) {
  return h('select', { onchange: (e) => onchange(e.target.value), ...(more || {}) },
    options.map((o) => {
      const [val, label] = Array.isArray(o) ? o : [o, o];
      return h('option', { value: val, selected: String(val) === String(value) }, label);
    }));
}

function input(value, oninput, more) {
  return h('input', { type: 'text', value: value == null ? '' : value, oninput: (e) => oninput(e.target.value), spellcheck: 'false', autocomplete: 'off', ...(more || {}) });
}

function check(label, checked, onchange, more) {
  return h('label', { class: 'check' }, h('input', { type: 'checkbox', checked, onchange: (e) => onchange(e.target.checked), ...(more || {}) }), h('span', {}, label));
}

function field(label, control, hint) {
  return h('label', { class: 'field' }, h('span', { class: 'field-label' }, label), control, hint && h('span', { class: 'hint' }, hint));
}

// ---------------------------------------------------------------- server

/// A call to the console's API. In a work directory, a project's own calls
/// go to it under `/p/<folder>`; the work directory's (`/api/hub`, Setup,
/// new projects) are made with `hubApi`.
async function api(method, path, body) {
  return hubApi(method, (S.base || '') + path, body);
}

async function hubApi(method, path, body) {
  let response;
  try {
    response = await fetch(path, {
      method,
      headers: { 'X-Highlevel-Token': TOKEN, 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch (e) {
    consoleGone('down');
    throw e;
  }
  // The page's token is the console's it came from: a console started again has another.
  if (response.status === 403) {
    consoleGone('restarted');
    throw new Error(t('The console was started again.'));
  }
  consoleBack();
  return response.json();
}

/// The command that starts this console again, and the folder to run it in.
function consoleCommand() {
  if (S.hub && S.hub.mode === 'workspace') return { command: 'highlevel dev', folder: S.hub.root };
  const st = S.state || {};
  return { command: st.app ? 'highlevel dev' : 'highlevel console', folder: st.root };
}

/// Said across the top while the console cannot be reached, until it can.
function consoleGone(why) {
  const { command, folder } = consoleCommand();
  const text = why === 'restarted'
    ? [t('The console was started again since this page was opened. Reload the page to carry on.')]
    : folder ? t('The console is not answering: it was stopped. Start it again with {command} in {folder}, then reload this page.', { command: h('code', {}, command), folder: h('code', {}, folder) }) : t('The console is not answering: it was stopped. Start it again with {command}, then reload this page.', { command: h('code', {}, command) });
  const bar = h('div', { class: 'gone-bar', role: 'alert' }, Icon('CircleAlert'), h('span', { class: 'grow' }, text),
    h('button', { class: 'btn small', onclick: () => location.reload() }, t('Reload')));
  const was = document.querySelector('.gone-bar');
  if (was) was.replaceWith(bar); else document.body.append(bar);
}

function consoleBack() {
  const bar = document.querySelector('.gone-bar');
  if (bar) bar.remove();
}

const tool = (name, args) => api('POST', '/api/tool/' + name, args || {});
const writeFiles = (files) => api('POST', '/api/write', files);

/// What a refused operation said, as lines a person can act on.
function problems(result) {
  const found = result && result.data && result.data.diagnostics;
  if (found && found.length) {
    return found.map((d) => ({ text: d.message, at: [d.file, d.at].filter(Boolean).join(' · '), help: d.help, code: d.code }));
  }
  const data = (result && result.data) || {};
  // An apply that waits for consent says what it is waiting for.
  if (data.error === 'native functions not written') {
    return [{ text: t('Still a stub: {names}.', { names: t.join(data.missing || []) }), help: t('Write the body in highlevel/native/, or tick the consent to generate with the stub in place.') }];
  }
  if (data.error === 'destructive changes') {
    return [{ text: t('This would lose data: {changes}.', { changes: t.join((data.schema || []).filter((x) => x.destructive).map((x) => x.text)) }), help: t('Tick the consent to go ahead.') }];
  }
  if (data.error === 'breaking API changes') {
    return [{ text: t('This would break clients of the API: {changes}.', { changes: (data.api || []).filter((x) => x.breaking).map((x) => x.text).join('; ') }), help: t('Tick the consent to go ahead.') }];
  }
  if (/holds no \w+ app for the generated code/.test(data.error || '')) {
    const l = LANGS[appLang()] || LANGS.php;
    return [{ text: t('This folder is not a {framework} app yet, so apply wrote nothing: the code would have nothing to run in.', { framework: l.framework }), help: t('Make the app around the entries first, with Make the app in Review, or tick “Write the code here all the same” there.') }];
  }
  if (data.error === 'escaped files') {
    return [{ text: t('Generated files were edited by hand: {files}.', { files: t.join((data.files || []).filter((x) => x.action === 'conflict').map((x) => x.path)) }), help: t('See the difference (`highlevel diff <file>`), then move the change where Highlevel does not write, eject the file, or overwrite it (`highlevel apply --force`): Review offers each.') }];
  }
  const text = data.error || (result && (result.text || result.error)) || t('It did not work, and nothing was changed.');
  return [{ text: String(text).replace(/^error: /, '') }];
}

/// Problems, under a heading that says already that nothing was changed:
/// the command line's own closing words would say it twice.
function Problems(list) {
  return h('ul', { class: 'problems' }, list.map((p) => h('li', {},
    h('strong', {}, String(p.text || '').replace(/ Nothing was changed\.$/, '')), p.at && h('span', { class: 'at' }, p.at), p.help && h('span', { class: 'help' }, p.help))));
}

function toast(text, kind) {
  S.toast = { text, kind: kind || 'ok' };
  drawToast();
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { S.toast = null; drawToast(); }, kind === 'bad' ? 9000 : 3500);
}

/// Ask before what cannot be taken back, in the console's own dialog rather
/// than the browser's: the question, then what it costs, and two buttons.
/// It answers true for `yes`. Enter takes the button that has focus, which
/// starts on `yes`; Escape, Cancel or a press outside it answer no. Tab stays
/// inside it, and focus goes back where it was.
function ask(question, more) {
  const { yes = t('Go ahead'), no = t('Cancel'), detail, danger = true } = more || {};
  return new Promise((resolve) => {
    const was = document.activeElement;
    let answered = false;
    const close = (answer) => {
      if (answered) return;
      answered = true;
      document.removeEventListener('keydown', onkey, true);
      shade.remove();
      S.asking = null;
      if (was && was.isConnected && was.focus) was.focus();
      resolve(answer);
    };
    const yesButton = button(yes, () => close(true), danger ? 'danger' : 'primary');
    const noButton = button(no, () => close(false));
    const buttons = [noButton, yesButton];
    const box = h('div', { class: 'ask', role: 'alertdialog', 'aria-modal': 'true', 'aria-labelledby': 'ask-question', 'aria-describedby': detail ? 'ask-detail' : null },
      h('p', { class: 'ask-question', id: 'ask-question' }, question),
      detail && h('p', { class: 'ask-detail', id: 'ask-detail' }, detail),
      h('div', { class: 'ask-actions' }, buttons));
    const shade = h('div', { class: 'ask-shade', onmousedown: (e) => { if (e.target === shade) { e.preventDefault(); close(false); } } }, box);
    // While it is open the keys are its own: nothing behind it hears them.
    const onkey = (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') { e.preventDefault(); close(false); }
      else if (e.key === 'Enter') { e.preventDefault(); close(document.activeElement !== noButton); }
      else if (e.key === 'Tab') {
        e.preventDefault();
        const at = buttons.indexOf(document.activeElement);
        buttons[(at + (e.shiftKey ? buttons.length - 1 : 1) + buttons.length) % buttons.length].focus();
      }
    };
    if (S.asking) S.asking(false);
    S.asking = close;
    document.addEventListener('keydown', onkey, true);
    document.body.append(shade);
    yesButton.focus();
  });
}

/// Run an operation. A refusal is shown where the person is working, or
/// given to `refused` to show; a success redraws the app from the entries
/// as they now are.
async function act(promise, done, refused) {
  if (S.busy) return false;
  // What was pressed: a refusal is shown beside it.
  S.pressed = document.activeElement;
  S.busy = true;
  document.body.classList.add('busy');
  let result;
  try {
    result = await promise;
  } catch (e) {
    result = { ok: false, text: t('The console is not answering. Is `highlevel console` still running?') };
  }
  const settle = () => { S.busy = false; document.body.classList.remove('busy'); };
  if (!result.ok) {
    settle();
    if (refused) refused(result);
    else showError(problems(result));
    return false;
  }
  showError(null);
  const notes = (result.data && result.data.notes) || [];
  try { await reload(); } catch (e) { /* the next poll reads it */ }
  if (done) done(result);
  render();
  redrawDrawer();
  settle();
  if (notes.length) toast(notes.join(' '), 'note');
  return true;
}

function showError(list) {
  document.querySelectorAll('.error-slot.near').forEach((el) => el.remove());
  // Beside the form or the section that was being worked in, when it is in a drawer.
  const pressed = S.pressed && S.pressed.isConnected ? S.pressed : document.activeElement;
  const near = list && pressed && pressed.closest ? pressed.closest('.drawer .inline-edit, .drawer .sec') : null;
  let slot = document.querySelector('.error-slot');
  if (near) {
    if (slot) slot.replaceChildren();
    slot = h('div', { class: 'error-slot near' });
    near.after(slot);
  }
  // Where the field's own form is open, its ticks say what the command line would.
  const form = near && near.querySelector('.field-form');
  const shown = (list || []).map((p) => (form && p.code === 'schema' && /(make|keep) it optional/.test(p.help || '')
    ? { ...p, help: /default/.test(p.help) ? t('Tick “May be empty”, or give it a value under “Starts as”, then save the field again.') : t('Tick “May be empty”, then save the field again.') }
    : p));
  if (slot) {
    slot.replaceChildren(list ? h('div', { class: 'refused' }, h('p', {}, t('Not done, and nothing was changed:')), Problems(shown)) : '');
    if (list) slot.scrollIntoView({ block: 'nearest' });
  } else if (list) {
    toast(list.map((p) => p.text).join(' '), 'bad');
  }
}

// ---------------------------------------------------------------- entries

/// Read the entry files into a flat list: each entry with the file it is in.
function index(state) {
  S.entries = [];
  S.files = {};
  for (const [file, text] of Object.entries(state.files || {})) {
    let parsed;
    try { parsed = JSON.parse(text); } catch (e) { continue; }
    S.files[file] = parsed;
    const list = Array.isArray(parsed);
    (list ? parsed : [parsed]).forEach((entry, at) => {
      if (entry && typeof entry === 'object' && entry.kind) S.entries.push({ file, list, at, entry });
    });
  }
}

const copy = (value) => JSON.parse(JSON.stringify(value));
const ofKind = (kind) => S.entries.filter((e) => e.entry.kind === kind);
const named = (kind, name) => S.entries.find((e) => e.entry.kind === kind && e.entry.name === name);
const appEntry = () => (ofKind('app')[0] || { entry: {} }).entry;
const models = () => ofKind('model');
const jobs = () => ofKind('job');
const modelNames = () => models().map((m) => m.entry.name);
const policyOf = (model) => S.entries.find((e) => e.entry.kind === 'policy' && e.entry.model === model);
const controllersOf = (model) => ofKind('controller').filter((c) => c.entry.model === model);
const fieldsOf = (model) => (model === 'User' && !named('model', 'User')
  ? [{ name: 'name', type: 'text' }, { name: 'email', type: 'email' }, { name: 'role', type: 'text' }]
  : ((named('model', model) || { entry: {} }).entry.fields || []));
const storedFields = (model) => fieldsOf(model).filter((f) => f.type !== 'has_many');
const glossary = () => ((ofKind('glossary')[0] || { entry: {} }).entry.terms) || {};
const functions = () => (S.state.functions && S.state.functions.functions) || [];
const routes = () => (S.state.routes && S.state.routes.routes) || [];
const routeOf = (model, api, op) => routes().find((r) => r.model === model && r.api === api && r.operation === op);

/// What starts a job when a record of the model changes.
function hooksOf(model) {
  const out = [];
  for (const event of ofKind('event').filter((e) => e.entry.model === model)) {
    for (const listener of ofKind('listener').filter((l) => l.entry.event === event.entry.name)) {
      out.push({ on: event.entry.on, job: listener.entry.job });
    }
  }
  return out;
}

function startsOf(job) {
  const hooks = [];
  for (const listener of ofKind('listener').filter((l) => l.entry.job === job)) {
    const event = named('event', listener.entry.event);
    if (event) hooks.push({ model: event.entry.model, on: event.entry.on });
  }
  return {
    hooks,
    schedules: ofKind('schedule').filter((s) => s.entry.job === job).map((s) => s.entry),
    commands: ofKind('command').filter((c) => c.entry.job === job).map((c) => c.entry),
  };
}

/// The content of an entry's file with the entry replaced.
function fileWith(ref, entry) {
  if (!ref.list) return entry;
  const all = copy(S.files[ref.file]);
  all[ref.at] = entry;
  return all;
}

/// Save entries that were changed in place: one checked write for all of them.
function saveEntries(changes, done) {
  const files = {};
  for (const [ref, entry] of changes) {
    files[ref.file] = ref.list && files[ref.file] ? Object.assign(files[ref.file], { [ref.at]: entry }) : fileWith(ref, entry);
  }
  return act(writeFiles(files), done);
}

const words = (name) => String(name).replace(/_/g, ' ').replace(/([a-z0-9])([A-Z])/g, '$1 $2');
const title = (name) => { const w = words(name); return w.charAt(0).toUpperCase() + w.slice(1); };
const lower = (name) => words(name).toLowerCase();
/// The name of an entity in a sentence: `a customer`, `an order`, and
/// `orders` for many. English says a name with its article and makes it
/// plural; the other languages name the model as it is written.
const inEnglish = () => I18N.lang === 'en';
/// A record's moment (created, updated or deleted, as an event entry names
/// it) in a whole sentence of the console's language, so no English word is
/// left inside another language's sentence.
function moment(on, form, vars) {
  const forms = {
    when: { created: () => t('when created'), updated: () => t('when updated'), deleted: () => t('when deleted') },
    modelIs: { created: () => t('when {model} is created', vars), updated: () => t('when {model} is updated', vars), deleted: () => t('when {model} is deleted', vars) },
    recordIs: { created: () => t('{record} is created', vars), updated: () => t('{record} is updated', vars), deleted: () => t('{record} is deleted', vars) },
    aModelIs: { created: () => t('{a_model} is created', vars), updated: () => t('{a_model} is updated', vars), deleted: () => t('{a_model} is deleted', vars) },
  };
  const said = forms[form] && forms[form][on];
  return said ? said() : on;
}
const an = (model) => (/^[aeio]/i.test(model) ? t('an {name}', { name: inEnglish() ? lower(model) : words(model) }) : t('a {name}', { name: inEnglish() ? lower(model) : words(model) }));
const An = (model) => (/^[aeio]/i.test(model) ? t('An {name}', { name: inEnglish() ? lower(model) : words(model) }) : t('A {name}', { name: inEnglish() ? lower(model) : words(model) }));
const many = (model) => (inEnglish() ? plural(lower(model)) : words(model));
const Many = (model) => (inEnglish() ? plural(title(model)) : title(model));
function plural(word) {
  if (/(s|x|z|ch|sh)$/i.test(word)) return word + 'es';
  if (/[^aeiou]y$/i.test(word)) return word.slice(0, -1) + 'ies';
  return word + 's';
}

/// A value that looks like what the field would hold, for the drawn screens.
function sample(model, path, row) {
  const [first, ...rest] = String(path).split('.');
  if (first === 'id') return String(row + 1);
  if (first === 'created_at' || first === 'updated_at') return ['14 Mar, 09:12', '15 Mar, 16:40', '17 Mar, 11:05'][row % 3];
  const f = fieldsOf(model).find((x) => x.name === first);
  if (!f) return '—';
  if (f.type === 'belongs_to') return rest.length ? sample(f.model, rest.join('.'), row) : sample(f.model, nameField(f.model), row);
  if (f.type === 'has_many') return String([3, 1, 5][row % 3]);
  if (f.type === 'enum') return (f.values || ['—'])[row % Math.max(1, (f.values || []).length)];
  if (f.type === 'money') return ['120.00', '48.50', '1,299.00'][row % 3];
  if (f.type === 'decimal') return ['4.5', '12.25', '0.8'][row % 3];
  if (f.type === 'integer') return ['3', '12', '1'][row % 3];
  if (f.type === 'boolean') return [t('Yes'), t('No'), t('Yes')][row % 3];
  if (f.type === 'date') return ['14 Mar 2026', '2 Apr 2026', '19 May 2026'][row % 3];
  if (f.type === 'datetime') return ['14 Mar, 09:12', '2 Apr, 16:40', '19 May, 11:05'][row % 3];
  if (f.type === 'email') return ['ada@example.com', 'grace@example.com', 'alan@example.com'][row % 3];
  if (f.type === 'tags') {
    const vs = f.values && f.values.length ? f.values : ['new', 'sale', 'gift'];
    return [vs.slice(0, 2), vs.slice(1, 2), vs.slice(-1)][row % 3].join(', ');
  }
  if (f.type === 'keyvalue') return ['color Oak · size Large', 'color Walnut', '—'][row % 3];
  if (f.type === 'file') return [f.name + '-1001.pdf', f.name + '-1002.pdf', '—'][row % 3];
  if (f.type === 'image') return [f.name + '-1001.jpg', '—', f.name + '-1003.jpg'][row % 3];
  if (f.type === 'richtext') return [t('Leave at the side door.'), t('Gift wrapped, please.'), t('Call on arrival.')][row % 3];
  if (/name$/.test(f.name)) return ['Ada Lovelace', 'Grace Hopper', 'Alan Turing'][row % 3];
  if (/(number|code|sku|ref|slug)$/.test(f.name)) return ['A-1001', 'A-1002', 'A-1003'][row % 3];
  if (f.type === 'longtext') return [t('Leave at the side door.'), t('Gift wrapped, please.'), t('Call on arrival.')][row % 3];
  return title(f.name) + ' ' + (row + 1);
}

/// The field that best names a record of a model to a person.
function nameField(model) {
  const fs = fieldsOf(model);
  const found = fs.find((f) => /^(name|title|label)$/.test(f.name)) || fs.find((f) => /(name|title|number|email)$/.test(f.name)) || fs.find((f) => f.type === 'text');
  return found ? found.name : 'id';
}

// ---------------------------------------------------------------- loading

async function reload() {
  const state = await api('GET', '/api/state');
  // What was dry-run is how the app worked before the entries changed.
  if (S.rev !== null && (state.rev || '') !== S.rev && typeof forgetRuns === 'function') forgetRuns();
  S.state = state;
  S.rev = state.rev || '';
  index(state);
}

function pendingCount() {
  const plan = S.state.status && S.state.status.pending;
  const s = plan && plan.summary;
  return s ? s.create + s.update + s.delete + (s.conflict || 0) : 0;
}

const diagnostics = () => (S.state.check && S.state.check.diagnostics) || [];

// Why nothing can be applied when the entries show no problem for it: the
// plan could not be made, or the app could not even be checked. Never shown
// as "applied".
function unplanned() {
  if (diagnostics().length) return [];
  const check = S.state.check || {};
  const status = S.state.status || {};
  if (check.ok === false) return [{ message: check.error || t('The entries could not be checked.') }];
  if ((status.plan_errors || []).length) return status.plan_errors;
  if (status.ok === false || !status.pending) return [{ message: status.error || t('The plan cannot be made.') }];
  return [];
}

// What stops the app from being applied, as a list of problems to show.
const blockers = () => (diagnostics().length ? diagnostics() : unplanned())
  .map((x) => ({ text: x.message, at: [x.file, x.at].filter(Boolean).join(' · '), help: x.help }));

/// The consents `highlevel dev` gives each apply, when the console runs beside it.
const devAllows = () => (S.state.dev && S.state.dev.allows) || [];

/// The native functions that are still a stub in the app's language.
const stubbed = () => ((S.state.status && S.state.status.native_functions) || []).filter((n) => n[appLang()] !== 'written').map((n) => n.name);

/// Why `apply` would refuse the plan as it stands, short of the consents
/// `dev` gives: each reason as its refusal says it, with a few words for the
/// header and the files or changes it is about. In the order `apply` meets them.
function refusals() {
  const st = S.state;
  const plan = (st.status && st.status.pending) || {};
  const files = plan.files || [];
  const allowed = devAllows();
  const lang = appLang();
  const out = [];
  // No app here yet is no refusal: nothing is wrong. The header says it, and
  // Review offers the consent that writes the code here all the same.
  const stubs = stubbed();
  if (stubs.length && !allowed.includes('allow_stubs')) {
    out.push({ kind: 'stubs', short: t.n(stubs.length, '{names} is still a stub', '{names} are still a stub', { names: t.join(stubs) }), text: t('These native functions are not written in {lang} yet: {names}.', { lang, names: t.join(stubs) }) });
  }
  const edited = files.filter((f) => f.action === 'conflict' && /^escaped/.test(f.note || ''));
  if (edited.length) {
    out.push({ kind: 'edited', files: edited,
      short: t.n(edited.length, 'a generated file was edited by hand', '{n} generated files were edited by hand'),
      text: t.n(edited.length, '{n} file changed by hand stands in the way: {files}.', '{n} files changed by hand stand in the way: {files}.', { files: t.join(edited.map((f) => f.path)) }) });
  }
  const other = files.filter((f) => f.action === 'conflict' && !/^escaped/.test(f.note || ''));
  if (other.length) {
    out.push({ kind: 'other', files: other,
      short: t.n(other.length, 'a file of yours is in the way', '{n} files of yours are in the way'),
      text: other.map((f) => f.path + ': ' + (f.note || t('in the way'))).join('; ') + '.' });
  }
  const losing = (plan.schema || []).filter((s) => s.destructive);
  if (losing.length && !allowed.includes('allow_destructive')) {
    out.push({ kind: 'destructive', short: t('it would lose data, and waits for your consent'), text: t('This would lose data: {changes}.', { changes: t.join(losing.map((s) => s.text)) }) });
  }
  const broken = (plan.api || []).filter((s) => s.breaking);
  if (broken.length && !allowed.includes('allow_breaking')) {
    out.push({ kind: 'breaking', short: t('it would break clients of the API, and waits for your consent'), text: t('This would break clients of the API as it was last applied: {changes}.', { changes: broken.map((s) => s.text).join('; ') }) });
  }
  return out;
}

/// Whether the changes waiting cannot be applied as things stand, and why.
/// Under `dev`, what its last apply said; else what `apply` would refuse.
/// Never while nothing waits, and never while `dev` is applying.
function blockedNow() {
  if (!pendingCount() || blockers().length) return null;
  const why = refusals();
  const dev = S.state.app && S.state.dev;
  if (dev && dev.applying) return null;
  const last = dev && dev.last;
  if (last && !last.ok && last.rev === S.state.rev) {
    const said = String(last.text || '').split('\n').find((line) => line.trim()) || t('the apply was refused');
    // Its first line, short of what says only that it was refused.
    return { why, last, reason: why.length ? why[0].short : said.replace(/^error: /, '').replace(/^.*nothing was changed: /, '') };
  }
  return why.length ? { why, last: null, reason: why[0].short } : null;
}

/// Under `dev`: the migration after the last apply that migrated, when it
/// failed and none has succeeded since. The code is applied; the database
/// is not up to date with it. Its reason is the migrator's last line, which
/// is the error's message.
function migrationFailed() {
  const dev = S.state.app && S.state.dev;
  const m = dev && dev.migration;
  if (!m || m.ok || dev.applying) return null;
  const lines = String(m.text || '').split('\n').filter((line) => line.trim() && line !== '…');
  return { ...m, reason: lines.length ? lines[lines.length - 1] : t('{command} failed', { command: 'php artisan migrate' }) };
}

// ---------------------------------------------------------------- the frame

function openPanel(type, more, clicked) {
  // The agent is docked beside every section, not a panel of its own.
  if (type === 'agent') { openDock(true); return; }
  S.drawer = { type, ...(more || {}) };
  redrawDrawer();
  render();
  // Keep what is being changed in view beside the drawer: the card that was clicked, or the frame it is about.
  const shown = (clicked && document.getElementById(clicked)) || root.querySelector('.frame.on');
  if (shown) focusOn(shown, 'nearest');
}

function closeDrawer() {
  S.drawer = null;
  redrawDrawer();
  render();
}

function Rail() {
  const byDomain = {};
  for (const m of models()) (byDomain[m.entry.domain || ''] = byDomain[m.entry.domain || ''] || []).push(m.entry.name);
  const link = (label, target, sub) => h('a', { class: 'rail-link', href: '#' + target, onclick: (e) => { e.preventDefault(); focusId(target); } }, label, sub && h('span', { class: 'sub' }, sub));
  const natives = functions().filter((f) => f.kind === 'native').length;
  return h('nav', { class: 'rail' },
    h('div', { class: 'rail-head' }, t('Models'), h('button', { class: 'add', title: t('Add a model'), onclick: () => openPanel('new-entity') }, '+')),
    Object.keys(byDomain).sort().map((domain) => [
      domain && h('div', { class: 'rail-domain' }, domain),
      byDomain[domain].map((name) => link(name, 'lane-' + name, fieldsOf(name).length || '')),
    ]),
    !models().length && h('p', { class: 'rail-empty' }, t('None yet.')),
    h('div', { class: 'rail-head' }, t('Jobs'), h('button', { class: 'add', title: t('Add a job'), onclick: () => openPanel('new-job') }, '+')),
    jobs().map((j) => link(j.entry.name, 'job-' + j.entry.name, (j.entry.steps || []).length || '')),
    !jobs().length && h('p', { class: 'rail-empty' }, t('None yet.')),
    h('div', { class: 'rail-head' }, t('Actions'), h('button', { class: 'add', title: t('Add an action'), onclick: () => openPanel('new-action') }, '+')),
    actions().map((a) => link(a.entry.name, 'action-' + a.entry.name, (a.entry.steps || []).length || '')),
    !actions().length && h('p', { class: 'rail-empty' }, t('None yet.')),
    h('div', { class: 'rail-head' }, t('Notifications'), h('button', { class: 'add', title: t('Add a notification'), onclick: () => openPanel('new-notification') }, '+')),
    notifications().map((n) => link(n.entry.name, 'note-' + n.entry.name)),
    !notifications().length && h('p', { class: 'rail-empty' }, t('None yet.')),
    h('div', { class: 'rail-foot' },
      h('button', { class: 'rail-link', onclick: () => switchView('library') }, t('Function library'), h('span', { class: 'sub' }, natives ? t.n(natives, '{n} native', '{n} native') : '')),
      h('button', { class: 'rail-link', onclick: () => openPanel('app') }, t('App settings')),
      h('button', { class: 'rail-link', onclick: () => startWizard() }, t('Setup wizard'))));
}

function Frame(number, label, target, body, note, kind) {
  const same = (key) => S.drawer[key] === target[key] || (S.drawer[key] == null && target[key] == null);
  const on = S.drawer && target && S.drawer.type === target.type && ['model', 'op', 'job', 'action', 'notification', 'step'].every(same);
  return h('article', {
    class: 'frame' + (kind ? ' ' + kind : '') + (on ? ' on' : ''), tabindex: '0', role: 'button',
    onclick: () => target && openPanel(target.type, target),
    onkeydown: (e) => { if (e.key === 'Enter' && target) openPanel(target.type, target); },
  },
    h('div', { class: 'cap' }, h('span', { class: 'no' }, number), h('span', { class: 'cap-label' }, label), note && h('span', { class: 'cap-note' }, note)),
    h('div', { class: 'screen' }, body));
}

const Arrow = (label) => h('div', { class: 'arrow' }, label && h('span', {}, label));

/// A link to another lane of the board: it scrolls there, and the address,
/// which names the section, stays as it is.
function laneLink(id, text) {
  return h('a', {
    class: 'jobref', href: location.hash || '#',
    onclick: (e) => { e.preventDefault(); e.stopPropagation(); const el = document.getElementById(id); if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' }); },
  }, text);
}

function typeText(f) {
  if (f.type === 'belongs_to') return '→ ' + f.model;
  if (f.type === 'has_many') return '⇉ ' + f.model;
  if (f.type === 'enum') return (f.values || []).join(' · ');
  return f.type;
}

function EntityScreen(name) {
  const fs = fieldsOf(name);
  const m = named('model', name).entry;
  return [
    h('table', { class: 'fields' },
      h('tbody', {},
        h('tr', { class: 'given' }, h('td', {}, 'id'), h('td', {}, t('given'))),
        fs.map((f) => h('tr', {},
          h('td', {}, f.name, f.optional ? h('i', { class: 'opt', title: t('May be empty') }, '?') : '', f.unique ? h('i', { class: 'uniq', title: t('No two records share a value') }, t('unique')) : ''),
          h('td', { class: 'ty ty-' + f.type }, typeText(f), f.default !== undefined ? h('i', { class: 'def' }, ' = ' + f.default) : ''))),
        h('tr', { class: 'given' }, h('td', {}, 'created_at, updated_at'), h('td', {}, t('given'))))),
    (m.searchable || []).length ? h('p', { class: 'foot' }, t('Search looks in {fields}', { fields: t.join(m.searchable) })) : '',
  ];
}

function TableScreen(name, ctrl) {
  if (!ctrl) return h('div', { class: 'blank' }, h('p', {}, t('Not in the API yet: it has no resource.')), h('span', { class: 'link' }, t('Add its resource')));
  const c = ctrl.entry;
  const res = named('resource', c.resource);
  const columns = (res ? res.entry.fields : ['id']) || [];
  const lists = (c.operations || []).includes('list');
  const route = routeOf(name, c.api, 'list') || routeOf(name, c.api, 'show');
  const searchable = ((named('model', name).entry.searchable) || []).length > 0;
  const shown = columns.slice(0, 5);
  return [
    h('div', { class: 'screen-bar' }, h('strong', {}, plural(title(name))), searchable && h('span', { class: 'search' }, t('Search…'))),
    (c.filters || []).length ? h('div', { class: 'chips' }, c.filters.map((f) => h('span', { class: 'chip' }, title(f), ' ▾'))) : '',
    h('table', { class: 'rows' },
      h('thead', {}, h('tr', {}, shown.map((col) => h('th', {}, title(col.split('.').join(' ')), (c.sorts || []).includes(col) ? h('i', { class: 'sort' }, '⇅') : '')), columns.length > shown.length && h('th', {}, '+' + (columns.length - shown.length)))),
      h('tbody', {}, [0, 1, 2].map((row) => h('tr', {}, shown.map((col) => h('td', {}, sample(name, col, row))), columns.length > shown.length && h('td', {}, '…'))))),
    h('p', { class: 'foot' }, lists ? '' : t('No list: records are fetched one at a time.') + ' ', route ? code(route.method + ' ' + route.path.replace(/\/\{[^}]+\}$/, lists ? '' : '/{id}')) : ''),
  ];
}

function Control(model, f) {
  const label = h('span', { class: 'fl' }, title(f.name), !f.optional && f.default === undefined ? h('i', { class: 'req' }, '*') : '');
  let box;
  if (f.type === 'boolean') box = h('span', { class: 'toggle' + (f.default ? ' yes' : '') });
  else if (f.type === 'enum') box = h('span', { class: 'box pick' }, String(f.default !== undefined ? f.default : (f.values || [''])[0]));
  else if (f.type === 'belongs_to') box = h('span', { class: 'box pick' }, t('Choose {model}…', { model: lower(f.model) }));
  else if (f.type === 'longtext') box = h('span', { class: 'box tall' });
  else if (f.type === 'richtext') box = h('span', { class: 'box tall rich' }, h('span', { class: 'rich-tools' }, 'B  I  H  •  1.  “  ⌁'));
  else if (f.type === 'tags') box = h('span', { class: 'box chips-box' }, (f.values && f.values.length ? f.values.slice(0, 4) : [t('Add a tag…')]).map((v) => h('span', { class: f.values && f.values.length ? 'mini-chip' + ([].concat(f.default || []).includes(v) ? ' on' : '') : '' }, v)));
  else if (f.type === 'keyvalue') box = h('span', { class: 'pair-box' }, h('span', { class: 'box' }, t('Name')), h('span', { class: 'box' }, t('Value')));
  else if (f.type === 'file' || f.type === 'image') box = h('span', { class: 'box drop' }, f.type === 'image' ? t('Choose an image') : t('Choose a file'));
  else if (f.type === 'date' || f.type === 'datetime') box = h('span', { class: 'box when' }, f.type === 'date' ? t('dd / mm / yyyy') : t('dd / mm / yyyy, --:--'));
  else box = h('span', { class: 'box' + (['money', 'integer', 'decimal'].includes(f.type) ? ' num' : '') }, f.default !== undefined ? String(f.default) : '');
  return h('div', { class: 'ctl' }, label, box);
}

function FormScreen(name, ctrl, op) {
  if (!ctrl) return h('div', { class: 'blank' }, h('p', {}, t('No form: not in the API yet.')));
  const c = ctrl.entry;
  if (!(c.operations || []).includes(op)) {
    return h('div', { class: 'blank' }, h('p', {}, op === 'create' ? t('Records are not created through the API.') : t('Records are not changed through the API.')), h('span', { class: 'link' }, t('Allow it')));
  }
  const req = named('request', (c.requests || {})[op]);
  const wanted = (req ? req.entry.fields : []) || [];
  const fs = wanted.map((n) => fieldsOf(name).find((f) => f.name === n) || { name: n, type: 'text' });
  const route = routeOf(name, c.api, op);
  return [
    h('div', { class: 'screen-bar' }, h('strong', {}, op === 'create' ? t('New {model}', { model: lower(name) }) : t('Edit {model}', { model: lower(name) }))),
    h('div', { class: 'form' }, fs.map((f) => Control(name, f)), !fs.length && h('p', { class: 'muted' }, t('No inputs.'))),
    h('div', { class: 'form-end' },
      h('span', { class: 'fake-btn' }, op === 'create' ? t('Create') : t('Save')),
      op === 'update' && (c.operations || []).includes('delete') && h('span', { class: 'fake-btn danger' }, t('Delete'))),
    route && h('p', { class: 'foot' }, code(route.method + ' ' + route.path)),
  ];
}

/// Who a policy's rule lets in, in words. A role is named as it is written,
/// never made plural by rule: `role:staff` is the staff role, not "staffs".
function whoText(who) {
  if (who === 'public') return t('anyone');
  if (who === 'authenticated') return t('signed-in users');
  if (who.startsWith('role:')) return t('{role} role', { role: who.slice(5) });
  if (who.startsWith('owner:')) return t('its {field}', { field: who.slice(6) });
  return who;
}

function AccessScreen(name) {
  const policy = policyOf(name);
  if (!policy) return h('div', { class: 'blank' }, h('p', {}, t('No policy: nobody may use it through the API.')), h('span', { class: 'link' }, t('Add its policy')));
  const rules = policy.entry.rules || {};
  const own = controllersOf(name).flatMap((c) => (c.entry.endpoints || []).map((e) => e.name));
  return h('table', { class: 'access' }, h('tbody', {}, [...OPS, ...new Set(own)].map((op) => h('tr', {},
    h('th', {}, op),
    h('td', {}, (rules[op] || []).length ? rules[op].map((w) => h('span', { class: 'who who-' + w.split(':')[0] }, whoText(w))) : h('span', { class: 'who none' }, t('no one')))))));
}

function HooksScreen(name) {
  const hooks = hooksOf(name);
  if (!hooks.length) return h('div', { class: 'blank' }, h('p', {}, t('No hooks: no job starts when a record changes.')), h('span', { class: 'link' }, t('Add a hook')));
  return h('ul', { class: 'triggers' }, hooks.map((hook) => h('li', {},
    h('span', { class: 'on' }, moment(hook.on, 'when')), h('span', { class: 'then' }, '→'), laneLink('job-' + hook.job, hook.job))));
}

function EntityLane(m) {
  const name = m.entry.name;
  const ctrls = controllersOf(name);
  const ctrl = ctrls[0];
  const meaning = glossary()[name];
  const api = ctrl ? ctrl.entry.api : null;
  // The frames in three groups, so that they can wrap onto a second and a third row
  // when the board is narrow: see `boardLayout`.
  const group = (kind, ...kids) => h('div', { class: 'frow fr-' + kind }, kids);
  return h('section', { class: 'lane entity-lane', id: 'lane-' + name, 'data-map': 'entity' },
    h('header', { class: 'lane-head' },
      h('h2', {}, name), m.entry.domain && tag(m.entry.domain, 'domain'), api && tag(t('api {versions}', { versions: t.join(ctrls.map((c) => c.entry.api)) }), 'api'),
      meaning && h('p', { class: 'meaning' }, meaning)),
    h('div', { class: 'frames model-frames' },
      group('ab',
        group('a',
          Frame(1, t('Model'), { type: 'entity', model: name }, EntityScreen(name), t.n(fieldsOf(name).length, '{n} fields', '{n} fields')),
          Arrow(t('listed as')),
          Frame(2, t('Table'), { type: 'table', model: name }, TableScreen(name, ctrl), null, 'f-table')),
        group('b',
          Arrow(t('filled in with')),
          Frame(3, t('New form'), { type: 'form', model: name, op: 'create' }, FormScreen(name, ctrl, 'create')),
          Arrow(),
          Frame(4, t('Edit form'), { type: 'form', model: name, op: 'update' }, FormScreen(name, ctrl, 'update')))),
      group('c',
        Arrow(t('guarded by')),
        Frame(5, t('Policy'), { type: 'access', model: name }, AccessScreen(name)),
        Arrow(t('on a change')),
        Frame(6, t('Hooks'), { type: 'triggers', model: name }, HooksScreen(name)),
        Arrow(t('and serves')),
        Frame(7, t('Endpoints'), { type: 'endpoints', model: name }, ActionsScreen(name), null, 'f-endpoints'))));
}

function StartScreen(job) {
  const j = job.entry;
  const starts = startsOf(j.name);
  const none = !starts.hooks.length && !starts.schedules.length && !starts.commands.length;
  return [
    h('ul', { class: 'starts' },
      starts.hooks.map((s) => h('li', {}, h('i', { class: 'ic rec' }), moment(s.on, 'modelIs', { model: laneLink('lane-' + s.model, s.model) }))),
      starts.schedules.map((s) => h('li', {}, h('i', { class: 'ic clock' }), s.when, s.timezone ? ' (' + s.timezone + ')' : '')),
      starts.commands.map((c) => h('li', {}, h('i', { class: 'ic term' }), code(commandLine(c.signature)))),
      none && h('li', { class: 'muted' }, t('Nothing starts it yet.'))),
    (j.params || []).length ? h('p', { class: 'foot' }, t('Given {params}', { params: j.params.map((p, i) => [i ? ', ' : '', h('span', { class: 'ref' }, p.name), ' (' + p.type + ')']) })) : '',
  ];
}

// ---------------------------------------------------------------- the app around the entries

/// The languages an app is generated in, each on its framework and its starter kit.
const LANGS = {
  php: { name: 'PHP', framework: 'Laravel', an: t('a {name}', { name: 'Laravel' }), kit: 'php-react' },
  go: { name: 'Go', framework: 'Laravel for Go', an: t('a {name}', { name: 'Laravel for Go' }), kit: 'go-react' },
  rust: { name: 'Rust', framework: 'Laravel for Rust', an: t('a {name}', { name: 'Laravel for Rust' }), kit: 'rust-react' },
};

/// The language the app is generated in: the first of its targets.
const appLang = () => ((appEntry().targets || [])[0]) || 'php';
/// Whether this folder is already the app of a language, as `apply` looks for it.
const madeHere = (lang) => !!((S.state.made || {})[lang || appLang()]);

/// How a command of the app is run, in its language.
function commandLine(signature, lang) {
  const l = lang || appLang();
  return (l === 'go' ? 'go run . ' : l === 'rust' ? 'cargo run -- ' : 'php artisan ') + signature;
}

/// Where a native function's body is written by hand, in the app's language.
const nativeFile = (name, lang) => 'highlevel/native/' + name + ({ go: '.go', rust: '.rs' }[lang || appLang()] || '.php');

/// What each language needs to make its app, as `highlevel doctor` checks it.
const NEEDS = {
  php: t('PHP 8.3 or later, Composer, Node.js and pnpm'),
  go: t('Go, Node.js and the Laravel CLI'),
  rust: t('Rust, Node.js and the Laravel CLI'),
};

// ---------------------------------------------------------------- making the app

/// `highlevel new`, run by the console in this folder: its lines as they
/// come, and how it ended. `run` tells one run from the next.
S.make = { run: null, lines: [], next: 0, running: false, ok: null, command: '', admin: '', stopping: false, started: 0 };

/// Fetch what `new` has printed since last asked, and draw it without
/// disturbing what is being typed. When it ends, the folder is read again.
async function makePoll(force) {
  const m = S.make;
  if (!force && !m.running) return;
  const from = m.next;
  let got;
  try { got = await api('GET', '/api/make?after=' + from); } catch (e) { return; }
  // Another poll got there first: its lines are in already.
  if (from !== m.next) return;
  if (got.run !== m.run) {
    // A run this page has not followed from its first line.
    m.run = got.run; m.lines = []; m.next = 0; m.stopping = false;
    try { got = await api('GET', '/api/make?after=0'); } catch (e) { return; }
    if (m.next !== 0 || m.lines.length) return;
    if (got.running && !m.started) m.started = Date.now();
  }
  const was = m.running;
  m.lines.push(...got.lines);
  m.next = got.next;
  m.running = got.running;
  m.ok = got.ok;
  // The email a run was given is the one to make it again with, until it is changed.
  if (got.command !== m.command) {
    const admin = /--admin (\S+)/.exec(got.command || '');
    if (admin && !m.admin.trim()) m.admin = admin[1];
  }
  m.command = got.command;
  m.stopping = got.stopping;
  if (was && !m.running) {
    Sound.play(m.ok ? 'done' : m.stopping ? 'click' : 'error');
    await reload();
    render();
    if (m.ok) toast(t('The app is made, in this folder.'));
    else if (m.stopping) toast(t('Stopped: `highlevel new` did not finish.'));
    else toast(t('`highlevel new` did not finish: its last lines say why.'), 'bad');
    return;
  }
  if (was !== m.running) { render(); return; }
  for (const log of document.querySelectorAll('.make-log')) {
    const atEnd = log.scrollTop + log.clientHeight >= log.scrollHeight - 12;
    log.replaceChildren(...MakeLines());
    if (atEnd) log.scrollTop = log.scrollHeight;
  }
  for (const took of document.querySelectorAll('.make-took')) took.textContent = makeTook();
  // The steps follow the run: each as it starts.
  const steps = document.querySelector('.make-steps');
  if (steps && typeof MakeSteps === 'function') {
    const now = MakeSteps();
    if (now.textContent !== steps.textContent) steps.replaceWith(now);
  }
}

/// How long the run has taken, while it runs.
function makeTook() {
  const secs = S.make.started ? Math.round((Date.now() - S.make.started) / 1000) : 0;
  return secs < 60 ? t('{seconds}s', { seconds: secs }) : t('{minutes}m {seconds}s', { minutes: Math.floor(secs / 60), seconds: String(secs % 60).padStart(2, '0') });
}

/// The log's lines, each step's command picked out.
/// Whether `highlevel new` stopped for want of a program, and so whether
/// Setup, which installs it, is the way on: `null`, or Setup's address.
function makeLacks() {
  const m = S.make;
  if (m.running || m.ok !== false || m.stopping) return null;
  const lacks = m.lines.some((l) => /^error: this computer is not ready to make a/.test(l));
  return lacks && S.hub && S.hub.mode === 'workspace' ? '/#/setup/tools/' + appLang() + '/' + encodeURIComponent(S.folder || '') : lacks ? '' : null;
}

/// What making the app again does after a run that did not finish: it
/// carries on where some steps were done, and starts afresh where the run
/// made nothing, as when the starter kit's own download failed.
function makingAgain() {
  return S.state && S.state.unfinished ? t('Making it again carries on from the step that stopped.') : t('Nothing was made, so making it again starts afresh.');
}

/// Causes people often meet, read from the output of the step that failed:
/// what it says, a title, what to do, and a command or a page that helps.
const MAKE_TROUBLES = [
  {
    when: /Could not authenticate against github\.com|API rate limit exceeded|api\.github\.com.*\b(403|429)\b/i,
    title: t('GitHub turned Composer away'),
    text: t('Composer downloads the starter kit’s packages from GitHub, and GitHub refused it: it limits the downloads it serves to a network, and a slow or filtered connection makes Composer ask more. Wait a few minutes and make it again, or give Composer a GitHub token, which lifts the limit. A token with no scopes will do:'),
    command: 'composer config --global --auth github-oauth.github.com <token>',
    link: [t('Make a token on GitHub'), 'https://github.com/settings/tokens/new?description=Composer'],
  },
  {
    when: /curl error (6|7|28|35|52|56)\b|Could not resolve host|Connection (timed out|refused)|Proxy CONNECT|ETIMEDOUT|ECONNRESET|ECONNREFUSED|ENOTFOUND|EAI_AGAIN|getaddrinfo|network is unreachable|i\/o timeout|dial tcp|TLS handshake timeout|failed to fetch|unable to get local issuer certificate/i,
    title: t('A download did not get through'),
    text: t('The network did not let a download through: it timed out, a host could not be found, or a proxy cut it off. Check the connection, and any proxy, VPN or firewall, then make it again.'),
  },
  {
    when: /No space left on device|ENOSPC|Disk quota exceeded/i,
    title: t('The disk is full'),
    text: t('A step could not write: the disk has no space left. Free some space, then make it again.'),
  },
  {
    when: /requires ext-([a-z0-9_]+)|PHP extension ([a-z0-9_]+) is missing|ext-([a-z0-9_]+) \* -> it is missing/i,
    title: t('PHP lacks an extension'),
    text: (found) => t('PHP has no `{extension}` extension, and the starter kit needs it. Install PHP with Setup (php.new’s PHP has the extensions Laravel uses), or turn the extension on in your php.ini, then make it again.', { extension: found[1] || found[2] || found[3] }),
  },
  {
    when: /requires php [^\n]*but your php version \(([\d.]+)\)|Root composer\.json requires php ([^\s,]+)/i,
    title: t('This PHP is the wrong version'),
    text: t('Composer says the starter kit needs another version of PHP than the one found here. Install PHP with Setup, then make it again; its last lines name the version it needs.'),
  },
  {
    when: /requires rustc ([\d.]+)/i,
    title: t('Rust is too old'),
    text: (found) => t('This app needs Rust {version} or later. Run `rustup update`, then make it again.', { version: found[1] }),
  },
  {
    when: /go\.mod requires go >= ([\d.]+)/i,
    title: t('Go is too old'),
    text: (found) => t('This app needs Go {version} or later, and this Go may not fetch it (GOTOOLCHAIN is local). Install a newer Go with Setup, then make it again.', { version: found[1] }),
  },
  {
    when: /EACCES|Permission denied|EPERM|Operation not permitted/i,
    title: t('A file could not be written'),
    text: t('A step was not allowed to write a file. Check that the project’s folder is yours, and that the `.npm` and `.composer` folders in your home folder are too: a past `sudo npm` or `sudo composer` leaves them owned by root. Then make it again.'),
  },
];

/// Why `highlevel new` stopped, where the output of the step that failed shows
/// a cause people often meet: null when it does not, and its last lines say why.
function makeTrouble() {
  const m = S.make;
  if (m.running || m.ok !== false || m.stopping || makeLacks() !== null) return null;
  let from = 0;
  m.lines.forEach((line, i) => { if (/^==> /.test(line)) from = i; });
  const out = m.lines.slice(from).join('\n');
  for (const t of MAKE_TROUBLES) {
    const found = t.when.exec(out);
    if (found) return { title: t.title, text: typeof t.text === 'function' ? t.text(found) : t.text, command: t.command, link: t.link };
  }
  return null;
}

/// What stopped the run, and the way on, above its output.
function MakeTrouble() {
  const t = makeTrouble();
  if (!t) return null;
  return h('div', { class: 'make-trouble', role: 'note' }, Icon('CircleAlert'),
    h('div', { class: 'grow' }, h('strong', {}, t.title), h('p', {}, About(t.text)),
      t.command && h('pre', { class: 'code' }, t.command),
      t.link && h('a', { href: t.link[1], target: '_blank', rel: 'noreferrer' }, t.link[0], Icon('ExternalLink'))));
}

function MakeLines() {
  return S.make.lines.map((line) => (/^(==> |\$ )/.test(line) ? h('strong', {}, line + '\n') : line + '\n'));
}

async function startMake() {
  const m = S.make;
  const email = m.admin.trim();
  if (email && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) { toast(t('`{email}` is not an email address.', { email }), 'bad'); return; }
  const r = await api('POST', '/api/make', { admin: email });
  if (!r.ok) { toast(r.text, 'bad'); return; }
  sessionStorage.setItem('highlevel-making', S.folder || '');
  m.started = Date.now();
  m.running = true;
  m.ok = null;
  m.stopping = false;
  await makePoll(true);
  render();
}

async function stopMake() {
  await api('POST', '/api/make/stop');
  S.make.stopping = true;
  render();
}

/// How to run the app made here, as this console stands: `highlevel dev`
/// in the project's folder, which runs the app with a console of its own
/// beside it (in a work directory) or in place of this one. `brief` gives
/// one line, for the health card.
function RunAdvice(brief) {
  const php = appLang() === 'php';
  const workspace = S.hub && S.hub.mode === 'workspace';
  const folder = S.state.root || S.folder || '';
  if (brief) return workspace ? t('Run {command} in {its_folder} to run it.', { command: code('highlevel dev'), its_folder: h('span', { title: folder }, t('its folder')) }) : t('Run {command} here to run it.', { command: code('highlevel dev') });
  const said = workspace
    ? (php ? t('In a terminal. It runs the app, its queue worker and its scheduler, with a console of its own beside it that applies each change as you make it.') : t('In a terminal. It runs the kit’s {kit_command}: the app, its queue worker and Vite, with a console of its own beside it that applies each change as you make it.', { kit_command: code('npm run dev') }))
    : (php ? t('Stop this console first (Ctrl+C where it runs): {command} runs the app, its queue worker and its scheduler, with this console beside it, applying each change as you make it.', { command: code('highlevel dev') }) : t('Stop this console first (Ctrl+C where it runs): {command} runs the kit’s {kit_command}: the app, its queue worker and Vite, with this console beside it, applying each change as you make it.', { command: code('highlevel dev'), kit_command: code('npm run dev') }));
  return [h('pre', { class: 'code run-commands' }, workspace ? 'cd ' + folder + '\nhighlevel dev' : 'highlevel dev'), h('span', { class: 'run-said' }, said)];
}

/// Make the app around the entries, in this folder, with `highlevel new`:
/// a button, and its output as it runs. The same command can be run in a
/// terminal instead, and either carries on from where the other stopped.
function MakeApp(lang, pages) {
  const m = S.make;
  const l = LANGS[lang] || LANGS.php;
  const php = lang === 'php' || !LANGS[lang];
  const log = (m.running || m.lines.length) && h('pre', { class: 'make-log', 'aria-live': 'polite' }, MakeLines());
  const scrolled = (el) => { if (el) requestAnimationFrame(() => { el.scrollTop = el.scrollHeight; }); return el; };
  if (m.running) {
    return h('div', { class: 'make-app' },
      h('div', { class: 'make-head' }, h('span', { class: 'make-dot' }), h('strong', {}, t('Making the app')), code(m.command), h('span', { class: 'make-took muted' }, makeTook())),
      scrolled(log),
      h('div', { class: 'actions' },
        h('span', { class: 'hint' }, m.stopping ? t('Stopping: the step that runs ends. Making the app again carries on from there.') : t('Each step prints its command, then what that command says. The console changes nothing else meanwhile.')),
        button(m.stopping ? t('Stop now') : t('Stop'), stopMake, 'danger')));
  }
  if (m.ok === true && madeHere(lang)) {
    return h('div', { class: 'make-app' },
      h('div', { class: 'make-head' }, tag(t('Made'), 'ok'), code(m.command)),
      scrolled(log),
      h('p', { class: 'para' }, t('The {framework} app is in this folder, around these entries. To run it:', { framework: l.framework })), RunAdvice());
  }
  const failed = m.ok === false;
  const stopped = failed && m.stopping;
  return h('div', { class: 'make-app' },
    failed && h('div', { class: 'make-head' }, stopped ? tag(t('Stopped')) : tag(t('Did not finish'), 'delete'), code(m.command)),
    failed && !stopped && MakeTrouble(),
    failed && scrolled(log),
    h('p', { class: 'para' }, stopped
      ? t('Stopped before it finished.') + ' ' + makingAgain()
      : failed && makeTrouble()
      ? t('{title}. Once that is put right, make it again.', { title: makeTrouble().title }) + ' ' + makingAgain()
      : failed && makeLacks() !== null
      ? t('A program it needs is missing; its last lines say which.') + ' ' + (makeLacks() ? t('Install it with Setup, then make the app again.') : t('Install it, then make the app again.'))
      : failed
      ? t('Its last lines say why. Once that is fixed, make it again.') + ' ' + makingAgain()
      : S.state.unfinished
      ? t.n(S.state.unfinished.total, 'Making the app stopped part-way: {done} of {n} steps are done, and {next} is next. Make it again to carry on from there; nothing done is done twice.', 'Making the app stopped part-way: {done} of {n} steps are done, and {next} is next. Make it again to carry on from there; nothing done is done twice.', { done: S.state.unfinished.done, next: code(S.state.unfinished.next) })
      : pages
      ? t('Makes the {framework} app in this folder from the {kit} kit, around these entries: its packages, the code, the database and the pages. It takes a few minutes, and needs {needs}: {command} says what is missing.', { framework: l.framework, kit: l.kit, needs: NEEDS[lang] || NEEDS.php, command: code('highlevel doctor') })
      : t('Makes the {framework} app in this folder from the {kit} kit, around these entries: its packages, the code, the database. It takes a few minutes, and needs {needs}: {command} says what is missing.', { framework: l.framework, kit: l.kit, needs: NEEDS[lang] || NEEDS.php, command: code('highlevel doctor') })),
    field(t('Your email, to sign in with'), input(m.admin, (v) => { m.admin = v; }, { type: 'email', placeholder: 'you@example.com', 'aria-label': t('The first admin’s email') }), t('Optional. Made last, as the app’s first admin, with a password shown once at the end.')),
    h('div', { class: 'actions' },
      makeLacks() && button([Icon('Download'), t('Install it with Setup')], () => location.assign(makeLacks()), 'primary'),
      button(S.state.unfinished ? t('Finish making the app') : failed ? t('Make the app again') : t('Make the app'), startMake, makeLacks() ? '' : 'primary')),
    h('details', { class: 'more' }, h('summary', {}, t('Or in a terminal')),
      h('pre', { class: 'commands' }, 'highlevel new' + (pages ? '' : ' --no-pages')),
      h('p', { class: 'para' }, t('In this folder: the same steps, with the same output. Offline, or from a fork of the kit, add {option} with a copy of {path}.', { option: code('--from <path>'), path: 'laravel-starter-kits/' + l.kit }))));
}

setInterval(makePoll, 700);

/// The storyboards: what is drawn on the art board.
function BoardCanvas() {
  const ms = models();
  const js = jobs();
  return [
    h('h1', { class: 'section' }, t('Models'), h('span', {}, t('Each one with what is made from it: the table and the forms its resource and requests draw, its policy, the jobs its hooks start and its endpoints.'))),
    ms.map(EntityLane),
    h('button', { class: 'new-lane', onclick: () => openPanel('new-entity') }, t('+ Model')),
    h('h1', { class: 'section' }, t('Jobs'), h('span', {}, t('What starts each one, then its steps in order.'))),
    js.map(FlowLane),
    h('button', { class: 'new-lane', onclick: () => openPanel('new-job') }, t('+ Job')),
    h('h1', { class: 'section' }, t('Actions'), h('span', {}, t('Work with a name: steps that are called, by an endpoint or by another step, and that can give something back.'))),
    actions().map(ActionLane),
    h('button', { class: 'new-lane', onclick: () => openPanel('new-action') }, t('+ Action')),
    h('h1', { class: 'section' }, t('Notifications'), h('span', {}, t('What the app tells people: who it is for, how it reaches them and what it says.'))),
    notifications().map(NotificationLane),
    h('button', { class: 'new-lane', onclick: () => openPanel('new-notification') }, t('+ Notification')),
  ];
}

// ---------------------------------------------------------------- drawing

function drawToast() {
  let el = document.querySelector('.toast');
  if (el) el.remove();
  // What the command line writes in backticks is code here too.
  const said = String(S.toast ? S.toast.text : '').split(/(`[^`]+`)/).map((part) => (/^`[^`]+`$/.test(part) ? h('code', {}, part.slice(1, -1)) : part));
  if (S.toast) document.body.append(h('div', { class: 'toast ' + S.toast.kind, onclick: () => { S.toast = null; drawToast(); } }, said));
}

/// Redraw everything but the drawer and the agent's dock, which keep what
/// is being typed in them.
function render() {
  if (!S.state) {
    if (S.ws) renderWorkspace();
    return;
  }
  if (S.wizard) {
    root.className = 'in-wizard';
    root.replaceChildren(Wizard());
    return;
  }
  renderStudio();
}

function redrawDrawer() {
  const el = root.querySelector('.drawer');
  if (!el) return;
  if (!S.drawer) { el.hidden = true; el.replaceChildren(); root.classList.remove('with-drawer'); return; }
  const made = (DRAWERS[S.drawer.type] || DRAWERS.missing)(S.drawer);
  el.hidden = false;
  root.classList.add('with-drawer');
  const body = el.querySelector('.drawer-body');
  const at = body ? body.scrollTop : 0;
  el.className = 'drawer drawer-' + S.drawer.type;
  el.replaceChildren(...[
    h('header', { class: 'drawer-head' }, h('div', {}, made.over && h('span', { class: 'over' }, made.over), h('h3', {}, made.title)),
      h('button', { class: 'close', title: t('Close'), onclick: closeDrawer }, '×')),
    h('div', { class: 'drawer-body' }, made.body, h('div', { class: 'error-slot' })),
    made.foot && h('footer', { class: 'drawer-foot' }, made.foot),
  ].filter(Boolean));
  el.querySelector('.drawer-body').scrollTop = at;
  if (made.after) made.after(el);
}

const typing = () => {
  const el = document.activeElement;
  return el && /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) && el.closest('.drawer, .wizard');
};

/// Something else changed the entries: an agent, an editor, `dev` applying.
async function poll() {
  if (S.busy || !S.state) return;
  let now;
  try { now = await api('GET', '/api/rev'); } catch (e) { return; }
  // `dev` applying, or done applying, is news too.
  const devSeq = (S.state.dev && S.state.dev.seq) || 0;
  if (S.busy || (now.rev === S.rev && now.project === S.state.project && (now.dev || 0) === devSeq)) return;
  if (S.wizard && S.wizard.running) return;
  await reload();
  if (S.wizard) return;
  // A drawer about something that is gone closes; one being typed in is left alone.
  if (S.drawer && S.drawer.model && !named('model', S.drawer.model)) S.drawer = null;
  if (S.drawer && S.drawer.job && !named('job', S.drawer.job)) S.drawer = null;
  if (S.drawer && S.drawer.action && !named('action', S.drawer.action)) S.drawer = null;
  if (S.drawer && S.drawer.notification && !named('notification', S.drawer.notification)) S.drawer = null;
  render();
  if (!typing()) redrawDrawer();
}

async function start() {
  try {
    await reload();
  } catch (e) {
    root.replaceChildren(h('p', { class: 'loading' }, t('The console is not answering. Start it again ({command} in your work directory or project), then reload this page.', { command: h('code', {}, 'highlevel dev') })));
    return;
  }
  // A folder with no entries yet is started by the wizard; a project, however new, opens on its home.
  if (!S.state.project) startWizard();
  // A run of `highlevel new` begun before this page was opened is followed
  // from its first line, read before the first draw: the page draws what it
  // will show, not the project's home and then the run over it.
  await makePoll(true);
  render();
  setInterval(poll, 1500);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && S.drawer && !S.wizard && !S.asking) closeDrawer(); });
}
