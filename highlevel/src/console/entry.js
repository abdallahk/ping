// The Highlevel console: entry points. Every way into the app (an endpoint, a
// schedule, a command, a record changing) and what happens then, drawn as a
// workflow: who gets in, what is checked, what runs, what it sets off, what
// comes back.
'use strict';

const slug = (text) => String(text).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
const EXITS = { 401: t('Not signed in'), 403: t('Not allowed'), 404: t('No such record'), 409: t('Refused'), 422: t('What was sent does not fit'), 429: t('Too many tries') };
const EVENT_OF = { create: 'created', update: 'updated', delete: 'deleted' };

// Each node drawn gets a number, so that the one clicked can be found again
// after the page is redrawn with its panel open.
let nodeSeq = 0;

/// Whether the panel that is open is about what a node stands for.
function nodeOn(target) {
  const d = S.drawer;
  if (!d || !target || d.type !== target.type || d.insert) return false;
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
  const card = h('div', { id, class: 'node node-' + kind + (nodeOn(o.target) ? ' on' : '') + (o.target ? ' can' : ''), 'data-at': o.at, ...opener(o.target, id) },
    o.cond !== undefined && h('div', { class: 'node-cond' }, t('only if {condition}', { condition: condText(o.cond) })),
    h('div', { class: 'node-head' }, h('i', { class: 'glyph' }), h('span', { class: 'node-title' + (o.mono ? ' mono' : '') }, head),
      (o.exits || []).map((status) => h('span', { class: 'exit', title: EXITS[status] || t('Refused') }, status))),
    body && h('div', { class: 'node-body' }, body));
  return Row(card, o.spawns);
}

/// A box around the rows that belong together: a job, an action, a branch, a loop.
function Region(kind, head, rows, o) {
  o = o || {};
  const id = 'n' + (nodeSeq++);
  return h('div', { id, class: 'region region-' + kind + (nodeOn(o.target) ? ' on' : ''), 'data-at': o.at, 'data-branch': o.branch },
    h('div', { class: 'region-head' + (o.target ? ' can' : ''), ...opener(o.target, id) },
      o.cond !== undefined && h('span', { class: 'node-cond' }, t('only if {condition}', { condition: condText(o.cond) })), h('i', { class: 'glyph' }), head),
    Flow(rows));
}

// ---------------------------------------------------------------- steps as rows

/// A notification as the card a `notify` step leads to.
function NoteBranch(name, at) {
  const ref = named('notification', name);
  if (!ref) return Flow([Node('missing', name || t('No notification'), t('There is no such notification.'), { at })]);
  const n = ref.entry;
  const via = (n.via || []).length ? n.via : ['mail'];
  const channels = via.map((v) => (v === 'mail' ? t('by mail') : t('kept in the app'))).reduce((a, b) => t('{a} and {b}', { a, b }));
  return Flow([Node('note', n.name, [
    h('p', {}, n.queued ? t('To {who}, {channels}, from the queue.', { who: an(n.to || 'User'), channels }) : t('To {who}, {channels}.', { who: an(n.to || 'User'), channels })),
    via.includes('mail') && n.subject && h('p', { class: 'mail-line' }, templateText(n.subject)),
  ], { at, target: { type: 'notification', notification: n.name } })]);
}

/// A job as a box with its steps: how it runs, then what it does.
function JobRow(name, ctx, how) {
  const ref = named('job', name);
  const at = (ctx.pre || '') + name;
  if (!ref) return Node('missing', name || t('No job'), t('There is no such job.'), { at });
  const j = ref.entry;
  const target = { type: 'job', job: name };
  if (ctx.seen.includes('job:' + name)) return Node('again', t('{name} again', { name }), t('Drawn above: this starts it once more.'), { target, at });
  const mode = (how && how.run) || j.run || 'async';
  const tags = [
    mode === 'sync' ? t('in place') : j.queue ? t('on a queue worker “{queue}”', { queue: j.queue }) : t('on a queue worker'),
    how && how.delay ? t('after {seconds} s', { seconds: how.delay }) : null,
    how && how.held && mode !== 'sync' ? t('once the writes are kept') : null,
    j.retries ? t.n(j.retries, 'tried {n} times', 'tried {n} times') : null,
    j.timeout ? t('at most {seconds} s', { seconds: j.timeout }) : null,
  ].filter(Boolean);
  const inner = { seen: [...ctx.seen, 'job:' + name], http: false, held: false, pre: ctx.pre || '' };
  const meaning = glossary()[name];
  return Row(Region('job', [h('strong', {}, name), tags.map((t) => h('span', { class: 'how' }, t)), meaning && h('span', { class: 'region-note' }, meaning)],
    StepRows(j.steps, { kind: 'job', ref }, inner), { target, at }), null, true);
}

/// What a write to a model sets off: its events, and the jobs that listen to them.
/// `at` is the place of the write. A listener hands its job over at once: it does
/// not wait for the writes to be kept.
function EventBranches(model, on, ctx, at) {
  const out = [];
  for (const event of ofKind('event').filter((e) => e.entry.model === model && e.entry.on === on)) {
    for (const listener of ofKind('listener').filter((l) => l.entry.event === event.entry.name)) {
      out.push(Flow([
        Node('event', [title(lower(model)), ' ' + on], t('Its observer tells whoever listens.'), { at: at + '>' + event.entry.name, target: { type: 'triggers', model } }),
        JobRow(listener.entry.job, { ...ctx, pre: at + '>' + event.entry.name + '>' }, { run: listener.entry.run }),
      ]));
    }
  }
  return out;
}

/// A place between two steps where one can be added: the plus on the line.
function AddPoint(owner, path, where) {
  const name = owner.ref.entry.name;
  const d = S.drawer;
  const on = !!d && d.insert && d.type === owner.kind && d[owner.kind] === name && samePath(d.path, path);
  const id = 'n' + (nodeSeq++);
  const open = (e) => { e.stopPropagation(); openPanel(owner.kind, { [owner.kind]: name, path, insert: true }, id); };
  const point = h('button', { id, type: 'button', class: 'add-point' + (on ? ' on' : ''), title: t('Add a step here'), 'aria-label': t('Add a step here, in {name}', { name }), onclick: open }, '+', where === 'last' && h('span', {}, t('step')));
  return where ? h('div', { class: 'wf-row add-row add-' + where }, h('div', { class: 'wf-col' }, point)) : point;
}

/// The steps of a job or an action, each as a row, with a place to add one before, between and after them.
/// `base` is the path of the block they are in.
function StepRows(steps, owner, ctx, base) {
  const rows = StepCards(steps, owner, ctx, base);
  const at = (i) => [...(base || []), i];
  rows.forEach((row, i) => {
    const stem = i < rows.length - 1 && row.querySelector(':scope > .wf-col > .stem');
    if (stem) stem.append(AddPoint(owner, at(i + 1)));
  });
  return [rows.length ? AddPoint(owner, at(0), 'first') : null, ...rows, AddPoint(owner, at(rows.length), 'last')];
}

function StepCards(steps, owner, ctx, base) {
  const entry = owner.ref.entry;
  return (steps || []).map((step, i) => {
    const path = [...(base || []), i];
    // The place of the step, as a dry run names it: `PayOrder:2`, `ShipPaidOrders:2.do.1`.
    const at = (ctx.pre || '') + entry.name + ':' + path.map((p) => (typeof p === 'number' ? p + 1 : p)).join('.');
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
      return Row(h('div', { class: 'fork', 'data-at': at },
        Region('if', [h('span', { class: 'mono' }, h('strong', { class: 'verb' }, t('if')), ' ', condText(step.if))], inner('then'), { target, branch: 'then' }),
        (step.else || []).length ? Region('else', [h('span', { class: 'mono' }, h('strong', { class: 'verb' }, t('otherwise')))], inner('else'), { target, branch: 'else' }) : null), null, true);
    }
    if (v === 'each') {
      return Row(Region('each', [h('span', { class: 'mono' }, h('strong', { class: 'verb' }, t('for each')), ' ', t('{item} in {list}', { item: h('span', { class: 'ref' }, step.as || 'item'), list: argText(step.each) }))], inner('do'), { target, cond, at }), null, true);
    }
    if (v === 'dispatch') {
      return Node('start', line, note, { target, cond, at, mono: true, spawns: [Flow([JobRow(step.dispatch, { ...ctx, pre: at + '>' }, { run: step.run, delay: step.delay, held: ctx.held })])] });
    }
    if (v === 'notify') return Node('tell', line, note, { target, cond, at, mono: true, spawns: [NoteBranch(step.with, at + '>' + step.with)] });
    if (EVENT_OF[v]) {
      const model = v === 'create' ? step.create : String(holds(step[v], scopeAt(entry, path)) || '').replace(/\[\]$/, '');
      return Node('write', line, note, { target, cond, at, mono: true, spawns: EventBranches(model, EVENT_OF[v], ctx, at) });
    }
    if (v === 'call' && named('action', step.call)) {
      const called = named('action', step.call);
      if (ctx.seen.includes('action:' + step.call)) return Node('again', line, t('Drawn above.'), { target, cond, at, mono: true });
      const within = { ...ctx, seen: [...ctx.seen, 'action:' + step.call], held: ctx.held || called.entry.transaction !== false, pre: at + '>' };
      return Row(Region('action', [h('span', { class: 'mono' }, line), h('span', { class: 'how' }, t('an action, done in place'))],
        StepRows(called.entry.steps, { kind: 'action', ref: called }, within), { target, cond, at: at + ' ' + at + '>' + step.call }), null, true);
    }
    if (v === 'return') return Node('answer', line, note, { target, cond, at, mono: true });
    if (v === 'fail') return Node('fail', line, note, { target, cond, at, mono: true, exits: ctx.http ? [String(step.status || 422)] : [] });
    if (v === 'stop') return Node('stop', line, note, { target, cond, at, mono: true });
    return Node(v === 'call' ? 'step' : 'read', line, note, { target, cond, at, mono: true, exits: v === 'find' && ctx.http ? ['404'] : [] });
  });
}

// ---------------------------------------------------------------- the workflow of each entry point

const Method = (method) => h('b', { class: 'method m-' + String(method).toLowerCase() }, method);
const Whos = (rules) => h('div', { class: 'whos' }, rules.map((w) => h('span', { class: 'who who-' + w.split(':')[0] }, whoText(w))));
const Inputs = (list) => h('ul', { class: 'inputs' }, list.map((f) => h('li', {}, h('span', {}, f.name, f.required ? h('i', { class: 'req' }, '*') : ''), h('span', { class: 'ty' }, f.type))));
const Chips = (list, more) => h('div', { class: 'chips' }, list.slice(0, 8).map((f) => h('span', { class: 'chip' }, f)), list.length > 8 && h('span', { class: 'chip' }, '+' + (list.length - 8)), more);

const AUTH_WORDS = { login: t('Sign in'), logout: t('Sign out'), me: t('Who is signed in'), register: t('Create an account') };

function summaryOf(r) {
  if (r.controller === 'AuthController') return AUTH_WORDS[r.operation] || title(r.operation);
  if (r.action) return glossary()[r.action] || title(r.operation);
  const m = r.model;
  return { list: t('List {models}', { models: many(m) }), show: t('Show {a_model}', { a_model: an(m) }), create: t('Create {a_model}', { a_model: an(m) }), update: t('Change {a_model}', { a_model: an(m) }), delete: t('Delete {a_model}', { a_model: an(m) }) }[r.operation] || title(r.operation);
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
  const ctx = { seen: [], http: true, held: false, pre: '' };
  const rows = [];
  const answer = (status, what, body, target) => rows.push(Node('answer', [h('b', { class: 'status' }, status), ' ', what], body, { target, at: 'answer' }));
  const record = () => t('the {model}', { model: lower(model) });

  rows.push(Node('trigger', [Method(r.method), h('span', { class: 'path' }, r.path)], summaryOf(r),
    { at: 'trigger', target: auth ? { type: 'app' } : r.action ? { type: 'endpoints', model } : { type: 'table', model } }));
  if ((r.middleware || []).includes('Throttle')) rows.push(Node('gate', t('Not too often'), t('At most 6 tries a minute from one address.'), { at: 'throttle', exits: ['429'] }));
  if (r.auth === 'token' && !open) rows.push(Node('gate', t('Signed in'), t('The request carries a token from {path}.', { path: code('auth/login') }), { at: 'auth', exits: ['401'] }));
  else if (!auth && open) rows.push(Node('gate', t('Open to anyone'), t('No token is needed. One that is sent still says who is calling.'), { at: 'auth' }));

  if (auth) {
    if (op === 'login') {
      rows.push(Node('input', t('Checks what is sent'), Inputs([{ name: 'email', type: 'email', required: true }, { name: 'password', type: 'text', required: true }, { name: 'device_name', type: 'text' }]), { at: 'input', exits: ['422'] }));
      rows.push(Node('gate', t('The email and the password match'), null, { at: 'match', exits: ['422'] }));
      rows.push(Node('write', t('Issues a token'), t('A new one for this device. The user’s other devices stay signed in.'), { at: 'token' }));
      answer('200', t('a token and the user'), Chips(r.fields || []));
    } else if (op === 'register') {
      rows.push(Node('input', t('Checks what is sent'), Inputs(['name', 'email', 'password', 'password_confirmation'].map((name) => ({ name, type: name === 'email' ? 'email' : 'text', required: true }))), { at: 'input', exits: ['422'] }));
      rows.push(Node('write', t('Creates the user'), null, { at: 'work' }));
      rows.push(Node('write', t('Issues a token'), null, { at: 'token' }));
      answer('201', t('a token and the user'), Chips(r.fields || []));
    } else if (op === 'logout') {
      rows.push(Node('write', t('Ends this token'), t('The user’s other devices stay signed in.'), { at: 'token' }));
      answer('204', t('nothing'));
    } else {
      answer('200', t('the user'), Chips(r.fields || []));
    }
    return rows;
  }

  if (/\{[^}]+\}/.test(r.path)) rows.push(Node('gate', t('Finds the {model}', { model: lower(model) }), t('By the {id} in the address.', { id: code('{id}') }), { at: 'find', exits: ['404'] }));
  if (!open) {
    rows.push(Node('gate', t('Allowed'), rules.length ? Whos(rules) : t('No one: the policy has no rule for it.'), { at: 'allow', exits: ['403'], target: { type: 'access', model } }));
  }

  if (r.action) {
    const action = named('action', r.action);
    const inputs = r.inputs || [];
    if (inputs.length) {
      rows.push(Node('input', t('Checks what is sent'), Inputs(inputs.map((p) => ({ name: p.name, type: p.type + (p.list ? '[]' : ''), required: !p.optional }))),
        { at: 'input', exits: ['422'], target: { type: 'action', action: r.action } }));
    }
    if (action) {
      const a = action.entry;
      const held = a.transaction !== false;
      rows.push(Row(Region('action', [h('strong', {}, a.name), h('span', { class: 'how' }, held ? t('its writes succeed or fail together') : t('no transaction'))],
        StepRows(a.steps, { kind: 'action', ref: action }, { seen: ['action:' + a.name], http: true, held, pre: '' }), { at: a.name, target: { type: 'action', action: a.name } }), null, true));
    } else {
      rows.push(Node('missing', r.action, t('There is no such action.')));
    }
    const back = r.returns;
    if (!back) answer('204', t('nothing'));
    else if (named('model', back.type) || back.type === 'User') answer('200', back.list ? t('a list of {models}', { models: many(back.type) }) : an(back.type), back.optional ? t('Or nothing, when there is none.') : null);
    else answer('200', back.optional ? t('{type}, or nothing', { type: code(back.type + (back.list ? '[]' : '')) }) : code(back.type + (back.list ? '[]' : '')));
    return rows;
  }

  const fields = r.fields || [];
  const shape = { type: 'table', model };
  if (op === 'list') {
    const asks = [...(r.filters || []).map((f) => '?' + f + '='), ...((r.sorts || []).length ? ['?sort='] : []), ...(r.search ? ['?search='] : []), '?per_page='];
    rows.push(Node('input', t('Reads the query'), Chips(asks), { at: 'input', exits: (r.filters || []).length ? ['422'] : [], target: shape }));
    rows.push(Node('read', t('Reads a page of {models}', { models: many(model) }), r.search ? t('A search is answered by the search engine, the rest by the database.') : null, { at: 'work' }));
    answer('200', t('a page of {models}', { models: many(model) }), Chips(fields), shape);
  } else if (op === 'show') {
    answer('200', record(), Chips(fields), shape);
  } else if (op === 'create' || op === 'update') {
    const req = ctrl && named('request', (ctrl.entry.requests || {})[op]);
    const wanted = (req ? req.entry.fields : []) || [];
    const all = fieldsOf(model);
    rows.push(Node('input', t('Checks what is sent'), Inputs(wanted.map((name) => {
      const f = all.find((x) => x.name === name) || { type: 'text' };
      // A relation is sent as the id it points to, under the name of its column.
      return { name: f.type === 'belongs_to' ? name + '_id' : name, type: f.type === 'belongs_to' ? f.model + ' id' : f.type, required: op === 'create' && !f.optional && f.default === undefined };
    })), { at: 'input', exits: ['422'], target: { type: 'form', model, op } }));
    rows.push(Node('write', op === 'create' ? t('Stores the new {model}', { model: lower(model) }) : t('Saves what changed'), op === 'update' ? t('Only what was sent changes.') : null, { at: 'work', spawns: EventBranches(model, EVENT_OF[op], ctx, 'work') }));
    answer(op === 'create' ? '201' : '200', op === 'create' ? t('the new {model}', { model: lower(model) }) : t('the {model} as saved', { model: lower(model) }), Chips(fields), shape);
  } else if (op === 'delete') {
    rows.push(Node('write', t('Deletes the {model}', { model: lower(model) }), null, { at: 'work', spawns: EventBranches(model, 'deleted', ctx, 'work') }));
    answer('204', t('nothing'));
  }
  return rows;
}

function ScheduleRows(s) {
  const ctx = { seen: [], http: false, held: false, pre: '' };
  return [
    Node('trigger', [h('i', { class: 'ic clock' }), s.when], s.timezone ? t('In {zone}. The scheduler starts it; nobody asks.', { zone: s.timezone }) : t('The scheduler starts it; nobody asks.'), { at: 'trigger', target: { type: 'job', job: s.job } }),
    JobRow(s.job, ctx, { run: s.run }),
  ];
}

function CommandRows(c) {
  const ctx = { seen: [], http: false, held: false, pre: '' };
  return [
    Node('trigger', [h('span', { class: 'path' }, commandLine(c.signature))], t('{option} hands it to a queue worker instead.', { option: code('--queue') }), { at: 'trigger', target: { type: 'job', job: c.job } }),
    JobRow(c.job, ctx, { run: 'sync' }),
  ];
}

function EventRows(event) {
  const e = event.entry;
  const ctx = { seen: [], http: false, held: false, pre: '' };
  const listeners = ofKind('listener').filter((l) => l.entry.event === e.name);
  return [
    Node('trigger', [h('i', { class: 'ic rec' }), moment(e.on, 'aModelIs', { a_model: An(e.model) })], t('Through the API, by a step, or by any code that saves one.'), { at: 'trigger', target: { type: 'triggers', model: e.model } }),
    listeners.map((l) => JobRow(l.entry.job, ctx, { run: l.entry.run })),
    !listeners.length && Node('stop', t('Nothing listens to it yet')),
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
    play: { kind: 'http', method: r.method, path: r.path, model: r.model, record: /\{[^}]+\}/.test(r.path) },
  });
  const served = rs.filter((r) => r.controller !== 'AuthController');
  for (const name of [...new Set([...modelNames(), ...served.map((r) => r.model)])]) {
    const items = served.filter((r) => r.model === name).map(http);
    if (items.length) groups.push({ key: 'api-' + slug(name), label: Many(name), about: t('through the API'), items });
  }
  const signing = rs.filter((r) => r.controller === 'AuthController').map(http);
  if (signing.length) groups.push({ key: 'auth', label: t('Signing in'), about: t('through the API'), items: signing });
  const schedules = ofKind('schedule').map((s, i) => ({
    id: 'ep-schedule-' + slug(s.entry.job + '-' + s.entry.when) + '-' + i, kind: 'schedule', search: (s.entry.when + ' ' + s.entry.job).toLowerCase(),
    title: s.entry.job, label: [h('i', { class: 'ic clock' }), s.entry.when], note: t('schedule'), rows: () => ScheduleRows(s.entry), play: { kind: 'schedule', job: s.entry.job, when: s.entry.when, timezone: s.entry.timezone || '' },
  }));
  if (schedules.length) groups.push({ key: 'schedule', label: t('Schedules'), about: t('started by the scheduler'), items: schedules });
  const commands = ofKind('command').map((c) => ({
    id: 'ep-command-' + slug(c.entry.signature), kind: 'command', search: (c.entry.signature + ' ' + c.entry.job).toLowerCase(),
    title: c.entry.job, label: [h('i', { class: 'ic term' }), h('span', { class: 'path' }, c.entry.signature)], note: t('command'), rows: () => CommandRows(c.entry), play: { kind: 'command', command: c.entry.signature, job: c.entry.job },
  }));
  if (commands.length) groups.push({ key: 'command', label: t('Commands'), about: t('run from the terminal'), items: commands });
  const events = ofKind('event').map((e) => ({
    id: 'ep-event-' + slug(e.entry.name), kind: 'event', search: (e.entry.model + ' ' + e.entry.on + ' ' + e.entry.name).toLowerCase(),
    title: e.entry.model + ' ' + e.entry.on, label: [h('i', { class: 'ic rec' }), e.entry.model + ' ' + e.entry.on], note: t('event'), rows: () => EventRows(e), play: { kind: 'event', event: e.entry.name, model: e.entry.model, record: true },
  }));
  if (events.length) groups.push({ key: 'event', label: t('Events'), about: t('when a record is created, updated or deleted'), items: events });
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
    h('input', { type: 'search', class: 'rail-filter', placeholder: t('Find an entry point…'), value: S.entryFilter || '', spellcheck: 'false', oninput: (e) => { S.entryFilter = e.target.value; filterEntries(); } }),
    h('button', { class: 'new-lane new-entry', type: 'button', onclick: () => openPanel('new-entry') }, t('+ New entry point')),
    groups.map((g) => h('div', { 'data-group': g.key, class: 'rail-group' },
      h('div', { class: 'rail-head' }, g.label, h('span', { class: 'sub' }, g.items.length)),
      g.items.map((item) => h('a', { class: 'rail-link ep-link', href: '#' + item.id, title: item.title, 'data-search': item.search, onclick: (e) => { e.preventDefault(); focusId(item.id); } }, item.label)))),
    !groups.length && h('p', { class: 'rail-empty' }, t('None yet.')),
    h('div', { class: 'rail-foot' },
      h('button', { class: 'rail-link', onclick: () => switchView('board') }, t('Storyboard')),
      h('button', { class: 'rail-link', onclick: () => openPanel('app') }, t('App settings'))));
}

const LEGEND_PLAY = t('Add a step where a plus is, and press play for a dry run: it is played in memory on sample records, and nothing is written, sent or started.');
const LEGEND = [['gate', t('checks, and may refuse')], ['input', t('what is sent')], ['read', t('reads records')], ['write', t('writes records')], ['start', t('starts a job')], ['tell', t('tells someone')], ['answer', t('answers')], ['fail', t('refuses')]];

function Workflow(item) {
  const run = runs()[item.id];
  const article = h('article', { class: 'wf wf-' + item.kind + (playOn(item) ? ' on' : ''), id: item.id, 'data-map': item.kind, 'data-search': item.search },
    h('div', { class: 'cap' }, PlayCap(item), h('span', { class: 'cap-label' }, item.title), h('span', { class: 'cap-note' }, item.note)),
    Flow(item.rows()));
  // A dry run that was played stays on the cards until it is cleared or the entries change.
  if (run && run.result) paintRun(article, run);
  return article;
}

function EntryCanvas() {
  nodeSeq = 0;
  const groups = entryGroups();
  return [
    h('h1', { class: 'section' }, t('Entry points'), h('span', {}, t('Every way into the app, and what happens then: who gets in, what is checked, what runs, what it sets off and what comes back.') + ' ' + LEGEND_PLAY)),
    h('div', { class: 'legend' }, LEGEND.map(([kind, words]) => h('span', { class: 'node-' + kind }, h('i', { class: 'glyph' }), words)),
      h('span', {}, h('i', { class: 'line solid' }), t('then')), h('span', {}, h('i', { class: 'line dashed' }), t('sets off'))),
    groups.map((g) => h('section', { class: 'ep-group', id: 'group-' + g.key, 'data-group': g.key },
      h('header', { class: 'lane-head' }, h('h2', {}, g.label), h('span', { class: 'how' }, g.about + ' · ' + t.n(g.items.length, '{n} entry point', '{n} entry points'))),
      h('div', { class: 'wfs' }, g.items.map(Workflow)))),
    !groups.length && h('div', { class: 'blank' }, h('p', {}, t('Nothing leads into the app yet. Add a resource to a model, schedule a job, or add a hook that starts one when a record changes.'))),
    h('div', { class: 'new-lanes' }, h('button', { class: 'new-lane', type: 'button', onclick: () => openPanel('new-entry') }, t('+ Entry point'))),
    h('p', { class: 'ep-none muted', hidden: true }, t('No entry point matches.')),
  ];
}
