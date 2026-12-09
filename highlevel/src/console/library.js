// The Highlevel console: the function library. Every function a step can
// call is here: the app's own actions, composed from steps and kept right by
// their tests; its native functions, written by hand; and the standard ones.
// Any of them can be called with arguments, as a dry run.
'use strict';

VIEWS.push(['library', t('Functions')]);
if (sessionStorage.getItem('highlevel-view') === 'library') S.view = 'library';

// The tests as they were last played, and the entries they were played on.
S.tests = { rev: null, result: null, busy: false, error: null };

const NAMESPACES = {
  str: t('Text'), num: t('Numbers'), is: t('Tests, for “only if”'), list: t('Lists'), date: t('Dates'), auth: t('Who is calling'),
  json: 'JSON', hash: t('Hashes and signatures'), secret: t('Secrets'), log: t('The log'), mail: t('Mail'), cache: t('Cache'), http: 'HTTP', storage: t('Files'),
};
const fnOf = (name) => functions().find((f) => f.name === name);
const signatureOf = (f) => '(' + f.params.map((p) => p.name + ': ' + p.type).join(', ') + ')' + (f.returns ? ' → ' + f.returns : '');
const nativeState = () => Object.fromEntries(((S.state.status && S.state.status.native_functions) || []).map((n) => [n.name, n.php]));

// ---------------------------------------------------------------- tests, played

/// The tests of an action as they were last played, or nothing when they were not.
function playedTests(action) {
  const all = S.tests.rev === S.rev && S.tests.result ? S.tests.result.functions || [] : [];
  const found = all.find((f) => f.function === action);
  return found ? found.tests : null;
}

async function runTests() {
  if (S.tests.busy) return;
  S.tests.busy = true;
  const rev = S.rev;
  let answer;
  try { answer = await tool('fn_test', {}); } catch (e) { answer = { ok: false, text: t('The console is not answering.') }; }
  S.tests = answer.data && answer.data.functions
    ? { rev, result: answer.data, busy: false, error: null }
    : { rev, result: null, busy: false, error: problems(answer)[0].text };
  paintTests();
}

/// Play the tests again when the entries are not the ones they were played on.
function freshTests() {
  if (S.tests.rev === S.rev || S.tests.busy) return;
  if (!actions().some((a) => (a.entry.tests || []).length)) { S.tests = { rev: S.rev, result: { functions: [], passed: 0, failed: 0 }, busy: false, error: null }; return; }
  setTimeout(runTests, 0);
}

/// Put what the tests came to where it is shown, without redrawing what is being typed in.
function paintTests() {
  for (const el of document.querySelectorAll('.test-chip[data-fn]')) el.replaceWith(TestChip(el.dataset.fn));
  for (const el of document.querySelectorAll('.tests[data-action]')) {
    const ref = named('action', el.dataset.action);
    if (ref && S.drawer) el.replaceWith(TestList(S.drawer, ref));
  }
  for (const el of document.querySelectorAll('.tests-sum')) el.replaceWith(TestsSummary());
}

function TestChip(name) {
  const ref = named('action', name);
  const count = ref ? (ref.entry.tests || []).length : 0;
  const played = playedTests(name);
  const failed = played ? played.filter((t) => !t.ok).length : 0;
  const state = !count ? 'none' : !played ? 'unknown' : failed ? 'bad' : 'ok';
  const text = !count ? t('no tests') : !played ? t.n(count, '{n} test', '{n} tests') : failed ? t.n(failed, '{n} of {count} fails', '{n} of {count} fail', { count }) : t.n(count, '{n} test passes', '{n} tests pass');
  return h('span', { class: 'test-chip is-' + state, 'data-fn': name, 'data-state': state }, state === 'ok' ? '✓ ' : state === 'bad' ? '✗ ' : '', text);
}

function TestsSummary() {
  const tests = S.tests;
  const r = tests.rev === S.rev ? tests.result : null;
  const total = actions().reduce((n, a) => n + (a.entry.tests || []).length, 0);
  const untested = actions().filter((a) => !(a.entry.tests || []).length).length;
  const line = tests.error ? tests.error
    : !total ? t('No action has a test yet.')
      : !r ? t.n(total, 'Playing {n} test…', 'Playing {n} tests…')
        : r.failed ? t.n(r.failed, '{n} of {total} test fails', '{n} of {total} tests fail', { total: r.passed + r.failed }) : t.n(r.passed, 'The {n} test passes', 'All {n} tests pass');
  return h('div', { class: 'tests-sum is-' + (tests.error || (r && r.failed) ? 'bad' : r && total ? 'ok' : 'unknown'), 'data-passed': r ? r.passed : '', 'data-failed': r ? r.failed : '' },
    h('strong', {}, line),
    untested > 0 && total > 0 && h('span', { class: 'muted' }, t.n(untested, '{n} action has none.', '{n} actions have none.')),
    total > 0 && button(t('Play the tests'), () => { S.tests.rev = null; runTests(); }, 'small quiet'));
}

// ---------------------------------------------------------------- the library

function libraryGroups() {
  const fns = functions();
  const groups = [
    { key: 'actions', label: t('Actions'), about: t('Yours, composed from steps. A step calls one by name, and an endpoint can serve one.'), items: fns.filter((f) => f.kind === 'action') },
    { key: 'native', label: t('Native'), about: t('Yours, written by hand in highlevel/native/, once per language.'), items: fns.filter((f) => f.kind === 'native') },
  ];
  const standard = {};
  for (const f of fns.filter((x) => x.kind === 'standard')) (standard[f.name.split('.')[0]] = standard[f.name.split('.')[0]] || []).push(f);
  for (const [space, items] of Object.entries(standard)) {
    groups.push({ key: space, label: NAMESPACES[space] || space, about: '', items, standard: true });
  }
  return groups;
}

/// A function's description: a standard one's in the console's language, your
/// own as you wrote it.
const fnAbout = (f) => (f.kind === 'standard' ? t.sent(f.about || '') : f.about || '');

function FnCard(f) {
  const on = S.drawer && ((S.drawer.type === 'fn' && S.drawer.fn === f.name) || (S.drawer.type === 'action' && S.drawer.action === f.name));
  const ref = f.kind === 'action' ? named('action', f.name) : null;
  const uses = f.kind === 'standard' ? null : usesOf(f.name);
  const used = uses ? uses.served.length + uses.callers.length : 0;
  const state = f.kind === 'native' ? nativeState()[f.name] : null;
  const open = () => (f.kind === 'action' ? openPanel('action', { action: f.name }) : openPanel('fn', { fn: f.name }));
  return h('article', {
    class: 'fn-card fn-' + f.kind + (on ? ' on' : ''), id: 'fn-' + f.name, tabindex: '0', role: 'button', 'data-search': (f.name + ' ' + (f.about || '') + ' ' + fnAbout(f) + ' ' + f.kind).toLowerCase(),
    onclick: open, onkeydown: (e) => { if (e.key === 'Enter') open(); },
  },
    h('div', { class: 'fn-head' }, h('strong', { class: 'fn-name' }, f.name),
      f.kind === 'action' && TestChip(f.name),
      f.kind === 'native' && tag(state === 'written' ? t('written') : t('stub'), state === 'written' ? 'ok' : 'warn'),
      f.uses && [].concat(f.uses).map((u) => tag(t('needs {feature}', { feature: u })))),
    h('div', { class: 'fn-sig' }, signatureOf(f)),
    f.about && h('p', { class: 'fn-about' }, fnAbout(f)),
    f.kind !== 'standard' && h('div', { class: 'fn-foot' },
      ref && t.n((ref.entry.steps || []).length, '{n} step', '{n} steps'),
      ref && ' · ', used ? t.n(used, 'used in {n} place', 'used in {n} places') : t('not used yet')));
}

function LibraryRail() {
  const groups = libraryGroups();
  return h('nav', { class: 'rail rail-library' },
    h('input', { type: 'search', class: 'rail-filter', placeholder: t('Find a function…'), value: S.fnFilter || '', spellcheck: 'false', oninput: (e) => { S.fnFilter = e.target.value; filterLibrary(); } }),
    h('button', { class: 'new-lane new-entry new-fn', type: 'button', onclick: () => openPanel('new-action') }, t('+ New function')),
    h('div', { class: 'rail-head' }, t('Yours')),
    groups.filter((g) => !g.standard).map((g) => h('a', { class: 'rail-link', href: '#lib-' + g.key, onclick: (e) => { e.preventDefault(); libraryGo(g.key); } }, g.label, h('span', { class: 'sub' }, g.items.length))),
    h('div', { class: 'rail-head' }, t('Standard')),
    groups.filter((g) => g.standard).map((g) => h('a', { class: 'rail-link', href: '#lib-' + g.key, onclick: (e) => { e.preventDefault(); libraryGo(g.key); } }, g.label, h('span', { class: 'sub mono' }, g.key))),
    h('div', { class: 'rail-foot' },
      h('button', { class: 'rail-link', onclick: () => openPanel('functions', { adding: true }) }, t('Declare a native function')),
      h('button', { class: 'rail-link', onclick: () => switchView('board') }, t('Storyboard')),
      h('button', { class: 'rail-link', onclick: () => openPanel('app') }, t('App settings'))));
}

function libraryGo(key) {
  const el = document.getElementById('lib-' + key);
  if (el) el.scrollIntoView({ block: 'start', behavior: 'smooth' });
}

function filterLibrary() {
  const want = (S.fnFilter || '').trim().toLowerCase();
  for (const el of root.querySelectorAll('.fn-card')) el.hidden = !!want && !el.dataset.search.includes(want);
  for (const group of root.querySelectorAll('.lib-group')) group.hidden = !!want && ![...group.querySelectorAll('.fn-card')].some((el) => !el.hidden);
  const none = root.querySelector('.lib-none');
  if (none) none.hidden = !want || [...root.querySelectorAll('.fn-card')].some((el) => !el.hidden);
}

function Library() {
  freshTests();
  const groups = libraryGroups();
  const mine = groups.filter((g) => !g.standard);
  const made = h('main', { class: 'library', 'data-view': 'library' },
    h('header', { class: 'lib-top page-head slim' },
      h('div', { class: 'page-head-main' }, h('h1', {}, t('Function library')),
        h('p', { class: 'page-sub' }, t('Everything a step can call. Open one to call it with arguments: a dry run, in which nothing is written, sent or started.'))),
      TestsSummary()),
    mine.map((g) => h('section', { class: 'lib-group lib-own', id: 'lib-' + g.key },
      h('header', { class: 'lib-head' }, h('h2', {}, g.label), h('span', { class: 'n' }, g.items.length), h('p', { class: 'muted' }, g.about),
        g.key === 'actions' ? button(t('+ New function'), () => openPanel('new-action'), 'small') : button(t('+ Native function'), () => openPanel('functions', { adding: true }), 'small')),
      h('div', { class: 'fn-grid' }, g.items.map(FnCard),
        !g.items.length && h('p', { class: 'lib-empty muted' }, g.key === 'actions' ? t('None yet. A function of your own is an action: steps that take something and can give something back.') : t('None yet. Declare one for what the steps cannot say.'))))),
    h('h2', { class: 'lib-divider' }, t('Standard'), h('span', { class: 'muted' }, t('Built in. Highlevel writes each one in every language it emits.'))),
    groups.filter((g) => g.standard).map((g) => h('section', { class: 'lib-group lib-standard', id: 'lib-' + g.key },
      h('header', { class: 'lib-head' }, h('h2', {}, g.label), h('span', { class: 'n mono' }, g.key + '.')),
      h('div', { class: 'fn-grid' }, g.items.map(FnCard)))),
    h('p', { class: 'lib-none muted', hidden: true }, t('No function matches.')));
  return made;
}

// ---------------------------------------------------------------- one function, called

/// What is typed for a parameter, as the value that is given: an id for a record, a number for a number.
function givenValue(text, type) {
  const t = String(text == null ? '' : text).trim();
  if (t === '') return undefined;
  const base = String(type || 'any').replace(/\?$/, '');
  if (base === 'boolean' && (t === 'true' || t === 'false')) return t === 'true';
  if (base.endsWith('[]') || base === 'list' || base === 'any') {
    try { return JSON.parse(t); } catch (e) { return text; }
  }
  if ((/^(integer|decimal|money)$/.test(base) || /^[A-Z]/.test(base)) && /^-?\d+(\.\d+)?$/.test(t)) return Number(t);
  return text;
}

function ArgInput(p, values, attr) {
  const base = String(p.type).replace(/\?$/, '');
  const more = { [attr]: p.name, placeholder: /^[A-Z]/.test(base) && !base.endsWith('[]') ? t('the id of {a_model}', { a_model: an(base) }) : base.endsWith('[]') || base === 'list' ? t('a list, as JSON: [1, 2]') : base };
  const set = (v) => { values[p.name] = v; };
  if (base === 'boolean') return select(values[p.name] || '', [['', '—'], ['true', t('Yes')], ['false', t('No')]], set, more);
  return input(values[p.name] || '', set, more);
}

function CallResult(result) {
  if (!result) return null;
  if (result.error) return h('div', { class: 'outcome tone-bad fn-result' }, h('p', { class: 'outcome-broke' }, result.error));
  const o = result.outcome || {};
  const stood = result.pretended || [];
  const plain = o.value == null || typeof o.value !== 'object';
  return h('div', { class: 'outcome fn-result tone-' + (o.kind === 'failed' ? (o.broke ? 'bad' : 'no') : 'ok') },
    o.kind === 'failed'
      ? h('div', { class: 'outcome-end' }, h('b', { class: 'outcome-status' }, t('Fails')), h('span', {}, o.message))
      : h('div', { class: 'outcome-end' }, h('span', { class: 'muted' }, t('Gives back')), h('b', { class: 'fn-value mono' }, o.value == null ? t('nothing') : plain ? JSON.stringify(o.value) : o.shown)),
    o.kind !== 'failed' && !plain && Json(o.value),
    stood.map((p) => h('p', { class: 'fx-note' }, t('{name} was not run: {why}', { name: p.function, why: p.why }))));
}

DRAWERS.fn = (d) => {
  const f = fnOf(d.fn);
  if (!f) return DRAWERS.missing();
  if (!d.args) d.args = {};
  const native = f.kind === 'native';
  const uses = usesOf(f.name);
  const state = native ? nativeState()[f.name] : null;
  const call = async () => {
    const data = {};
    for (const p of f.params) {
      const value = givenValue(d.args[p.name], p.type);
      if (value !== undefined) data[p.name] = value;
    }
    const args = { name: f.name, data };
    if (native && String(d.pretend || '').trim()) {
      let value = d.pretend.trim();
      try { value = JSON.parse(value); } catch (e) { /* taken as text */ }
      args.pretend = { [f.name]: value };
    }
    d.busy = true;
    let answer;
    try { answer = await tool('fn_call', args); } catch (e) { answer = { ok: false, text: t('The console is not answering.') }; }
    d.busy = false;
    d.result = answer.ok && answer.data ? answer.data : { error: problems(answer)[0].text };
    redrawDrawer();
  };
  const step = { call: f.name };
  if (f.params.length) step.args = f.params.map((p) => '$' + p.name);
  if (f.returns) step.as = 'result';
  return {
    over: native ? t('Native function') : t('Standard function'),
    title: f.name,
    body: [
      h('p', { class: 'fn-sig big' }, h('strong', {}, f.name), signatureOf(f)),
      f.about && para(fnAbout(f)),
      f.uses && [].concat(f.uses).length ? para(t('It needs {features}, which the app turns on in its settings.', { features: [].concat(f.uses).map((u, i) => [i ? ', ' : '', code(u)]) })) : null,
      native && para(state === 'written' ? t('Its body is in {file}: written.', { file: code(nativeFile(f.name)) }) : t('Its body is in {file}: still a stub. Write it by hand, or ask the agent to.', { file: code(nativeFile(f.name)) })),
      sec(t('Call it'),
        f.params.map((p) => field(p.name, ArgInput(p, d.args, 'data-arg'), p.type)),
        !f.params.length && para(t('It takes nothing.')),
        native && field(t('Taken to return'), input(d.pretend || '', (v) => { d.pretend = v; }, { 'data-arg-pretend': f.name, placeholder: f.returns || t('nothing') }),
          t('A native function is written by hand, so a dry run does not run it. It answers with what is written here, or with something plausible.')),
        h('div', { class: 'actions' }, button(d.busy ? t('Calling…') : t('Call it'), call, 'primary', { 'data-call': f.name })),
        CallResult(d.result)),
      sec(t('In a step'), h('pre', { class: 'fn-step' }, JSON.stringify(step)), para(t('Add it from any step list: “Call a function”, then {name}.', { name: code(f.name) }))),
      sec(t('Where it is used'),
        h('ul', { class: 'list' },
          uses.callers.map((name) => h('li', { class: 'pick-row', onclick: () => openPanel(named('job', name) ? 'job' : 'action', { [named('job', name) ? 'job' : 'action']: name }) }, t('a step of {name}', { name: h('strong', {}, name) }))),
          !uses.callers.length && h('li', { class: 'muted' }, t('No step calls it yet.')))),
      native && sec(t('Change it'), h('div', { class: 'actions' }, button(t('Native functions'), () => openPanel('functions')))),
    ],
  };
};

// ---------------------------------------------------------------- the tests of an action

const pretty = (value) => JSON.stringify(value, null, 2);
const listText = (list) => (list ? (list.length ? list.join(', ') : 'none') : '');

/// What a test expects, in a line.
function expectText(test) {
  const e = test.expect || {};
  const parts = [];
  if (e.fails != null) parts.push(e.status ? t('refuses with “{message}” ({status})', { message: e.fails, status: e.status }) : t('refuses with “{message}”', { message: e.fails }));
  else if (e.returns !== undefined) parts.push(typeof e.returns === 'string' ? t('gives back “{value}”', { value: e.returns }) : t('gives back {value}', { value: JSON.stringify(e.returns) }));
  for (const [model, rows] of Object.entries(e.records || {})) {
    for (const row of rows) {
      const fields = t.join(Object.entries(row).filter(([k]) => k !== 'id').map(([k, v]) => k + ' ' + asText(v)));
      parts.push(fields ? t('leaves {record} with {fields}', { record: lower(model) + ' #' + row.id, fields }) : t('leaves {record} in place', { record: lower(model) + ' #' + row.id }));
    }
  }
  if (e.tells) parts.push(e.tells.length ? t('tells {names}', { names: t.join(e.tells) }) : t('tells nobody'));
  if (e.starts) parts.push(e.starts.length ? t('starts {names}', { names: t.join(e.starts) }) : t('starts nothing'));
  if (e.sends) parts.push(e.sends.length ? t('sends {requests}', { requests: t.join(e.sends.map((r) => String(r.method).toUpperCase() + ' ' + r.url)) }) : t('sends no request'));
  return parts.length ? parts.join(' · ') : t('only that it works');
}

function testForm(a, t) {
  const e = (t && t.expect) || {};
  const given = {};
  for (const [name, value] of Object.entries((t && t.given) || {})) given[name] = asText(value);
  return {
    was: t ? t.name : null, name: t ? t.name : '', given, as: (t && t.as) || '', now: (t && t.now) || '',
    records: t && t.records ? pretty(t.records) : '', pretend: t && t.pretend ? pretty(t.pretend) : '',
    expect: e.fails != null ? 'fails' : e.returns !== undefined ? 'returns' : 'works',
    returns: e.returns === undefined ? '' : asText(e.returns), fails: e.fails || '', status: e.status ? String(e.status) : '',
    leaves: e.records ? pretty(e.records) : '', tells: listText(e.tells), starts: listText(e.starts), sends: e.sends ? pretty(e.sends) : '', tried: null,
  };
}

/// Read the form into the arguments of `add_test`, or say what is wrong with it.
function testArgs(a, f) {
  const args = { action: a.name, name: f.name.trim() };
  if (!args.name) return { error: t('Name the test: what it shows, in a few words.') };
  const given = {};
  for (const p of a.params || []) {
    const value = givenValue(f.given[p.name], p.type + (p.list ? '[]' : ''));
    if (value !== undefined) given[p.name] = value;
  }
  if (Object.keys(given).length) args.given = given;
  for (const [key, label] of [['records', t('The records it starts from')], ['pretend', t('The stand-ins')], ['leaves', t('The records as they are left')]]) {
    if (!f[key].trim()) continue;
    try {
      const value = JSON.parse(f[key]);
      if (!value || typeof value !== 'object' || Array.isArray(value)) return { error: t('{label} are a JSON object, by name.', { label }) };
      args[key] = value;
    } catch (e) {
      return { error: t('{label} are not JSON: {error}', { label, error: e.message }) };
    }
  }
  if (f.as.trim()) args.as = f.as.trim();
  if (f.now.trim()) args.now = f.now.trim();
  if (f.expect === 'returns') {
    if (!f.returns.trim()) return { error: t('Say what it gives back, or expect only that it works.') };
    args.returns = f.returns.trim();
  }
  if (f.expect === 'fails') {
    if (!f.fails.trim()) return { error: t('Write the message it refuses with.') };
    args.fails = f.fails.trim();
    if (f.status.trim()) args.status = f.status.trim();
  }
  for (const key of ['tells', 'starts']) {
    const names = f[key].split(',').map((x) => x.trim()).filter(Boolean);
    if (names.length) args[key] = names;
  }
  if (f.sends.trim()) {
    let sends;
    try { sends = JSON.parse(f.sends); } catch (e) { return { error: t('The requests it sends are not JSON: {error}', { error: e.message }) }; }
    if (!Array.isArray(sends) || sends.some((r) => !r || typeof r !== 'object' || Array.isArray(r) || !r.method || !r.url)) {
      return { error: t('The requests it sends are a JSON list, each with its method and url: [{"method": "POST", "url": "https://…"}].') };
    }
    args.sends = sends.length ? sends : ['none'];
  }
  return { args };
}

/// Expect of the test exactly what the dry run just did.
function expectTried(f, result) {
  const o = result.outcome || {};
  const fx = result.effects || {};
  if (o.kind === 'failed') {
    f.expect = 'fails';
    f.fails = o.message || '';
    f.status = o.status ? String(o.status) : '';
    f.returns = '';
  } else if (o.value == null) {
    f.expect = 'works';
    f.returns = '';
  } else {
    f.expect = 'returns';
    // Of a record, what it says, not when it was written.
    const value = typeof o.value === 'object' && !Array.isArray(o.value)
      ? Object.fromEntries(Object.entries(o.value).filter(([k, v]) => !/(^|_)at$/.test(k) && v != null && typeof v !== 'object'))
      : o.value;
    f.returns = asText(value);
  }
  const leaves = {};
  for (const w of (fx.writes || []).filter((x) => !x.undone && x.what !== 'deleted')) {
    const rows = (leaves[w.model] = leaves[w.model] || []);
    let row = rows.find((r) => r.id === w.id);
    if (!row) rows.push((row = { id: w.id }));
    for (const [name, pair] of Object.entries(w.changes || {})) if (!/(^|_)at$/.test(name)) row[name] = pair[1];
  }
  f.leaves = Object.keys(leaves).length ? pretty(leaves) : '';
  f.tells = listText((fx.told || []).filter((t) => t.state !== 'dropped').map((t) => t.notification));
  f.starts = listText((fx.jobs || []).filter((j) => j.state !== 'dropped').map((j) => j.job));
  // Of the requests, where each went and what it carried; the replies are stand-ins either way.
  const sent = (fx.other || []).filter((o) => o.request).map(({ request: r }) => {
    const one = { method: r.method, url: r.url };
    if (r.headers && typeof r.headers === 'object' && Object.keys(r.headers).length) one.headers = r.headers;
    if (r.body != null && r.body !== '') one.body = r.body;
    return one;
  });
  f.sends = sent.length ? pretty(sent) : '';
}

function TestList(d, ref) {
  const a = ref.entry;
  const tests = a.tests || [];
  const played = playedTests(a.name);
  return h('ul', { class: 'list tests', 'data-action': a.name },
    tests.map((test) => {
      const got = played && played.find((p) => p.name === test.name);
      const state = !got ? 'unknown' : got.ok ? 'ok' : 'bad';
      return h('li', { class: 'test-row pick-row is-' + state, 'data-test': test.name, 'data-state': state, onclick: () => { d.test = testForm(a, test); redrawDrawer(); } },
        h('i', { class: 'test-mark' }, state === 'ok' ? '✓' : state === 'bad' ? '✗' : '·'),
        h('span', { class: 'test-name' }, test.name),
        h('span', { class: 'row-actions' }, h('button', { class: 'x', title: t('Remove the test'), onclick: (e) => { e.stopPropagation(); ask(t('Remove the test “{name}”?', { name: test.name }), { yes: t('Remove it') }).then((yes) => yes && act(tool('remove', { what: 'test', names: [a.name, test.name] }), () => { d.test = null; })); } }, '×')),
        h('span', { class: 'about' }, expectText(test)),
        got && !got.ok && h('ul', { class: 'test-problems' }, got.problems.map((p) => h('li', {}, p))));
    }),
    !tests.length && h('li', { class: 'muted' }, t('No test yet. A test says what the action is given and what is expected of it; it is played each time the steps change.')));
}

function TestForm(d, a) {
  const f = d.test;
  const area = (key, rows, placeholder) => h('textarea', { class: 'mono test-json', rows, spellcheck: 'false', placeholder, 'data-test-field': key, oninput: (e) => { f[key] = e.target.value; } }, f[key]);
  const firstModel = ((a.params || []).find((p) => named('model', p.type)) || {}).type || modelNames()[0] || 'Order';
  const scenario = () => {
    const made = testArgs(a, { ...f, name: f.name || 'draft', expect: 'works' });
    if (made.error) return made;
    const args = { entry: 'action ' + a.name, data: made.args.given || {} };
    for (const key of ['records', 'pretend', 'as', 'now']) if (made.args[key] !== undefined) args[key] = made.args[key];
    return { args };
  };
  const tryIt = async () => {
    const made = scenario();
    if (made.error) return showError([{ text: made.error }]);
    showError(null);
    let answer;
    try { answer = await tool('try', made.args); } catch (e) { answer = { ok: false, text: t('The console is not answering.') }; }
    f.tried = answer.ok && answer.data ? answer.data : { error: problems(answer)[0].text };
    redrawDrawer();
  };
  const save = () => {
    const made = testArgs(a, f);
    if (made.error) return showError([{ text: made.error }]);
    const all = async () => {
      const added = await tool('add_test', made.args);
      // A test that was renamed leaves its old name behind.
      if (added.ok && f.was && f.was !== made.args.name) await tool('remove', { what: 'test', names: [a.name, f.was] });
      return added;
    };
    act(all(), () => { d.test = null; });
  };
  const tried = f.tried;
  return h('div', { class: 'test-form', 'data-test-form': f.was || '' },
    field(t('What it shows'), input(f.name, (v) => { f.name = v; }, { placeholder: t('a paid order takes no more lines'), 'data-test-field': 'name', autofocus: !f.was })),
    (a.params || []).length ? h('div', { class: 'test-given' }, h('span', { class: 'field-label' }, t('It is given')),
      a.params.map((p) => field(p.name, ArgInput({ name: p.name, type: p.type + (p.list ? '[]' : '') }, f.given, 'data-given'), p.optional ? t('{type}, or nothing', { type: p.type }) : p.type))) : null,
    field(t('The records it starts from'), area('records', 4, pretty({ [firstModel]: [{ id: 1 }] })),
      t('By model, as JSON. Say only the fields that matter; the rest are filled in. Left empty, three sample records of each model.')),
    h('details', { class: 'more', open: !!(f.pretend || f.as || f.now), }, h('summary', {}, t('More: stand-ins, who, when')),
      field(t('The stand-ins'), area('pretend', 2, '{"prune_drafts": 4}'), t('By function, as JSON: what a native function returns, the reply to a request ({"http.send": {"status": 201, "json": {…}}}, or a list answered in turn), and the secrets ({"secret.get": {"STRIPE_SECRET": "sk_test_1"}}). Nothing is run or sent in a test.')),
      h('div', { class: 'row2' },
        field(t('Called by'), input(f.as, (v) => { f.as = v; }, { placeholder: t('nobody'), 'data-test-field': 'as' }), t('guest, a user’s id, or a role.')),
        field(t('Played at'), input(f.now, (v) => { f.now = v; }, { placeholder: t('now'), 'data-test-field': 'now' }), '2026-03-14 09:30'))),
    h('div', { class: 'actions' }, button(t('Try it'), tryIt, '', { 'data-test-try': '' }), h('span', { class: 'hint' }, t('A dry run with what is above, to see what it does.'))),
    tried && (tried.error
      ? h('div', { class: 'outcome tone-bad' }, h('p', { class: 'outcome-broke' }, tried.error))
      : h('div', { class: 'test-tried' }, OutcomeBox(tried), Effects(tried),
        h('div', { class: 'actions' }, button(t('Expect exactly this'), () => { expectTried(f, tried); redrawDrawer(); }, 'small', { 'data-test-keep': '' })))),
    h('div', { class: 'test-expect' },
      field(t('It is expected to'), select(f.expect, [['returns', t('Give back')], ['fails', t('Refuse with a message')], ['works', t('Work, whatever it gives back')]], (v) => { f.expect = v; redrawDrawer(); }, { 'data-test-field': 'expect' })),
      f.expect === 'returns' && field(t('What it gives back'), input(f.returns, (v) => { f.returns = v; }, { placeholder: t('50.5  or  {"status": "paid"}'), 'data-test-field': 'returns' }), t('A value, or the fields of a record that matter, as JSON.')),
      f.expect === 'fails' && h('div', { class: 'row2 wide-first' },
        field(t('The message'), input(f.fails, (v) => { f.fails = v; }, { 'data-test-field': 'fails' })),
        field(t('Status'), input(f.status, (v) => { f.status = v; }, { placeholder: t('any'), inputmode: 'numeric', 'data-test-field': 'status' }))),
      field(t('The records as they are left'), area('leaves', 3, pretty({ [firstModel]: [{ id: 1, status: 'paid' }] })), t('Optional. Each is found by its id, and only the fields written are compared.')),
      h('div', { class: 'row2' },
        field(t('It tells'), input(f.tells, (v) => { f.tells = v; }, { placeholder: t('not checked'), 'data-test-field': 'tells' }), t('Notifications, in order. “none” for nothing.')),
        field(t('It starts'), input(f.starts, (v) => { f.starts = v; }, { placeholder: t('not checked'), 'data-test-field': 'starts' }), t('Jobs, in order. “none” for nothing.'))),
      field(t('The requests it sends'), area('sends', 3, '[{"method": "POST", "url": "https://api.example.com/things", "body": {"name": "…"}}]'), t('Optional. In order, as JSON: each one’s method and url, and of its headers and body only what is written. [] for none.'))),
    h('div', { class: 'actions' }, button(f.was ? t('Save the test') : t('Add the test'), save, 'primary', { 'data-test-save': '' }), button(t('Cancel'), () => { d.test = null; showError(null); redrawDrawer(); })));
}

function testsSection(d, ref) {
  const a = ref.entry;
  freshTests();
  return sec(t('Tests'),
    para(t('Each test plays the action from what it is given, as a dry run, and holds what happens against what is expected. They are played whenever the entries change, and by {command}.', { command: code('highlevel fn test') })),
    TestList(d, ref),
    d.test ? TestForm(d, a) : h('div', { class: 'actions' },
      button(t('+ Test'), () => { d.test = testForm(a, null); redrawDrawer(); }, '', { 'data-test-new': '' }),
      (a.tests || []).length ? button(t('Play them again'), () => { S.tests.rev = null; runTests(); }, 'quiet') : null));
}
