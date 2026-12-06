// The Highlevel console: entry points. Every way into the app (an endpoint, a
// schedule, a command, a record changing) and what happens then, drawn as a
// workflow: who gets in, what is checked, what runs, what it sets off, what
// comes back.
'use strict';

const slug = (text) => String(text).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
const EXITS = { 401: 'Not signed in', 403: 'Not allowed', 404: 'No such record', 409: 'Refused', 422: 'What was sent does not fit', 429: 'Too many tries' };
const EVENT_OF = { create: 'created', update: 'updated', delete: 'deleted' };

// Each node drawn gets a number, so that the one clicked can be found again
// after the page is redrawn with its panel open.
let nodeSeq = 0;

/// Whether the panel that is open is about what a node stands for.
function nodeOn(target) {
  const d = S.drawer;
  if (!d || !target || d.type !== target.type) return false;
  const same = (key) => (d[key] == null ? null : d[key]) === (target[key] == null ? null : target[key]);
  if (!['model', 'op', 'job', 'action', 'notification'].every(same)) return false;
  const at = d.path || (d.step != null ? [d.step] : null);
  return target.path ? samePath(at, target.path) : !at;
}

function opener(target, id) {
  if (!target) return {};
  const open = () => openPanel(target.type, target, id);
  return { tabindex: '0', role: 'button', onclick: (e) => { e.stopPropagation(); open(); }, onkeydown: (e) => { if (e.key === 'Enter') { e.stopPropagation(); open(); } } };
}

/// One row of a workflow: a card, the line down to the next row, and what the card sets off to its right.
function Row(card, spawns, wide) {
  const branches = (spawns || []).filter(Boolean);
  return h('div', { class: 'wf-row' },
    h('div', { class: 'wf-col' + (wide ? ' wide' : '') }, card, h('i', { class: 'stem' })),
    branches.length ? h('div', { class: 'wf-spawns' }, branches.map((b) => h('div', { class: 'wf-branch' }, h('i', { class: 'rise' }), b))) : null);
}

const Flow = (rows) => h('div', { class: 'wf-flow' }, rows);

/// A card: one thing that happens. `o.exits` are the statuses it can end the request with,
/// `o.cond` what must hold for it to happen, `o.spawns` the workflows it sets off.
function Node(kind, head, body, o) {
  o = o || {};
  const id = 'n' + (nodeSeq++);
  const card = h('div', { id, class: 'node node-' + kind + (nodeOn(o.target) ? ' on' : '') + (o.target ? ' can' : ''), ...opener(o.target, id) },
    o.cond !== undefined && h('div', { class: 'node-cond' }, 'only if ', condText(o.cond)),
    h('div', { class: 'node-head' }, h('i', { class: 'glyph' }), h('span', { class: 'node-title' + (o.mono ? ' mono' : '') }, head),
      (o.exits || []).map((status) => h('span', { class: 'exit', title: EXITS[status] || 'Refused' }, status))),
    body && h('div', { class: 'node-body' }, body));
  return Row(card, o.spawns);
}

/// A box around the rows that belong together: a job, an action, a branch, a loop.
function Region(kind, head, rows, o) {
  o = o || {};
  const id = 'n' + (nodeSeq++);
  return h('div', { id, class: 'region region-' + kind + (nodeOn(o.target) ? ' on' : '') },
    h('div', { class: 'region-head' + (o.target ? ' can' : ''), ...opener(o.target, id) },
      o.cond !== undefined && h('span', { class: 'node-cond' }, 'only if ', condText(o.cond)), h('i', { class: 'glyph' }), head),
    Flow(rows));
}

// ---------------------------------------------------------------- steps as rows

/// A notification as the card a `notify` step leads to.
function NoteBranch(name) {
  const ref = named('notification', name);
  if (!ref) return Flow([Node('missing', name || 'No notification', 'There is no such notification.')]);
  const n = ref.entry;
  const via = (n.via || []).length ? n.via : ['mail'];
  return Flow([Node('note', n.name, [
    h('p', {}, 'To ' + an(n.to || 'User') + ', ' + via.map((v) => (v === 'mail' ? 'by mail' : 'kept in the app')).join(' and ') + (n.queued ? ', from the queue' : '') + '.'),
    via.includes('mail') && n.subject && h('p', { class: 'mail-line' }, templateText(n.subject)),
  ], { target: { type: 'notification', notification: n.name } })]);
}

/// A job as a box with its steps: how it runs, then what it does.
function JobRow(name, ctx, how) {
  const ref = named('job', name);
  if (!ref) return Node('missing', name || 'No job', 'There is no such job.');
  const j = ref.entry;
  const target = { type: 'job', job: name };
  if (ctx.seen.includes('job:' + name)) return Node('again', [name, ' again'], 'Drawn above: this starts it once more.', { target });
  const mode = (how && how.run) || j.run || 'async';
  const tags = [
    mode === 'sync' ? 'in place' : 'on a queue worker' + (j.queue ? ' “' + j.queue + '”' : ''),
    how && how.delay ? 'after ' + how.delay + ' s' : null,
    how && how.held && mode !== 'sync' ? 'once the writes are kept' : null,
    j.retries ? 'tried ' + j.retries + ' times' : null,
    j.timeout ? 'at most ' + j.timeout + ' s' : null,
  ].filter(Boolean);
  const inner = { seen: [...ctx.seen, 'job:' + name], http: false, held: false };
  const meaning = glossary()[name];
  return Row(Region('job', [h('strong', {}, name), tags.map((t) => h('span', { class: 'how' }, t)), meaning && h('span', { class: 'region-note' }, meaning)],
    StepRows(j.steps, { kind: 'job', ref }, inner), { target }), null, true);
}

/// What a write to a model sets off: its events, and the jobs that listen to them.
function EventBranches(model, on, ctx) {
  const out = [];
  for (const event of ofKind('event').filter((e) => e.entry.model === model && e.entry.on === on)) {
    for (const listener of ofKind('listener').filter((l) => l.entry.event === event.entry.name)) {
      out.push(Flow([
        Node('event', [title(lower(model)), ' ' + on], 'Its observer tells whoever listens.', { target: { type: 'triggers', model } }),
        JobRow(listener.entry.job, ctx, { run: listener.entry.run, held: ctx.held }),
      ]));
    }
  }
  return out;
}

/// The steps of a job or an action, each as a row. `base` is the path of the block they are in.
function StepRows(steps, owner, ctx, base) {
  const entry = owner.ref.entry;
  return (steps || []).map((step, i) => {
    const path = [...(base || []), i];
    const target = { type: owner.kind, [owner.kind]: entry.name, path, step: path[0] };
    const v = verbOf(step);
    const cond = has(step, 'when') && v !== 'if' ? step.when : undefined;
    const bare = { ...step };
    delete bare.when;
    const line = stepLine(bare);
    const term = path.length === 1 ? glossary()[entry.name + '.' + (i + 1)] : null;
    const note = term ? h('p', { class: 'node-aside' }, term) : null;
    const inner = (key) => StepRows(step[key], owner, ctx, [...path, key]);

    if (v === 'if') {
      return Row(h('div', { class: 'fork' },
        Region('if', [h('span', { class: 'mono' }, h('strong', { class: 'verb' }, 'if '), condText(step.if))], inner('then'), { target }),
        (step.else || []).length ? Region('else', [h('span', { class: 'mono' }, h('strong', { class: 'verb' }, 'otherwise'))], inner('else'), { target }) : null), null, true);
    }
    if (v === 'each') {
      return Row(Region('each', [h('span', { class: 'mono' }, h('strong', { class: 'verb' }, 'for each '), h('span', { class: 'ref' }, step.as || 'item'), ' in ', argText(step.each))], inner('do'), { target, cond }), null, true);
    }
    if (v === 'dispatch') {
      return Node('start', line, note, { target, cond, mono: true, spawns: [Flow([JobRow(step.dispatch, ctx, { run: step.run, delay: step.delay, held: ctx.held })])] });
    }
    if (v === 'notify') return Node('tell', line, note, { target, cond, mono: true, spawns: [NoteBranch(step.with)] });
    if (EVENT_OF[v]) {
      const model = v === 'create' ? step.create : String(holds(step[v], scopeAt(entry, path)) || '').replace(/\[\]$/, '');
      return Node('write', line, note, { target, cond, mono: true, spawns: EventBranches(model, EVENT_OF[v], ctx) });
    }
    if (v === 'call' && named('action', step.call)) {
      const called = named('action', step.call);
      if (ctx.seen.includes('action:' + step.call)) return Node('again', line, 'Drawn above.', { target, cond, mono: true });
      const within = { ...ctx, seen: [...ctx.seen, 'action:' + step.call], held: ctx.held || called.entry.transaction !== false };
      return Row(Region('action', [h('span', { class: 'mono' }, line), h('span', { class: 'how' }, 'an action, done in place')],
        StepRows(called.entry.steps, { kind: 'action', ref: called }, within), { target, cond }), null, true);
    }
    if (v === 'return') return Node('answer', line, note, { target, cond, mono: true });
    if (v === 'fail') return Node('fail', line, note, { target, cond, mono: true, exits: ctx.http ? [String(step.status || 422)] : [] });
    if (v === 'stop') return Node('stop', line, note, { target, cond, mono: true });
    return Node(v === 'call' ? 'step' : 'read', line, note, { target, cond, mono: true, exits: v === 'find' && ctx.http ? ['404'] : [] });
  });
}

// ---------------------------------------------------------------- the workflow of each entry point

const Method = (method) => h('b', { class: 'method m-' + String(method).toLowerCase() }, method);
const Whos = (rules) => h('div', { class: 'whos' }, rules.map((w) => h('span', { class: 'who who-' + w.split(':')[0] }, whoText(w))));
const Inputs = (list) => h('ul', { class: 'inputs' }, list.map((f) => h('li', {}, h('span', {}, f.name, f.required ? h('i', { class: 'req' }, '*') : ''), h('span', { class: 'ty' }, f.type))));
const Chips = (list, more) => h('div', { class: 'chips' }, list.slice(0, 8).map((f) => h('span', { class: 'chip' }, f)), list.length > 8 && h('span', { class: 'chip' }, '+' + (list.length - 8)), more);

const AUTH_WORDS = { login: 'Sign in', logout: 'Sign out', me: 'Who is signed in', register: 'Create an account' };

function summaryOf(r) {
  if (r.controller === 'AuthController') return AUTH_WORDS[r.operation] || title(r.operation);
  if (r.action) return glossary()[r.action] || title(r.operation);
  const m = r.model;
  return { list: 'List ' + plural(lower(m)), show: 'Show ' + an(m), create: 'Create ' + an(m), update: 'Change ' + an(m), delete: 'Delete ' + an(m) }[r.operation] || title(r.operation);
}

/// What an endpoint does with a request, from the address to the answer.
function HttpRows(r) {
  const model = r.model;
  const op = r.operation;
  const auth = r.controller === 'AuthController';
  const policy = policyOf(model);
  const rules = auth ? [r.allowed] : ((policy && policy.entry.rules && policy.entry.rules[op]) || []);
  const ctrl = controllersOf(model).find((c) => c.entry.api === r.api);
  const open = rules.includes('public');
  const ctx = { seen: [], http: true, held: false };
  const rows = [];
  const answer = (status, what, body, target) => rows.push(Node('answer', [h('b', { class: 'status' }, status), ' ', what], body, { target }));
  const record = () => ['the ', lower(model)];

  rows.push(Node('trigger', [Method(r.method), h('span', { class: 'path' }, r.path)], summaryOf(r),
    { target: auth ? { type: 'app' } : r.action ? { type: 'endpoints', model } : { type: 'table', model } }));
  if ((r.middleware || []).includes('Throttle')) rows.push(Node('gate', 'Not too often', 'At most 6 tries a minute from one address.', { exits: ['429'] }));
  if (r.auth === 'token' && !open) rows.push(Node('gate', 'Signed in', ['The request carries a token from ', code('auth/login'), '.'], { exits: ['401'] }));
  else if (!auth && open) rows.push(Node('gate', 'Open to anyone', 'No token is needed. One that is sent still says who is calling.'));

  if (auth) {
    if (op === 'login') {
      rows.push(Node('input', 'Checks what is sent', Inputs([{ name: 'email', type: 'email', required: true }, { name: 'password', type: 'text', required: true }, { name: 'device_name', type: 'text' }]), { exits: ['422'] }));
      rows.push(Node('gate', 'The email and the password match', null, { exits: ['422'] }));
      rows.push(Node('write', 'Issues a token', 'A new one for this device. The user’s other devices stay signed in.'));
      answer('200', 'a token and the user', Chips(r.fields || []));
    } else if (op === 'register') {
      rows.push(Node('input', 'Checks what is sent', Inputs(['name', 'email', 'password', 'password_confirmation'].map((name) => ({ name, type: name === 'email' ? 'email' : 'text', required: true }))), { exits: ['422'] }));
      rows.push(Node('write', 'Creates the user'));
      rows.push(Node('write', 'Issues a token'));
      answer('201', 'a token and the user', Chips(r.fields || []));
    } else if (op === 'logout') {
      rows.push(Node('write', 'Ends this token', 'The user’s other devices stay signed in.'));
      answer('204', 'nothing');
    } else {
      answer('200', 'the user', Chips(r.fields || []));
    }
    return rows;
  }

  if (/\{[^}]+\}/.test(r.path)) rows.push(Node('gate', ['Finds ', record()], ['By the ', code('{id}'), ' in the address.'], { exits: ['404'] }));
  if (!open) {
    rows.push(Node('gate', 'Allowed', rules.length ? Whos(rules) : 'No one: the policy has no rule for it.', { exits: ['403'], target: { type: 'access', model } }));
  }

  if (r.action) {
    const action = named('action', r.action);
    const inputs = r.inputs || [];
    if (inputs.length) {
      rows.push(Node('input', 'Checks what is sent', Inputs(inputs.map((p) => ({ name: p.name, type: p.type + (p.list ? '[]' : ''), required: !p.optional }))),
        { exits: ['422'], target: { type: 'action', action: r.action } }));
    }
    if (action) {
      const a = action.entry;
      const held = a.transaction !== false;
      rows.push(Row(Region('action', [h('strong', {}, a.name), h('span', { class: 'how' }, held ? 'its writes succeed or fail together' : 'no transaction')],
        StepRows(a.steps, { kind: 'action', ref: action }, { seen: ['action:' + a.name], http: true, held }), { target: { type: 'action', action: a.name } }), null, true));
    } else {
      rows.push(Node('missing', r.action, 'There is no such action.'));
    }
    const back = r.returns;
    if (!back) answer('204', 'nothing');
    else if (named('model', back.type) || back.type === 'User') answer('200', back.list ? 'a list of ' + plural(lower(back.type)) : an(back.type), back.optional ? 'Or nothing, when there is none.' : null);
    else answer('200', [code(back.type + (back.list ? '[]' : '')), back.optional ? ', or nothing' : '']);
    return rows;
  }

  const fields = r.fields || [];
  const shape = { type: 'table', model };
  if (op === 'list') {
    const asks = [...(r.filters || []).map((f) => '?' + f + '='), ...((r.sorts || []).length ? ['?sort='] : []), ...(r.search ? ['?search='] : []), '?per_page='];
    rows.push(Node('input', 'Reads the query', Chips(asks), { exits: (r.filters || []).length ? ['422'] : [], target: shape }));
    rows.push(Node('read', ['Reads a page of ', plural(lower(model))], r.search ? 'A search is answered by the search engine, the rest by the database.' : null));
    answer('200', ['a page of ', plural(lower(model))], Chips(fields), shape);
  } else if (op === 'show') {
    answer('200', record(), Chips(fields), shape);
  } else if (op === 'create' || op === 'update') {
    const req = ctrl && named('request', (ctrl.entry.requests || {})[op]);
    const wanted = (req ? req.entry.fields : []) || [];
    const all = fieldsOf(model);
    rows.push(Node('input', 'Checks what is sent', Inputs(wanted.map((name) => {
      const f = all.find((x) => x.name === name) || { type: 'text' };
      return { name, type: f.type === 'belongs_to' ? f.model + ' id' : f.type, required: op === 'create' && !f.optional && f.default === undefined };
    })), { exits: ['422'], target: { type: 'form', model, op } }));
    rows.push(Node('write', op === 'create' ? ['Stores the new ', lower(model)] : 'Saves what changed', op === 'update' ? 'Only what was sent changes.' : null, { spawns: EventBranches(model, EVENT_OF[op], ctx) }));
    answer(op === 'create' ? '201' : '200', op === 'create' ? ['the new ', lower(model)] : [record(), ' as saved'], Chips(fields), shape);
  } else if (op === 'delete') {
    rows.push(Node('write', ['Deletes ', record()], null, { spawns: EventBranches(model, 'deleted', ctx) }));
    answer('204', 'nothing');
  }
  return rows;
}

function ScheduleRows(s) {
  const ctx = { seen: [], http: false, held: false };
  return [
    Node('trigger', [h('i', { class: 'ic clock' }), s.when], [s.timezone ? 'In ' + s.timezone + '. ' : '', 'The scheduler starts it; nobody asks.'], { target: { type: 'job', job: s.job } }),
    JobRow(s.job, ctx, { run: s.run }),
  ];
}

function CommandRows(c) {
  const ctx = { seen: [], http: false, held: false };
  return [
    Node('trigger', [h('span', { class: 'path' }, 'php artisan ' + c.signature)], [code('--queue'), ' hands it to a queue worker instead.'], { target: { type: 'job', job: c.job } }),
    JobRow(c.job, ctx, { run: 'sync' }),
  ];
}

function EventRows(event) {
  const e = event.entry;
  const ctx = { seen: [], http: false, held: false };
  const listeners = ofKind('listener').filter((l) => l.entry.event === e.name);
  return [
    Node('trigger', [h('i', { class: 'ic rec' }), An(e.model) + ' is ' + e.on], 'Through the API, by a step, or by any code that saves one.', { target: { type: 'triggers', model: e.model } }),
    listeners.map((l) => JobRow(l.entry.job, ctx, { run: l.entry.run })),
    !listeners.length && Node('stop', 'Nothing listens to it yet'),
  ];
}

// ---------------------------------------------------------------- the list of entry points

/// Every way into the app, in groups. Each item knows how to draw its workflow.
function entryGroups() {
  const groups = [];
  const rs = routes();
  const http = (r) => ({
    id: 'ep-' + slug(r.method + '-' + r.path), kind: 'http', search: (r.method + ' ' + r.path + ' ' + summaryOf(r) + ' ' + (r.action || '')).toLowerCase(),
    title: summaryOf(r), label: [Method(r.method), h('span', { class: 'path' }, r.path.replace('/api/' + r.api, '') || '/')], note: r.api, rows: () => HttpRows(r),
  });
  const served = rs.filter((r) => r.controller !== 'AuthController');
  for (const name of [...new Set([...modelNames(), ...served.map((r) => r.model)])]) {
    const items = served.filter((r) => r.model === name).map(http);
    if (items.length) groups.push({ key: 'api-' + slug(name), label: plural(title(name)), about: 'through the API', items });
  }
  const signing = rs.filter((r) => r.controller === 'AuthController').map(http);
  if (signing.length) groups.push({ key: 'auth', label: 'Signing in', about: 'through the API', items: signing });
  const schedules = ofKind('schedule').map((s, i) => ({
    id: 'ep-schedule-' + slug(s.entry.job + '-' + s.entry.when) + '-' + i, kind: 'schedule', search: (s.entry.when + ' ' + s.entry.job).toLowerCase(),
    title: s.entry.job, label: [h('i', { class: 'ic clock' }), s.entry.when], note: 'schedule', rows: () => ScheduleRows(s.entry),
  }));
  if (schedules.length) groups.push({ key: 'schedule', label: 'On a schedule', about: 'started by the clock', items: schedules });
  const commands = ofKind('command').map((c) => ({
    id: 'ep-command-' + slug(c.entry.signature), kind: 'command', search: (c.entry.signature + ' ' + c.entry.job).toLowerCase(),
    title: c.entry.job, label: [h('i', { class: 'ic term' }), h('span', { class: 'path' }, c.entry.signature)], note: 'command', rows: () => CommandRows(c.entry),
  }));
  if (commands.length) groups.push({ key: 'command', label: 'From the terminal', about: 'started by hand', items: commands });
  const events = ofKind('event').map((e) => ({
    id: 'ep-event-' + slug(e.entry.name), kind: 'event', search: (e.entry.model + ' ' + e.entry.on + ' ' + e.entry.name).toLowerCase(),
    title: e.entry.model + ' ' + e.entry.on, label: [h('i', { class: 'ic rec' }), e.entry.model + ' ' + e.entry.on], note: 'record', rows: () => EventRows(e),
  }));
  if (events.length) groups.push({ key: 'event', label: 'When a record changes', about: 'started by the app itself', items: events });
  return groups;
}

const entryCount = () => routes().length + ofKind('schedule').length + ofKind('command').length + ofKind('event').length;

/// Show only the entry points that match what is typed, without redrawing.
function filterEntries() {
  const want = (S.entryFilter || '').trim().toLowerCase();
  for (const el of root.querySelectorAll('[data-search]')) el.hidden = !!want && !el.dataset.search.includes(want);
  for (const group of root.querySelectorAll('[data-group]')) group.hidden = ![...group.querySelectorAll('[data-search]')].some((el) => !el.hidden);
  const none = root.querySelector('.ep-none');
  if (none) none.hidden = !want || [...root.querySelectorAll('.wf')].some((el) => !el.hidden);
  drawMap();
}

function EntryRail() {
  const groups = entryGroups();
  return h('nav', { class: 'rail rail-entry' },
    h('input', { type: 'search', class: 'rail-filter', placeholder: 'Find an entry point…', value: S.entryFilter || '', spellcheck: 'false', oninput: (e) => { S.entryFilter = e.target.value; filterEntries(); } }),
    groups.map((g) => h('div', { 'data-group': g.key, class: 'rail-group' },
      h('div', { class: 'rail-head' }, g.label, h('span', { class: 'sub' }, g.items.length)),
      g.items.map((item) => h('a', { class: 'rail-link ep-link', href: '#' + item.id, title: item.title, 'data-search': item.search, onclick: (e) => { e.preventDefault(); focusId(item.id); } }, item.label)))),
    !groups.length && h('p', { class: 'rail-empty' }, 'None yet.'),
    h('div', { class: 'rail-foot' },
      h('button', { class: 'rail-link', onclick: () => switchView('board') }, 'Storyboard'),
      h('button', { class: 'rail-link', onclick: () => openPanel('app') }, 'App settings')));
}

const LEGEND = [['gate', 'checks, and may refuse'], ['input', 'what is sent'], ['read', 'reads records'], ['write', 'writes records'], ['start', 'starts a job'], ['tell', 'tells someone'], ['answer', 'answers'], ['fail', 'refuses']];

function Workflow(item) {
  return h('article', { class: 'wf wf-' + item.kind, id: item.id, 'data-map': item.kind, 'data-search': item.search },
    h('div', { class: 'cap' }, h('span', { class: 'cap-label' }, item.title), h('span', { class: 'cap-note' }, item.note)),
    Flow(item.rows()));
}

function EntryCanvas() {
  nodeSeq = 0;
  const groups = entryGroups();
  return [
    Notices(),
    h('h1', { class: 'section' }, 'Entry points', h('span', {}, 'Every way into the app, and what happens then: who gets in, what is checked, what runs, what it sets off and what comes back.')),
    h('div', { class: 'legend' }, LEGEND.map(([kind, words]) => h('span', { class: 'node-' + kind }, h('i', { class: 'glyph' }), words)),
      h('span', {}, h('i', { class: 'line solid' }), 'then'), h('span', {}, h('i', { class: 'line dashed' }), 'sets off')),
    groups.map((g) => h('section', { class: 'ep-group', id: 'group-' + g.key, 'data-group': g.key },
      h('header', { class: 'lane-head' }, h('h2', {}, g.label), h('span', { class: 'how' }, g.about + ' · ' + g.items.length + (g.items.length === 1 ? ' way in' : ' ways in'))),
      h('div', { class: 'wfs' }, g.items.map(Workflow)))),
    !groups.length && h('div', { class: 'blank' }, h('p', {}, 'Nothing leads into the app yet. Put an entity in the API, schedule a job, or start one when a record changes.')),
    h('p', { class: 'ep-none muted', hidden: true }, 'No entry point matches.'),
  ];
}
