// The Highlevel console: logic. Steps of every kind, drawn and edited, and
// what is made of them: jobs, actions, notifications and endpoints.
'use strict';

const actions = () => ofKind('action');
const notifications = () => ofKind('notification');

const VERBS = ['call', 'if', 'each', 'find', 'first', 'query', 'count', 'sum', 'avg', 'min', 'max', 'create', 'update', 'delete', 'dispatch', 'notify', 'return', 'stop', 'fail'];
const VERB_WORDS = {
  call: t('Call a function'), if: t('If … then … else'), each: t('For each in a list'), find: t('Find a record by its id'), first: t('Find the first record that matches'),
  query: t('List the records that match'), count: t('Count the records that match'), sum: t('Add up a field'), avg: t('Average a field'), min: t('Smallest of a field'), max: t('Largest of a field'),
  create: t('Create a record'), update: t('Change a record'), delete: t('Delete a record'), dispatch: t('Start a job'), notify: t('Send a notification'),
  return: t('Give back a value'), stop: t('Stop here'), fail: t('Refuse with a message'),
};
const AGGREGATES = ['sum', 'avg', 'min', 'max'];
const MATCHING = ['first', 'query', 'count', ...AGGREGATES];
const BLOCKS = ['then', 'else', 'do'];
const TESTS = [['is', '='], ['not', '≠'], ['gt', '>'], ['gte', '≥'], ['lt', '<'], ['lte', '≤'], ['in', t('one of')], ['contains', t('contains')], ['starts_with', t('starts with')], ['ends_with', t('ends with')]];
const TEST_WORDS = Object.fromEntries(TESTS);

const has = (object, key) => !!object && Object.prototype.hasOwnProperty.call(object, key);
const verbOf = (step) => VERBS.find((v) => has(step, v)) || 'call';
const isArgObject = (value) => value && typeof value === 'object' && !Array.isArray(value) && (has(value, 'call') || (Object.keys(value).length === 1 && has(value, 'text')));

// ---------------------------------------------------------------- reading steps

/// A value as a step holds it: a reference, a call, a text with values in it, or a plain value.
function argText(arg) {
  if (typeof arg === 'string') {
    if (arg.startsWith('$$')) return h('span', { class: 'lit' }, '“' + arg.slice(1) + '”');
    return arg.startsWith('$') ? h('span', { class: 'ref' }, arg.slice(1)) : h('span', { class: 'lit' }, '“' + arg + '”');
  }
  if (arg && typeof arg === 'object' && has(arg, 'call')) {
    return h('span', { class: 'nested' }, h('strong', {}, arg.call), '(', (arg.args || []).map((a, i) => [i ? ', ' : '', argText(a)]), ')');
  }
  if (arg && typeof arg === 'object' && has(arg, 'text')) return h('span', { class: 'lit' }, '“' + arg.text + '”');
  return h('span', { class: 'lit' }, JSON.stringify(arg));
}

/// A condition the way a person says it: `total > 100`, not `is.greater(total, 100)`.
const COMPARE = { 'is.equal': '=', 'is.greater': '>', 'is.less': '<', 'is.at_least': '≥', 'is.at_most': '≤' };
function condText(cond) {
  if (cond && typeof cond === 'object' && has(cond, 'call')) {
    const args = cond.args || [];
    if (COMPARE[cond.call] && args.length === 2) return [argText(args[0]), ' ' + COMPARE[cond.call] + ' ', argText(args[1])];
    if (cond.call === 'is.not' && args.length === 1) {
      const inner = args[0];
      if (inner && inner.call === 'is.equal' && (inner.args || []).length === 2) return [argText(inner.args[0]), ' ≠ ', argText(inner.args[1])];
      return t('not {condition}', { condition: condText(inner) });
    }
    if (cond.call === 'is.empty' && args.length === 1) return t('{value} is empty', { value: argText(args[0]) });
    if (cond.call === 'is.present' && args.length === 1) return t('{value} is there', { value: argText(args[0]) });
    if ((cond.call === 'is.both' || cond.call === 'is.either') && args.length === 2) return cond.call === 'is.both' ? t('{a} and {b}', { a: condText(args[0]), b: condText(args[1]) }) : t('{a} or {b}', { a: condText(args[0]), b: condText(args[1]) });
  }
  return argText(cond);
}

function whereText(where) {
  return Object.entries(where || {}).map(([name, value], i) => {
    const test = value && typeof value === 'object' && !Array.isArray(value) && !isArgObject(value) ? Object.entries(value)[0] : ['is', value];
    const [op, against] = test || ['is', null];
    const shown = Array.isArray(against) ? against.map((a, k) => [k ? ', ' : '', argText(a)]) : against === null ? h('span', { class: 'lit' }, t('nothing')) : argText(against);
    return [h('span', { class: 'fname' }, name), ' ' + (TEST_WORDS[op] || op) + ' ', shown];
  }).reduce((a, b) => (a ? t('{a} and {b}', { a, b }) : b), null);
}

const setText = (set) => Object.entries(set || {}).map(([name, value], i) => [i ? ', ' : '', h('span', { class: 'fname' }, name), ' = ', argText(value)]);
const sortText = (sort) => [].concat(sort || []).map((s) => (String(s).startsWith('-') ? String(s).slice(1) + ' ↓' : s)).join(', ');

/// One step on one line.
function stepLine(step) {
  const v = verbOf(step);
  const kept = step.as && v !== 'each' ? [h('span', { class: 'ref' }, step.as), ' = '] : '';
  const matching = [has(step, 'where') && Object.keys(step.where || {}).length ? [' ', t('where {conditions}', { conditions: whereText(step.where) })] : '', step.sort ? [' ', t('by {order}', { order: sortText(step.sort) })] : '', step.limit ? [', ', t('at most {limit}', { limit: step.limit })] : ''];
  const args = (step.args || []).map((a, i) => [i ? ', ' : '', argText(a)]);
  const verb = (word) => h('strong', { class: 'verb' }, word);
  let line;
  if (v === 'call') line = [kept, h('strong', {}, step.call), '(', args, ')'];
  else if (v === 'if') line = [verb(t('if')), ' ', condText(step.if)];
  else if (v === 'each') line = [verb(t('for each')), ' ', t('{item} in {list}', { item: h('span', { class: 'ref' }, step.as || 'item'), list: argText(step.each) })];
  else if (v === 'find') line = [kept, verb(t('find')), ' ', step.find, ' ', argText(step.id)];
  else if (v === 'first') line = [kept, verb(t('first')), ' ', step.first, matching];
  else if (v === 'query') line = [kept, verb(t('all')), ' ', plural(String(step.query)), matching];
  else if (v === 'count') line = [kept, verb(t('count')), ' ', plural(String(step.count)), matching];
  else if (AGGREGATES.includes(v)) line = [kept, verb({ sum: t('sum of'), avg: t('avg of'), min: t('min of'), max: t('max of') }[v]), ' ', step[v], matching];
  else if (v === 'create') line = [kept, verb(t('create')), ' ', t('{model} with {values}', { model: step.create, values: setText(step.set) })];
  else if (v === 'update') line = [verb(t('change')), ' ', argText(step.update), ': ', setText(step.set)];
  else if (v === 'delete') line = [verb(t('delete')), ' ', argText(step.delete)];
  else if (v === 'dispatch') line = [verb(t('start')), ' ', step.dispatch, '(', args, ')', step.delay ? [' ', t('in {seconds} s', { seconds: step.delay })] : ''];
  else if (v === 'notify') line = [verb(t('tell')), ' ', argText(step.notify), ': ', step.with || '', (step.args || []).length ? ['(', args, ')'] : ''];
  else if (v === 'return') line = [verb(t('give back')), ' ', argText(step.return)];
  else if (v === 'stop') line = [verb(t('stop'))];
  else line = [verb(t('refuse')), ' ', argText(step.fail), step.status ? h('span', { class: 'muted' }, ' (' + step.status + ')') : ''];
  return [line, has(step, 'when') && v !== 'if' ? h('span', { class: 'muted' }, ' ', t('if {condition}', { condition: condText(step.when) })) : ''];
}

/// The steps inside an `if` or an `each`, small, for a frame on the board.
function InnerSteps(steps) {
  return h('ol', { class: 'inner' }, (steps || []).map((s) => h('li', {}, h('span', { class: 'step-line' }, stepLine(s)), BLOCKS.filter((b) => has(s, b)).map((b) => [b === 'else' && h('span', { class: 'block-label' }, t('else')), InnerSteps(s[b])]))));
}

function StepScreen(step) {
  const v = verbOf(step);
  if (v === 'call') {
    const fn = functions().find((f) => f.name === step.call);
    const args = step.args || [];
    return [
      step.as && h('div', { class: 'as' }, h('span', { class: 'ref' }, step.as), ' ='),
      h('div', { class: 'call' }, h('strong', {}, step.call), fn && fn.kind !== 'standard' ? tag(fn.kind, 'native') : ''),
      h('ul', { class: 'args' }, args.map((arg, i) => h('li', {}, h('span', { class: 'pname' }, fn && fn.params[i] ? fn.params[i].name : t('arg {n}', { n: i + 1 })), argText(arg)))),
      fn && h('p', { class: 'foot' }, t.sent(fn.about || ''), fn.returns ? ' ' + t('Returns {type}.', { type: fn.returns }) : ''),
      !fn && h('p', { class: 'foot bad' }, t('There is no such function.')),
    ];
  }
  return [
    h('div', { class: 'call' }, h('span', { class: 'step-line' }, stepLine({ ...step, when: undefined, ...(has(step, 'when') ? {} : {}) }).slice(0, 1))),
    v === 'if' && [InnerSteps(step.then), has(step, 'else') && [h('span', { class: 'block-label' }, t('else')), InnerSteps(step.else)]],
    v === 'each' && InnerSteps(step.do),
    h('p', { class: 'foot' }, t('{step}.', { step: VERB_WORDS[v] })),
  ];
}

// ---------------------------------------------------------------- what a step can refer to

/// The block of steps a path leads into, and the index in it. A path is
/// `[2]` for the third step, `[2, 'then', 0]` for the first step of its `then`.
function blockAt(steps, path) {
  let list = steps;
  for (let i = 0; i + 1 < path.length; i += 2) {
    const step = list[path[i]];
    if (!step[path[i + 1]]) step[path[i + 1]] = [];
    list = step[path[i + 1]];
  }
  return [list, path[path.length - 1]];
}

const samePath = (a, b) => !!a && !!b && JSON.stringify(a) === JSON.stringify(b);

/// What an argument holds, when the console can tell: a model's name, or `Model[]`.
function holds(arg, scope) {
  if (typeof arg !== 'string' || !arg.startsWith('$')) return null;
  const [head, ...rest] = arg.slice(1).split('.');
  let type = scope[head];
  for (const part of rest) {
    const f = type && fieldsOf(type).find((x) => x.name === part);
    type = f ? (f.type === 'has_many' ? f.model + '[]' : f.model) : null;
  }
  return type || null;
}

/// The names in scope at a path, each with what it holds.
function scopeAt(owner, path) {
  const scope = {};
  for (const p of owner.params || []) scope[p.name] = p.list ? p.type + '[]' : p.type;
  let list = owner.steps || [];
  const at = Array.isArray(path) ? path : [path];
  for (let i = 0; i < at.length; i += 2) {
    list.slice(0, at[i]).forEach((s) => {
      const v = verbOf(s);
      if (!s.as || v === 'each') return;
      const model = s.find || s.first || s.create;
      const fn = v === 'call' ? functions().find((f) => f.name === s.call) : null;
      scope[s.as] = model || (s.query ? s.query + '[]' : v === 'count' ? 'integer' : AGGREGATES.includes(v) ? 'decimal' : fn && fn.returns ? fn.returns : 'any');
    });
    const inside = list[at[i]];
    if (i + 1 >= at.length || !inside) break;
    if (at[i + 1] === 'do' && inside.as) scope[inside.as] = String(holds(inside.each, scope) || 'any').replace(/\[\]$/, '');
    list = inside[at[i + 1]] || [];
  }
  return scope;
}

function refsAt(owner, path) {
  const out = [];
  for (const [name, type] of Object.entries(scopeAt(owner, path))) {
    out.push('$' + name);
    if (!String(type).endsWith('[]')) for (const f of storedFields(type)) out.push('$' + name + '.' + f.name);
  }
  return out;
}

// ---------------------------------------------------------------- editing a step

const argShown = (arg) => (arg === undefined || arg === null ? '' : typeof arg === 'string' ? arg : arg && typeof arg === 'object' && Object.keys(arg).length === 1 && has(arg, 'text') ? arg.text : JSON.stringify(arg));
function argRead(text, type) {
  const t = text.trim();
  if (t.startsWith('$')) return t;
  if (/^[\[{]/.test(t)) { try { return JSON.parse(t); } catch (e) { /* a text that happens to start with a bracket */ } }
  if (/^-?\d+(\.\d+)?$/.test(t) && type !== 'text') return Number(t);
  if ((t === 'true' || t === 'false') && type !== 'text') return t === 'true';
  // A text with a value in it: `Order {order.number}`.
  if (/\{[a-z_][a-z0-9_]*(\.[a-z_][a-z0-9_]*)*\}/.test(text)) return { text };
  return text;
}

/// A step as its form holds it: `where` and `set` as rows, a condition as its parts.
function draftOf(step) {
  const d = copy(step || { call: '', args: [] });
  d._where = Object.entries(d.where || {}).map(([name, value]) => {
    const test = value && typeof value === 'object' && !Array.isArray(value) && !isArgObject(value) ? Object.entries(value)[0] : null;
    const [op, against] = test || ['is', value];
    return { field: name, op, value: Array.isArray(against) ? against.map(argShown).join(', ') : argShown(against) };
  });
  d._set = Object.entries(d.set || {}).map(([name, value]) => ({ field: name, value: argShown(value) }));
  return d;
}

function blankStep(verb) {
  const blank = {
    call: { call: '', args: [] }, if: { if: '', then: [] }, each: { each: '', as: 'item', do: [] }, find: { find: '', id: '', as: '' },
    first: { first: '', as: '' }, query: { query: '', as: '' }, count: { count: '', as: '' }, create: { create: '', as: '' },
    update: { update: '' }, delete: { delete: '' }, dispatch: { dispatch: '', args: [] }, notify: { notify: '', with: '', args: [] },
    return: { return: '' }, stop: { stop: true }, fail: { fail: '' },
  }[verb] || { [verb]: '', as: '' };
  return draftOf(blank);
}

/// The step as it is stored, from what the form holds.
function tidyStep(d) {
  const v = verbOf(d);
  const out = {};
  const value = (x) => (x === undefined ? '' : x);
  const model = MATCHING.includes(v) || v === 'create' || v === 'find' ? String(d[v]).split('.')[0] : null;
  const typeOf = (name) => { const f = model && fieldsOf(model).find((x) => x.name === name); return f && isText(f) ? 'text' : undefined; };
  out[v] = v === 'stop' ? true : value(d[v]);
  if (v === 'find') out.id = value(d.id);
  if ((d.args || []).length && ['call', 'dispatch', 'notify'].includes(v)) out.args = d.args.map(value);
  if (v === 'notify') out.with = d.with || '';
  if (MATCHING.includes(v) && (d._where || []).some((r) => r.field)) {
    out.where = {};
    for (const row of d._where.filter((r) => r.field)) {
      const read = row.op === 'in' ? row.value.split(',').map((x) => argRead(x.trim(), typeOf(row.field))) : row.value.trim() === '' && ['is', 'not'].includes(row.op) ? null : argRead(row.value, typeOf(row.field));
      out.where[row.field] = row.op === 'is' ? read : { [row.op]: read };
    }
  }
  if ((v === 'create' || v === 'update') && (d._set || []).some((r) => r.field)) {
    out.set = {};
    for (const row of d._set.filter((r) => r.field)) out.set[row.field] = argRead(row.value, typeOf(row.field));
  }
  if ((v === 'first' || v === 'query') && d.sort && (Array.isArray(d.sort) ? d.sort.length : true)) out.sort = d.sort;
  if (v === 'query' && d.limit) out.limit = Number(d.limit);
  if (v === 'dispatch') { if (d.run) out.run = d.run; if (d.delay) out.delay = Number(d.delay); }
  if (v === 'fail' && d.status && Number(d.status) !== 422) out.status = Number(d.status);
  if (d.as && !['if', 'update', 'delete', 'dispatch', 'notify', 'return', 'stop', 'fail'].includes(v)) out.as = d.as;
  for (const block of BLOCKS) {
    if ((v === 'if' && block !== 'do' && (block === 'then' || (d[block] || []).length)) || (v === 'each' && block === 'do')) out[block] = d[block] || [];
  }
  if (v !== 'if' && d.when !== undefined && d.when !== '' && d.when !== null) out.when = d.when;
  return out;
}

const CONDITIONS = [['', t('is true')], ['is.equal', '='], ['not-equal', '≠'], ['is.greater', '>'], ['is.at_least', '≥'], ['is.less', '<'], ['is.at_most', '≤'], ['is.empty', t('is empty')], ['is.present', t('is there')], ['custom', t('written out')]];

/// A condition as three parts. One the form cannot hold in parts is edited as it is written.
function condParts(cond) {
  if (cond === undefined || cond === null || cond === '') return { test: '', left: '', right: '' };
  if (typeof cond === 'string' && cond.startsWith('$')) return { test: '', left: cond, right: '' };
  if (cond && typeof cond === 'object' && has(cond, 'call')) {
    const args = cond.args || [];
    const simple = (a) => !(a && typeof a === 'object' && has(a, 'call'));
    if (['is.equal', 'is.greater', 'is.at_least', 'is.less', 'is.at_most'].includes(cond.call) && args.length === 2 && args.every(simple)) return { test: cond.call, left: argShown(args[0]), right: argShown(args[1]) };
    if (['is.empty', 'is.present'].includes(cond.call) && args.length === 1 && simple(args[0])) return { test: cond.call, left: argShown(args[0]), right: '' };
    if (cond.call === 'is.not' && args.length === 1 && args[0] && args[0].call === 'is.equal' && (args[0].args || []).length === 2 && args[0].args.every(simple)) return { test: 'not-equal', left: argShown(args[0].args[0]), right: argShown(args[0].args[1]) };
  }
  return { test: 'custom', left: argShown(cond), right: '' };
}

function condRead(parts) {
  const left = argRead(parts.left || '', undefined);
  if (parts.test === 'custom') return left;
  if (!String(parts.left || '').trim()) return '';
  if (!parts.test) return left;
  if (parts.test === 'is.empty' || parts.test === 'is.present') return { call: parts.test, args: [left] };
  const right = argRead(parts.right || '', undefined);
  if (parts.test === 'not-equal') return { call: 'is.not', args: [{ call: 'is.equal', args: [left, right] }] };
  return { call: parts.test, args: [left, right] };
}

function CondInput(get, set, redraw, optional) {
  const parts = condParts(get());
  const put = (change) => { Object.assign(parts, change); set(condRead(parts)); };
  const one = !parts.test || ['is.empty', 'is.present', 'custom'].includes(parts.test);
  return h('div', { class: 'cond' },
    input(parts.left, (v) => put({ left: v }), { list: 'refs', placeholder: parts.test === 'custom' ? '{"call": "is.both", "args": […]}' : optional ? t('always') : '$name' }),
    select(parts.test, CONDITIONS, (v) => { put({ test: v }); redraw(); }),
    !one && input(parts.right, (v) => put({ right: v }), { list: 'refs', placeholder: t('a value, or $name') }));
}

function Rows(rows, redraw, fields, withTest, label) {
  const names = fields.map((f) => f.name);
  return h('div', { class: 'field-rows' },
    rows.map((row, i) => h('div', { class: 'field-row narrow' },
      names.length ? select(row.field, [['', t('Field…')], ...names, ...(row.field && !names.includes(row.field) ? [row.field] : [])], (v) => { row.field = v; }) : input(row.field, (v) => { row.field = v.trim(); }, { placeholder: t('field') }),
      withTest && select(row.op, TESTS, (v) => { row.op = v; }),
      input(row.value, (v) => { row.value = v; }, { list: 'refs', placeholder: withTest ? t('a value, or $name; empty for nothing') : t('a value, or $name') }),
      h('button', { class: 'x', title: t('Remove'), onclick: () => { rows.splice(i, 1); redraw(); } }, '×'))),
    button(label, () => { rows.push({ field: '', op: 'is', value: '' }); redraw(); }, 'small'));
}

/// The form for one step. `owner` is the job or action it belongs to; `path` is where it is.
function StepForm(step, owner, path, redraw) {
  const at = Array.isArray(path) ? path : [path];
  const v = verbOf(step);
  const refs = refsAt(owner, at);
  const scope = scopeAt(owner, at);
  const modelPick = (key) => field(t('Of'), select(String(step[key]).split('.')[0], [['', t('Choose a model…')], ...modelNames()], (m) => {
    step[key] = AGGREGATES.includes(key) ? m + '.' : m;
    if (key === 'create') step._set = storedFields(m).filter((f) => !f.optional && f.default === undefined).map((f) => ({ field: f.name, value: '' }));
    redraw();
  }));
  const value = (label, key, hint, type) => field(label, input(argShown(step[key]), (x) => { step[key] = argRead(x, type); }, { list: 'refs', placeholder: t('a value, or $name') }), hint);
  const keep = (hint) => field(t('Keep it as'), input(step.as || '', (x) => { step.as = x.trim(); }, { placeholder: t('a name for later steps') }), hint);
  const model = String(step[v] || '').split('.')[0];
  const where = () => sec(t('Only those where'), Rows(step._where, redraw, storedFields(model), true, t('+ Condition')));
  const params = (list) => (list || []).map((p, i) => field(title(p.name) + ' (' + p.type + (p.list ? '[]' : '') + ')',
    input(argShown((step.args || [])[i]), (x) => { step.args = step.args || []; step.args[i] = argRead(x, p.type); }, { list: 'refs', placeholder: t('a value, or $name') })));
  let body;
  if (v === 'call') {
    const fns = functions();
    const fn = fns.find((f) => f.name === step.call);
    const groups = {};
    for (const f of fns) {
      const group = f.kind === 'native' ? t('This app’s own') : f.kind === 'action' ? t('Actions') : f.name.split('.')[0];
      (groups[group] = groups[group] || []).push(f);
    }
    step.args = step.args || [];
    body = [
      field(t('Call'), h('select', { class: 'fn', onchange: (e) => { step.call = e.target.value; step.args = []; redraw(); } },
        !fn && h('option', { value: step.call || '', selected: true }, step.call || t('Choose a function…')),
        Object.keys(groups).map((group) => h('optgroup', { label: group }, groups[group].map((f) => h('option', { value: f.name, selected: f.name === step.call }, f.name))))),
      fn ? t.sent(fn.about) : null),
      fn && params(fn.params),
      fn && fn.returns && field(t('Keep the result as'), input(step.as || '', (x) => { step.as = x.trim(); }, { placeholder: t('a name for later steps (optional)') })),
    ];
  } else if (v === 'if') {
    body = [field(t('If'), CondInput(() => step.if, (c) => { step.if = c; }, redraw), t('A yes/no value kept earlier, or a comparison.')),
      para(t('What happens then, and otherwise, are the steps inside it: add them once this one is saved.'))];
  } else if (v === 'each') {
    body = [value(t('Go through'), 'each', t('A list kept earlier, such as the result of “List the records that match”.')),
      field(t('Calling each one'), input(step.as || '', (x) => { step.as = x.trim(); }, { placeholder: 'item' })),
      para(t('What is done with each one are the steps inside it: add them once this one is saved.'))];
  } else if (v === 'find') {
    body = [modelPick('find'), value(t('With the id'), 'id', t('There is no such record: the step fails with “not found”.')), keep()];
  } else if (v === 'first' || v === 'query' || v === 'count') {
    const sorted = [].concat(step.sort || [])[0] || '';
    body = [modelPick(v), model && where(),
      v !== 'count' && model && h('div', { class: 'row2' },
        field(t('In the order of'), select(sorted.replace(/^-/, ''), [['', t('No order')], 'id', ...storedFields(model).map((f) => f.name), 'created_at', 'updated_at'], (x) => { step.sort = x ? (sorted.startsWith('-') ? '-' : '') + x : undefined; redraw(); })),
        sorted && field(t('Going'), select(sorted.startsWith('-') ? 'down' : 'up', [['up', t('Up')], ['down', t('Down')]], (x) => { step.sort = (x === 'down' ? '-' : '') + sorted.replace(/^-/, ''); }))),
      v === 'query' && field(t('At most'), input(step.limit || '', (x) => { step.limit = x.trim(); }, { inputmode: 'numeric', placeholder: t('all of them') })),
      keep(v === 'first' ? t('Nothing matches: it holds nothing.') : null)];
  } else if (AGGREGATES.includes(v)) {
    const of = String(step[v] || '').split('.')[1] || '';
    body = [modelPick(v),
      model && field(t('Field'), select(of, [['', t('Choose a field…')], ...storedFields(model).filter(isNumber).map((f) => f.name)], (x) => { step[v] = model + '.' + x; })),
      model && where(), keep()];
  } else if (v === 'create') {
    body = [modelPick('create'), model && sec(t('With'), Rows(step._set, redraw, storedFields(model), false, t('+ Field'))), keep()];
  } else if (v === 'update') {
    const of = String(holds(step.update, scope) || '');
    body = [value(t('The record'), 'update', t('A record kept earlier or given to it, such as $order.')),
      sec(t('Set'), Rows(step._set, redraw, of && !of.endsWith('[]') ? storedFields(of) : [], false, t('+ Field')))];
  } else if (v === 'delete') {
    body = [value(t('The record'), 'delete', t('A record kept earlier or given to it.'))];
  } else if (v === 'dispatch') {
    const job = named('job', step.dispatch);
    body = [field(t('Job'), select(step.dispatch, [['', t('Choose a job…')], ...jobs().map((j) => j.entry.name)], (x) => { step.dispatch = x; step.args = []; redraw(); })),
      job && params(job.entry.params),
      field(t('After (seconds)'), input(step.delay || '', (x) => { step.delay = x.trim(); }, { inputmode: 'numeric', placeholder: t('at once') }))];
  } else if (v === 'notify') {
    const note = named('notification', step.with);
    body = [field(t('Send'), select(step.with, [['', t('Choose a notification…')], ...notifications().map((n) => n.entry.name)], (x) => { step.with = x; step.args = []; redraw(); })),
      value(t('To'), 'notify', note ? t('{a_model}, or a list of them.', { a_model: An(note.entry.to || 'User') }) : null),
      note && params(note.entry.params)];
  } else if (v === 'return') {
    body = [value(t('Give back'), 'return', t('What the action answers with. No step after this one runs.'))];
  } else if (v === 'stop') {
    body = [para(t('No step after this one runs. Nothing is undone.'))];
  } else {
    body = [value(t('Saying'), 'fail', t('What the caller is told. Put a value in with braces: Order {order.number} is closed.'), 'text'),
      field(t('Status'), input(step.status || '', (x) => { step.status = x.trim(); }, { inputmode: 'numeric', placeholder: '422' }), t('What was written so far is undone.'))];
  }
  return h('div', { class: 'step-form' },
    field(t('This step'), select(v, VERBS.map((verb) => [verb, VERB_WORDS[verb]]), (next) => {
      const fresh = blankStep(next);
      for (const key of Object.keys(step)) delete step[key];
      Object.assign(step, fresh);
      redraw();
    }, { class: 'kind' })),
    body,
    h('datalist', { id: 'refs' }, refs.map((r) => h('option', { value: r }))),
    refs.length ? h('p', { class: 'hint' }, t('Refer to: {names}', { names: [refs.slice(0, 14).map((r) => code(r + ' ')), refs.length > 14 ? '…' : ''] })) : '',
    v !== 'if' && field(t('Only when'), CondInput(() => step.when, (c) => { step.when = c; }, redraw, true), t('Leave empty to always do it.')));
}

/// The steps of a job or an action as a list that is edited in place, blocks inside blocks.
function StepList(d, owner, steps, base, save) {
  const all = owner.steps || [];
  const close = () => { d.path = null; d.draft = null; d.step = null; d.insert = false; };
  const open = (path, step, insert) => { d.path = path; d.draft = step ? draftOf(step) : blankStep('call'); d.step = path[0]; d.insert = !!insert; redrawDrawer(); render(); };
  const change = (edit) => { const next = copy(all); edit(next); save(next, close); };
  const editor = (path, adding) => h('div', { class: 'inline-edit' },
    StepForm(d.draft, owner, path, redrawDrawer),
    h('div', { class: 'actions' },
      button(adding ? t('Add step') : t('Save step'), () => {
        const v = verbOf(d.draft);
        if (v === 'call' && !d.draft.call) return showError([{ text: t('Choose the function this step calls.') }]);
        // A step put in before another one moves the rest down; one that is changed stays where it is.
        change((next) => { const [list, i] = blockAt(next, path); if (d.insert) list.splice(i, 0, tidyStep(d.draft)); else list[i] = tidyStep(d.draft); });
      }, 'primary'),
      button(t('Cancel'), () => { close(); redrawDrawer(); render(); }),
      !adding && button(t('Remove'), () => change((next) => { const [list, i] = blockAt(next, path); list.splice(i, 1); }), 'danger')));
  const adding = samePath(d.path, [...base, steps.length]);
  return h('div', { class: 'step-block' },
    h('ol', { class: 'list steps' }, steps.map((s, i) => {
      const path = [...base, i];
      const here = samePath(d.path, path);
      if (here && !d.insert) return h('li', { class: 'editing' }, editor(path, false));
      const move = (by) => (e) => { e.stopPropagation(); change((next) => { const [list] = blockAt(next, path); const [x] = list.splice(i, 1); list.splice(i + by, 0, x); }); };
      const v = verbOf(s);
      return [here && h('li', { class: 'editing' }, editor(path, true)), h('li', { class: 'step-item' },
        h('div', { class: 'pick-row', onclick: () => open(path, s) },
          h('span', { class: 'step-line' }, stepLine(s)),
          h('span', { class: 'row-actions' },
            h('button', { class: 'x', title: t('Move up'), disabled: i === 0, onclick: move(-1) }, '↑'),
            h('button', { class: 'x', title: t('Move down'), disabled: i === steps.length - 1, onclick: move(1) }, '↓'))),
        v === 'if' && [h('div', { class: 'block' }, h('span', { class: 'block-label' }, t('then')), StepList(d, owner, s.then || [], [...path, 'then'], save)),
          h('div', { class: 'block' }, h('span', { class: 'block-label' }, t('else')), StepList(d, owner, s.else || [], [...path, 'else'], save))],
        v === 'each' && h('div', { class: 'block' }, h('span', { class: 'block-label' }, t('each {item}', { item: s.as || 'item' })), StepList(d, owner, s.do || [], [...path, 'do'], save)))];
    })),
    adding ? editor([...base, steps.length], true) : button(t('+ Step'), () => open([...base, steps.length], null), base.length ? 'small' : ''));
}

// ---------------------------------------------------------------- lanes on the board

/// Where an action is called from: the endpoints that serve it and the steps that call it.
function usesOf(action) {
  const served = [];
  for (const c of ofKind('controller')) {
    for (const e of c.entry.endpoints || []) if (e.action === action) served.push({ model: c.entry.model, api: c.entry.api, endpoint: e });
  }
  const calls = (value) => value && typeof value === 'object' && (value.call === action || Object.values(value).some(calls));
  const callers = [...jobs(), ...actions()].filter((o) => o.entry.name !== action && calls(o.entry.steps)).map((o) => o.entry.name);
  return { served, callers };
}

const endpointPath = (model, e) => '/' + plural(lower(model)).replace(/ /g, '-') + (e.on === 'collection' ? '' : '/{id}') + '/' + e.name.replace(/_/g, '-');
const typeShown = (t) => (t ? t.type + (t.list ? '[]' : '') + (t.optional ? '?' : '') : '');

function CalledScreen(action) {
  const a = action.entry;
  const uses = usesOf(a.name);
  return [
    h('ul', { class: 'starts' },
      uses.served.map((s) => h('li', {}, h('i', { class: 'ic term' }), code((s.endpoint.method || 'post').toUpperCase() + ' ' + endpointPath(s.model, s.endpoint)))),
      uses.callers.map((name) => h('li', {}, h('i', { class: 'ic rec' }), t('called by {name}', { name: h('strong', {}, name) }))),
      !uses.served.length && !uses.callers.length && h('li', { class: 'muted' }, t('Nothing calls it yet.'))),
    (a.params || []).length ? h('p', { class: 'foot' }, t('Given {params}', { params: a.params.map((p, i) => [i ? ', ' : '', h('span', { class: 'ref' }, p.name), ' (' + typeShown(p) + ')']) })) : '',
    a.returns ? h('p', { class: 'foot' }, t('Gives back {type}', { type: code(typeShown(a.returns)) })) : '',
  ];
}

/// A job or an action: what starts it, then its steps in order.
function LogicLane(ref, kind) {
  const o = ref.entry;
  const steps = o.steps || [];
  const target = (more) => ({ type: kind, [kind]: o.name, ...(more || {}) });
  const how = kind === 'job'
    ? [o.run === 'sync' ? t('runs in place') : o.queue ? t('runs on the queue “{queue}”', { queue: o.queue }) : t('runs on the queue'), o.timeout && t('stops after {seconds} s', { seconds: o.timeout }), o.retries && t.n(o.retries, 'tried {n} times', 'tried {n} times')].filter(Boolean).join(' · ')
    : [o.returns ? t('gives back {type}', { type: typeShown(o.returns) }) : t('gives nothing back'), o.transaction === false ? t('no transaction') : t('its writes succeed or fail together')].join(' · ');
  const meaning = glossary()[o.name];
  return h('section', { class: 'lane flow ' + kind + '-lane', id: (kind === 'job' ? 'job-' : 'action-') + o.name, 'data-map': kind },
    h('header', { class: 'lane-head' }, h('h2', {}, o.name), o.domain && tag(o.domain, 'domain'), h('span', { class: 'how' }, how), meaning && h('p', { class: 'meaning' }, meaning)),
    h('div', { class: 'frames' },
      kind === 'job' ? Frame('▸', t('Starts'), target(), StartScreen(ref)) : Frame('▸', t('Called from'), target(), CalledScreen(ref)),
      steps.map((step, i) => [
        Arrow(has(step, 'when') && verbOf(step) !== 'if' ? h('span', { class: 'when' }, t('if {condition}', { condition: condText(step.when) })) : ''),
        Frame(i + 1, t('Step'), target({ step: i }), StepScreen(step), glossary()[o.name + '.' + (i + 1)]),
      ]),
      Arrow(),
      h('button', { class: 'frame add-frame', onclick: () => openPanel(kind, target({ step: steps.length })) }, t('+ step'))));
}

const FlowLane = (job) => LogicLane(job, 'job');
const ActionLane = (action) => LogicLane(action, 'action');

/// A text with `{values}` in it, the values marked.
function templateText(text) {
  return String(text || '').split(/(\{[^{}]+\})/).map((part) => (/^\{[^{}]+\}$/.test(part) ? h('span', { class: 'ref' }, part.slice(1, -1)) : part.replace(/\{\{/g, '{').replace(/\}\}/g, '}')));
}

function sendersOf(notification) {
  const sends = (value) => value && typeof value === 'object' && ((has(value, 'notify') && value.with === notification) || Object.values(value).some(sends));
  return [...jobs(), ...actions()].filter((o) => sends(o.entry.steps)).map((o) => o.entry.name);
}

function NotificationLane(ref) {
  const n = ref.entry;
  const via = (n.via || []).length ? n.via : ['mail'];
  const target = { type: 'notification', notification: n.name };
  const senders = sendersOf(n.name);
  const meaning = glossary()[n.name];
  return h('section', { class: 'lane flow note-lane', id: 'note-' + n.name, 'data-map': 'note' },
    h('header', { class: 'lane-head' }, h('h2', {}, n.name), n.domain && tag(n.domain, 'domain'),
      h('span', { class: 'how' }, [t('to {who}', { who: an(n.to || 'User') }), t('by {channels}', { channels: via.reduce((a, b) => t('{a} and {b}', { a, b })) }), n.queued && t('from the queue')].filter(Boolean).join(' · ')), meaning && h('p', { class: 'meaning' }, meaning)),
    h('div', { class: 'frames' },
      Frame('▸', t('Sent'), target, [
        h('ul', { class: 'starts' }, senders.map((name) => h('li', {}, h('i', { class: 'ic rec' }), t('by {name}', { name: h('strong', {}, name) }))), !senders.length && h('li', { class: 'muted' }, t('No step sends it yet.'))),
        (n.params || []).length ? h('p', { class: 'foot' }, t('Given {params}', { params: n.params.map((p, i) => [i ? ', ' : '', h('span', { class: 'ref' }, p.name), ' (' + typeShown(p) + ')']) })) : '',
      ]),
      via.includes('mail') && [Arrow(t('as mail')), Frame(1, t('Mail'), target, h('div', { class: 'mail' },
        h('div', { class: 'mail-subject' }, templateText(n.subject)),
        (n.lines || []).map((line) => h('p', {}, templateText(line))),
        n.action && h('span', { class: 'fake-btn' }, templateText(n.action.text))))],
      via.includes('database') && [Arrow(t('kept as')), Frame(via.includes('mail') ? 2 : 1, t('In the app'), target, [
        BellNotice(n),
        Object.keys(n.data || {}).length ? h('table', { class: 'fields' }, h('tbody', {}, Object.entries(n.data).map(([key, value]) => h('tr', {}, h('td', {}, key), h('td', {}, argText(value)))))) : '',
      ])]));
}

/// The colour of a notice's tone, on its line in the bell.
const BELL_TONES = { info: 'var(--blue)', success: 'var(--ok)', warning: 'var(--warn)', danger: 'var(--bad)' };

/// What the bell in the app's header shows of a stored notification: what
/// its notice says, else the mail's subject and lines. Its line starts with
/// the notification's icon in its tone's colour, as the bell draws it for
/// one kept for the app's users; else with its tone.
function BellNotice(n) {
  const notice = n.notice || {};
  const greets = (line) => /,\s*$/.test(line) && !line.includes('.');
  const lines = (n.lines || []).filter((line, i) => !(i === 0 && greets(line)));
  const body = notice.body != null ? notice.body : lines.join(' ');
  const leads = notice.url || (n.action && n.action.url);
  const icon = (n.to || 'User') === 'User' ? slotIcon('notification:' + n.name) : null;
  const mark = icon ? PageIcon(icon, 'bell-ico', BELL_TONES[notice.tone] || 'var(--ink-3)')
    : notice.tone && h('span', { class: 'tone-dot tone-' + notice.tone, title: notice.tone });
  return h('div', { class: 'mail bell-notice' },
    h('div', { class: 'mail-subject' }, mark, h('span', {}, templateText(notice.title || n.subject || title(words(n.name).toLowerCase())))),
    body && h('p', {}, templateText(body)),
    h('p', { class: 'muted' }, leads ? t('Opens {link}', { link: templateText(leads) }) : t('Opens the page of the record it is given, when it has one')));
}

/// The buttons a model has beyond the usual five: its endpoints, each running an action.
function ActionsScreen(name) {
  const policy = policyOf(name);
  const rules = (policy && policy.entry.rules) || {};
  const rows = controllersOf(name).flatMap((c) => (c.entry.endpoints || []).map((e) => ({ api: c.entry.api, e })));
  if (!rows.length) return h('div', { class: 'blank' }, h('p', {}, t('No endpoints beyond the usual: list, show, create, update, delete.')), h('span', { class: 'link' }, t('Add an endpoint')));
  return h('ul', { class: 'endpoints' }, rows.map(({ e }) => h('li', {},
    h('span', { class: 'fake-btn' }, title(e.name)),
    h('span', { class: 'then' }, '→'), laneLink('action-' + e.action, e.action),
    h('span', { class: 'about' }, code((e.method || 'post').toUpperCase() + ' ' + endpointPath(name, e)), ' · ',
      (rules[e.name] || []).length ? t.join(rules[e.name].map(whoText)) : t('no one')))));
}

// ---------------------------------------------------------------- drawers

/// Parameters, as rows: a name, a type, whether it is a list and whether it may be nothing.
function ParamRows(params, redraw) {
  const types = [...VALUE_TYPES, 'User', ...modelNames()];
  return h('div', { class: 'field-rows' },
    params.map((p, i) => h('div', { class: 'field-row narrow' },
      input(p.name, (v) => { p.name = v.trim(); }, { placeholder: t('name') }),
      select(p.type, types, (v) => { p.type = v; }),
      check(t('list'), !!p.list, (v) => { if (v) p.list = true; else delete p.list; }),
      check(t('optional'), !!p.optional, (v) => { if (v) p.optional = true; else delete p.optional; }),
      h('button', { class: 'x', title: t('Remove'), onclick: () => { params.splice(i, 1); redraw(); } }, '×'))),
    button(t('+ Parameter'), () => { params.push({ name: '', type: 'text' }); redraw(); }, 'small'));
}

const cleanParams = (params) => params.filter((p) => p.name).map((p) => ({ name: p.name, type: p.type, ...(p.list ? { list: true } : {}), ...(p.optional ? { optional: true } : {}) }));

/// Put a key where a reader expects it, not at the end.
function ordered(entry, order) {
  const out = {};
  for (const key of order) if (entry[key] !== undefined) out[key] = entry[key];
  for (const key of Object.keys(entry)) if (!(key in out) && entry[key] !== undefined) out[key] = entry[key];
  return out;
}

function stepsSection(d, ref, lead) {
  const o = ref.entry;
  if (d.path && !d.draft) {
    // Opened at a step inside a block, from a workflow: to change the step there, or to put a new one in before it.
    const [list, at] = blockAt(copy(o.steps || []), d.path);
    d.draft = list[at] && !d.insert ? draftOf(list[at]) : blankStep('call');
    d.step = d.path[0];
  } else if (d.step !== undefined && d.step !== null && !d.path) {
    d.path = [d.step];
    d.draft = (o.steps || [])[d.step] ? draftOf(o.steps[d.step]) : blankStep('call');
  }
  const save = (next, done) => saveEntries([[ref, { ...copy(o), steps: next }]], done);
  return sec(t('Steps'), para(lead), StepList(d, o, o.steps || [], [], save));
}

DRAWERS.job = (d) => {
  const ref = named('job', d.job);
  const j = ref.entry;
  const starts = startsOf(d.job);
  if (!d.set) d.set = { run: j.run === 'sync' ? 'sync' : 'async', timeout: j.timeout || '', retries: j.retries || '', queue: j.queue || '' };
  const write = (entry, done) => saveEntries([[ref, entry]], done);
  const noParams = !(j.params || []).length;
  if (!d.cadence) d.cadence = '';
  return {
    over: t('Job'),
    title: d.job,
    body: [
      stepsSection(d, ref, t('Each step does one thing. A later step can use what an earlier one kept.')),
      sec(t('What starts it'),
        h('ul', { class: 'list' },
          starts.hooks.map((s) => h('li', {}, moment(s.on, 'modelIs', { model: h('strong', {}, s.model) }),
            h('span', { class: 'row-actions' }, h('button', { class: 'x', title: t('Remove'), onclick: () => act(tool('remove', { what: 'hook', names: [s.model, s.on, d.job] })) }, '×')))),
          starts.schedules.map((s) => h('li', {}, h('strong', {}, s.when), s.timezone ? ' (' + s.timezone + ')' : '',
            h('span', { class: 'row-actions' }, h('button', { class: 'x', title: t('Remove'), onclick: () => act(tool('remove', { what: 'schedule', names: [d.job, s.when] })) }, '×')))),
          starts.commands.map((c) => h('li', {}, code(commandLine(c.signature)))),
          !starts.hooks.length && !starts.schedules.length && !starts.commands.length && h('li', { class: 'muted' }, t('Nothing yet.'))),
        noParams
          ? [h('div', { class: 'inline' },
            input(d.cadence, (v) => { d.cadence = v; }, { placeholder: 'daily at 02:00', list: 'cadences' }),
            h('datalist', { id: 'cadences' }, ['every 5 minutes', 'hourly', 'daily at 02:00', 'weekly on monday at 08:00', 'monthly on 1 at 00:00'].map((c) => h('option', { value: c }))),
            button(t('Schedule'), () => { if (d.cadence.trim()) act(tool('add_schedule', { cadence: d.cadence.trim(), job: d.job }), () => { d.cadence = ''; }); })),
          S.state.laravel && h('div', { class: 'actions' }, button(t('Run once now'), async () => {
            const ran = await tool('schedule_run', { job: d.job });
            toast(ran.ok ? t('{job} ran.', { job: d.job }) : problems(ran).map((p) => p.text).join(' '), ran.ok ? 'ok' : 'bad');
          }))]
          : para(t('It is given {params}. Start it from that model’s Hooks frame, or from a step.', { params: (j.params || []).map((p, i) => [i ? ', ' : '', code(p.name + ': ' + typeShown(p))]) }))),
      sec(t('How it runs'),
        h('div', { class: 'row2' },
          field(t('Where'), select(d.set.run, [['async', t('On the queue')], ['sync', t('In place')]], (v) => { d.set.run = v; })),
          field(t('Queue'), input(d.set.queue, (v) => { d.set.queue = v.trim(); }, { placeholder: 'default' }))),
        h('div', { class: 'row2' },
          field(t('Stop after (seconds)'), input(d.set.timeout, (v) => { d.set.timeout = v.trim(); }, { inputmode: 'numeric' })),
          field(t('Tries'), input(d.set.retries, (v) => { d.set.retries = v.trim(); }, { inputmode: 'numeric' }))),
        h('div', { class: 'actions' }, button(t('Save'), () => {
          const next = copy(j);
          if (d.set.run === 'sync') next.run = 'sync'; else delete next.run;
          for (const key of ['timeout', 'retries']) { if (d.set[key]) next[key] = Number(d.set[key]); else delete next[key]; }
          if (d.set.queue) next.queue = d.set.queue; else delete next.queue;
          const { steps: kept, ...head } = next;
          write({ ...head, steps: kept }, () => { d.set = null; });
        }))),
      sec(t('Rename or remove'),
        h('div', { class: 'inline' },
          input(d.rename !== undefined ? d.rename : d.job, (v) => { d.rename = v.trim(); }),
          button(t('Rename'), () => { const to = d.rename; if (to && to !== d.job) act(tool('rename', { what: 'job', names: [d.job, to] }), () => { d.job = to; d.rename = undefined; }); })),
        h('div', { class: 'actions' },
          button(t('Remove {name}', { name: d.job }), () => ask(t('Remove {name}, with its command, its schedules and the hooks that start it?', { name: d.job }), { yes: t('Remove {name}', { name: d.job }) }).then((yes) => yes && act(tool('remove', { what: 'job', names: [d.job] }), () => { S.drawer = null; })), 'danger'),
          button(t('Edit as JSON'), () => openPanel('raw', { file: ref.file })))),
    ],
  };
};

DRAWERS['new-job'] = (d) => {
  if (!d.spec) d.spec = { name: '', domain: '', takes: d.takes || '', run: 'async', timeout: '30', step: draftOf({ call: 'log.info', args: [''] }) };
  const spec = d.spec;
  const shape = { params: spec.takes ? [{ name: lower(spec.takes).replace(/ /g, '_'), type: spec.takes }] : [], steps: [] };
  return {
    over: t('New'),
    title: t('Job'),
    body: [
      h('div', { class: 'row2' },
        field(t('Name'), input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'SendReceipt', autofocus: true }), t('What it does, capitalised.')),
        field(t('Is given'), select(spec.takes, [['', t('Nothing')], ...modelNames().map((m) => [m, An(m)])], (v) => { spec.takes = v; redrawDrawer(); }), t('A job started by a record takes that record.'))),
      h('div', { class: 'row2' },
        field(t('Runs'), select(spec.run, [['async', t('On the queue')], ['sync', t('In place')]], (v) => { spec.run = v; })),
        field(t('Stop after (seconds)'), input(spec.timeout, (v) => { spec.timeout = v.trim(); }, { inputmode: 'numeric' }))),
      sec(t('First step'), StepForm(spec.step, shape, [0], redrawDrawer), para(t('A job does at least one thing. Add the rest once it exists.'))),
    ],
    foot: button(t('Create job'), () => {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(spec.name)) return showError([{ text: t('Name the job with a capitalised word, such as SendReceipt.') }]);
      if (verbOf(spec.step) === 'call' && !spec.step.call) return showError([{ text: t('Choose the function its first step calls.') }]);
      const entry = { kind: 'job', name: spec.name };
      if (shape.params.length) entry.params = shape.params;
      if (spec.run === 'sync') entry.run = 'sync';
      if (spec.timeout) entry.timeout = Number(spec.timeout);
      entry.steps = [tidyStep(spec.step)];
      act(writeFiles({ ['highlevel/jobs/' + spec.name + '.json']: entry }), () => { S.drawer = { type: 'job', job: spec.name }; });
    }, 'primary'),
  };
};

DRAWERS.action = (d) => {
  const ref = named('action', d.action);
  const a = ref.entry;
  const uses = usesOf(d.action);
  if (!d.shape) d.shape = { params: copy(a.params || []), returns: a.returns ? a.returns.type : '', list: !!(a.returns && a.returns.list), optional: !!(a.returns && a.returns.optional), transaction: a.transaction !== false };
  const shape = d.shape;
  const types = [...VALUE_TYPES, 'User', ...modelNames()];
  return {
    over: t('Action'),
    title: d.action,
    body: [
      stepsSection(d, ref, t('Each step does one thing. An action that gives something back ends with “Give back a value”.')),
      testsSection(d, ref),
      sec(t('Where it is used'),
        h('ul', { class: 'list' },
          uses.served.map((s) => h('li', { class: 'pick-row', onclick: () => openPanel('endpoints', { model: s.model }) }, code((s.endpoint.method || 'post').toUpperCase() + ' ' + endpointPath(s.model, s.endpoint)), h('span', { class: 'about' }, t('an action of {model}', { model: s.model })))),
          uses.callers.map((name) => h('li', {}, t('a step of {name}', { name: h('strong', {}, name) }))),
          !uses.served.length && !uses.callers.length && h('li', { class: 'muted' }, t('Nothing calls it yet. Call it from a step, or serve it from a model’s Endpoints frame.')))),
      sec(t('What it takes and gives back'),
        ParamRows(shape.params, redrawDrawer),
        h('div', { class: 'row2' },
          field(t('Gives back'), select(shape.returns, [['', t('Nothing')], ...types], (v) => { shape.returns = v; redrawDrawer(); })),
          shape.returns && field(t('As'), h('div', { class: 'checks' }, check(t('a list'), shape.list, (v) => { shape.list = v; }), check(t('or nothing'), shape.optional, (v) => { shape.optional = v; })))),
        check(t('Its writes succeed or fail together (one database transaction)'), shape.transaction, (v) => { shape.transaction = v; }),
        h('div', { class: 'actions' }, button(t('Save'), () => {
          const next = copy(a);
          next.params = cleanParams(shape.params);
          if (!next.params.length) delete next.params;
          if (shape.returns) next.returns = { type: shape.returns, ...(shape.list ? { list: true } : {}), ...(shape.optional ? { optional: true } : {}) }; else delete next.returns;
          if (shape.transaction) delete next.transaction; else next.transaction = false;
          saveEntries([[ref, ordered(next, ['kind', 'name', 'domain', 'params', 'returns', 'transaction', 'steps'])]], () => { d.shape = null; });
        }))),
      sec(t('Rename or remove'),
        h('div', { class: 'inline' },
          input(d.rename !== undefined ? d.rename : d.action, (v) => { d.rename = v.trim(); }),
          button(t('Rename'), () => { const to = d.rename; if (to && to !== d.action) act(tool('rename', { what: 'action', names: [d.action, to] }), () => { d.action = to; d.rename = undefined; }); })),
        h('div', { class: 'actions' },
          button(t('Remove {name}', { name: d.action }), () => ask(t('Remove {name}?', { name: d.action }), { yes: t('Remove {name}', { name: d.action }) }).then((yes) => yes && act(tool('remove', { what: 'action', names: [d.action] }), () => { S.drawer = null; })), 'danger'),
          button(t('Edit as JSON'), () => openPanel('raw', { file: ref.file })))),
    ],
  };
};

DRAWERS['new-action'] = (d) => {
  if (!d.spec) d.spec = { name: '', takes: d.takes || '', returns: d.takes || '', step: draftOf({ call: 'log.info', args: [''] }) };
  const spec = d.spec;
  const given = spec.takes ? lower(spec.takes).replace(/ /g, '_') : '';
  const shape = { params: spec.takes ? [{ name: given, type: spec.takes }] : [], steps: [] };
  const domain = spec.takes && named('model', spec.takes) ? named('model', spec.takes).entry.domain : '';
  return {
    over: t('New'),
    title: t('Action'),
    body: [
      para(t('An action is a piece of work with a name: steps that other steps can call, and that an endpoint of a model can run, as a button of its own.')),
      h('div', { class: 'row2' },
        field(t('Name'), input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'PayOrder', autofocus: true }), t('What it does, capitalised.')),
        field(t('Is given'), select(spec.takes, [['', t('Nothing')], ...modelNames().map((m) => [m, An(m)])], (v) => { spec.takes = v; redrawDrawer(); }), t('An action on a record takes that record first.'))),
      field(t('Gives back'), select(spec.returns, [['', t('Nothing')], ...VALUE_TYPES, ...modelNames()], (v) => { spec.returns = v; })),
      sec(t('First step'), StepForm(spec.step, shape, [0], redrawDrawer), para(t('Add the rest once it exists.'))),
    ],
    foot: button(t('Create action'), () => {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(spec.name)) return showError([{ text: t('Name the action with a capitalised word, such as PayOrder.') }]);
      if (verbOf(spec.step) === 'call' && !spec.step.call) return showError([{ text: t('Choose the function its first step calls.') }]);
      const entry = { kind: 'action', name: spec.name };
      if (domain) entry.domain = domain;
      if (shape.params.length) entry.params = shape.params;
      if (spec.returns) entry.returns = { type: spec.returns };
      entry.steps = [tidyStep(spec.step)];
      // An action that gives something back ends by giving it back.
      if (spec.returns && verbOf(spec.step) !== 'return') entry.steps.push({ return: spec.returns === spec.takes ? '$' + given : '' });
      act(writeFiles({ [folderOf(domain) + 'actions/' + spec.name + '.json']: entry }), () => { S.drawer = { type: 'action', action: spec.name }; });
    }, 'primary'),
  };
};

/// The form of a notification: who it is for, how it goes out and what it says.
function NotificationForm(n, redraw) {
  const via = n.via;
  const toggle = (channel) => (on) => { n.via = on ? [...new Set([...via, channel])] : via.filter((v) => v !== channel); redraw(); };
  const refs = [...n.params.filter((p) => p.name).flatMap((p) => ['{' + p.name + '}', ...storedFields(p.type).filter((f) => f.type !== 'belongs_to').map((f) => '{' + p.name + '.' + f.name + '}')]),
    ...storedFields(n.to || 'User').filter((f) => f.type !== 'belongs_to').map((f) => '{recipient.' + f.name + '}')];
  return [
    h('div', { class: 'row2' },
      field(t('Sent to'), select(n.to || 'User', [['User', t('A user')], ...modelNames().filter((m) => m !== 'User').map((m) => [m, An(m)])], (v) => { n.to = v; redraw(); }), t('Mail goes to its email address.')),
      field(t('By'), h('div', { class: 'checks' }, check(t('mail'), via.includes('mail'), toggle('mail')), check(t('kept in the app'), via.includes('database'), toggle('database'))))),
    sec(t('It is given'), ParamRows(n.params, redraw)),
    via.includes('mail') && sec(t('The mail'),
      field(t('Subject'), input(n.subject, (v) => { n.subject = v; }, { placeholder: t('Order {order.number} has shipped') })),
      field(t('Text'), h('textarea', { rows: 4, spellcheck: 'true', oninput: (e) => { n.lines = e.target.value; } }, n.lines), t('One paragraph on each line.')),
      h('div', { class: 'row2' },
        field(t('Button'), input(n.actionText, (v) => { n.actionText = v; }, { placeholder: t('none') })),
        field(t('Leading to'), input(n.actionUrl, (v) => { n.actionUrl = v; }, { placeholder: 'https://…' }))),
      refs.length ? h('p', { class: 'hint' }, t('Put a value in with braces: {names}', { names: refs.slice(0, 10).map((r) => code(r + ' ')) })) : ''),
    via.includes('database') && sec(t('What is kept'), para(t('What the app can show of it later, by name.')),
      h('div', { class: 'field-rows' },
        n.data.map((row, i) => h('div', { class: 'field-row narrow' },
          input(row.field, (v) => { row.field = v.trim(); }, { placeholder: t('name') }),
          input(row.value, (v) => { row.value = v; }, { placeholder: t('a value, or $name') }),
          h('button', { class: 'x', title: t('Remove'), onclick: () => { n.data.splice(i, 1); redraw(); } }, '×'))),
        button(t('+ Value'), () => { n.data.push({ field: '', value: '' }); redraw(); }, 'small'))),
    via.includes('database') && sec(t('In the bell'), para(t('What the bell in the app\'s header lists. Left empty, the mail\'s subject, its lines and its button\'s link say it.')),
      h('div', { class: 'row2' },
        field(t('Title'), input(n.noticeTitle, (v) => { n.noticeTitle = v; }, { placeholder: n.subject || title(words(n.name || t('Notification')).toLowerCase()) })),
        field(t('Tone'), select(n.tone, [['', t('None')], ['info', t('Info')], ['success', t('Success')], ['warning', t('Warning')], ['danger', t('Danger')]], (v) => { n.tone = v; }))),
      field(t('Body'), input(n.noticeBody, (v) => { n.noticeBody = v; }, { placeholder: t('the mail\'s lines') })),
      field(t('Leads to'), input(n.noticeUrl, (v) => { n.noticeUrl = v; }, { placeholder: t('the page of the record it is given') }))),
    check(t('Send it from the queue, not while the caller waits'), n.queued, (v) => { n.queued = v; }),
  ];
}

const notificationDraft = (e) => ({
  to: e.to || 'User', params: copy(e.params || []), via: (e.via || []).length ? [...e.via] : ['mail'], subject: e.subject || '', lines: (e.lines || []).join('\n'),
  actionText: e.action ? e.action.text : '', actionUrl: e.action ? e.action.url : '', queued: !!e.queued,
  noticeTitle: (e.notice && e.notice.title) || '', noticeBody: (e.notice && e.notice.body) || '', noticeUrl: (e.notice && e.notice.url) || '', tone: (e.notice && e.notice.tone) || '',
  data: Object.entries(e.data || {}).map(([key, value]) => ({ field: key, value: argShown(value) })),
});

function notificationEntry(base, n) {
  const next = { ...base };
  if (n.to && n.to !== 'User') next.to = n.to; else delete next.to;
  next.params = cleanParams(n.params);
  if (!next.params.length) delete next.params;
  const justMail = n.via.length === 1 && n.via[0] === 'mail';
  if (justMail) delete next.via; else next.via = ['mail', 'database'].filter((v) => n.via.includes(v));
  const lines = n.lines.split('\n').map((l) => l.trim()).filter(Boolean);
  if (n.via.includes('mail') && n.subject.trim()) next.subject = n.subject.trim(); else delete next.subject;
  if (n.via.includes('mail') && lines.length) next.lines = lines; else delete next.lines;
  if (n.via.includes('mail') && n.actionText.trim() && n.actionUrl.trim()) next.action = { text: n.actionText.trim(), url: n.actionUrl.trim() }; else delete next.action;
  const data = Object.fromEntries(n.data.filter((r) => r.field).map((r) => [r.field, argRead(r.value)]));
  if (n.via.includes('database') && Object.keys(data).length) next.data = data; else delete next.data;
  const notice = Object.fromEntries([['title', n.noticeTitle], ['body', n.noticeBody], ['url', n.noticeUrl], ['tone', n.tone]].map(([k, v]) => [k, v.trim()]).filter(([, v]) => v));
  if (n.via.includes('database') && Object.keys(notice).length) next.notice = notice; else delete next.notice;
  if (n.queued) next.queued = true; else delete next.queued;
  return ordered(next, ['kind', 'name', 'domain', 'to', 'params', 'via', 'subject', 'lines', 'action', 'data', 'notice', 'queued']);
}

DRAWERS.notification = (d) => {
  const ref = named('notification', d.notification);
  if (!d.form) d.form = notificationDraft(ref.entry);
  const senders = sendersOf(d.notification);
  return {
    over: t('Notification'),
    title: d.notification,
    body: [
      NotificationForm(d.form, redrawDrawer),
      h('div', { class: 'actions' }, button(t('Save'), () => saveEntries([[ref, notificationEntry(copy(ref.entry), d.form)]], () => { d.form = null; }), 'primary')),
      sec(t('Who sends it'), h('ul', { class: 'list' },
        senders.map((name) => h('li', {}, t('a step of {name}', { name: h('strong', {}, name) }))),
        !senders.length && h('li', { class: 'muted' }, t('No step yet. Add a “Send a notification” step to a job or an action.')))),
      sec(t('Rename or remove'),
        h('div', { class: 'inline' },
          input(d.rename !== undefined ? d.rename : d.notification, (v) => { d.rename = v.trim(); }),
          button(t('Rename'), () => { const to = d.rename; if (to && to !== d.notification) act(tool('rename', { what: 'notification', names: [d.notification, to] }), () => { d.notification = to; d.rename = undefined; }); })),
        h('div', { class: 'actions' },
          button(t('Remove {name}', { name: d.notification }), () => ask(t('Remove {name}?', { name: d.notification }), { yes: t('Remove {name}', { name: d.notification }) }).then((yes) => yes && act(tool('remove', { what: 'notification', names: [d.notification] }), () => { S.drawer = null; })), 'danger'),
          button(t('Edit as JSON'), () => openPanel('raw', { file: ref.file })))),
    ],
  };
};

DRAWERS['new-notification'] = (d) => {
  if (!d.spec) d.spec = { name: '', form: notificationDraft({}) };
  const spec = d.spec;
  return {
    over: t('New'),
    title: t('Notification'),
    body: [
      para(t('A message the app sends when a step says so: by mail, or kept for the app to show.')),
      field(t('Name'), input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'OrderShipped', autofocus: true }), t('What it tells, capitalised.')),
      NotificationForm(spec.form, redrawDrawer),
    ],
    foot: button(t('Create notification'), () => {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(spec.name)) return showError([{ text: t('Name the notification with a capitalised word, such as OrderShipped.') }]);
      const about = spec.form.params.map((p) => named('model', p.type)).find(Boolean) || named('model', spec.form.to);
      const domain = about ? about.entry.domain || '' : '';
      const entry = notificationEntry({ kind: 'notification', name: spec.name, ...(domain ? { domain } : {}) }, spec.form);
      act(writeFiles({ [folderOf(domain) + 'notifications/' + spec.name + '.json']: entry }), () => { S.drawer = { type: 'notification', notification: spec.name }; });
    }, 'primary'),
  };
};

const ALLOW = [['authenticated', t('Signed-in users')], ['role:admin', t('Admins')], ['public', t('Anyone')]];

DRAWERS.endpoints = (d) => {
  const ctrls = controllersOf(d.model);
  const policy = policyOf(d.model);
  const rules = (policy && policy.entry.rules) || {};
  const owners = storedFields(d.model).filter((f) => f.type === 'belongs_to' && f.model === 'User').map((f) => f.name);
  const fits = actions().filter((a) => ((a.entry.params || [])[0] || {}).type === d.model);
  const any = actions();
  if (!d.spec) d.spec = { name: '', action: (fits[0] || any[0] || { entry: {} }).entry.name || '', on: 'record', method: 'post', allow: 'authenticated' };
  const spec = d.spec;
  const offered = spec.on === 'record' ? fits : any;
  const served = [...new Set(ctrls.flatMap((c) => (c.entry.endpoints || []).map((e) => e.name)))];
  const renaming = served.includes(d.renaming) ? d.renaming : served[0];
  if (!ctrls.length) return { over: d.model, title: t('Endpoints'), body: [para(t('An endpoint is served through the API, and {model} is not in it yet.', { model: d.model })), Expose(d)] };
  return {
    over: d.model,
    title: t('Endpoints'),
    body: [
      para(t('What can be done with {a_model} beyond listing, showing, creating, updating and deleting it. Each endpoint runs an action.', { a_model: an(d.model) })),
      sec(t('Served now'),
        h('ul', { class: 'list' },
          ctrls.flatMap((c) => (c.entry.endpoints || []).map((e) => h('li', {},
            h('strong', {}, title(e.name)), ' → ', h('a', { class: 'jobref', href: '#', onclick: (ev) => { ev.preventDefault(); openPanel('action', { action: e.action }); } }, e.action),
            h('span', { class: 'row-actions' }, h('button', { class: 'x', title: t('Remove'), onclick: () => act(tool('remove', { what: 'endpoint', names: [d.model, e.name], api: c.entry.api })) }, '×')),
            h('span', { class: 'about' }, code((e.method || 'post').toUpperCase() + ' ' + endpointPath(d.model, e)), ' · ', (rules[e.name] || []).length ? t.join(rules[e.name].map(whoText)) : t('no one'))))),
          !ctrls.some((c) => (c.entry.endpoints || []).length) && h('li', { class: 'muted' }, t('None yet.')))),
      served.length > 0 && sec(t('Rename one'),
        h('div', { class: 'inline', 'data-rename-endpoint': '' },
          select(renaming, served, (v) => { d.renaming = v; }),
          input(d.renamed || '', (v) => { d.renamed = v.trim(); }, { placeholder: 'settle', 'aria-label': t('Its new name') }),
          button(t('Rename'), () => {
            const from = served.includes(d.renaming) ? d.renaming : served[0];
            const to = d.renamed;
            if (!to || to === from) return;
            act(tool('rename', { what: 'endpoint', names: [d.model, from, to] }), () => { d.renaming = to; d.renamed = undefined; });
          })),
        para(t('Its rule, the buttons that run it and its icon follow. Its address changes, which clients of the API notice.'))),
      sec(t('Add one'),
        h('div', { class: 'row2' },
          field(t('Acts on'), select(spec.on, [['record', t('One {model}', { model: lower(d.model) })], ['collection', t('All of them')]], (v) => { spec.on = v; spec.action = ''; redrawDrawer(); })),
          field(t('Called'), input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'pay' }), t('Lowercase, with underscores.'))),
        offered.length
          ? field(t('Runs'), select(spec.action, [['', t('Choose an action…')], ...offered.map((a) => a.entry.name)], (v) => { spec.action = v; }), spec.on === 'record' ? t('An action that is given {a_model} first.', { a_model: an(d.model) }) : null)
          : para(spec.on === 'record' ? t('No action takes {a_model} yet.', { a_model: an(d.model) }) : t('There is no action yet.')),
        h('div', { class: 'row2' },
          field(t('How'), select(spec.method, [['post', t('POST: it changes something')], ['get', t('GET: it only reads')], ['put', 'PUT'], ['patch', 'PATCH'], ['delete', 'DELETE']], (v) => { spec.method = v; })),
          field(t('Who may'), select(spec.allow, [...ALLOW, ...owners.map((o) => ['owner:' + o + ',role:admin', t('Its {field}, and admins', { field: o })])], (v) => { spec.allow = v; }))),
        h('div', { class: 'actions' },
          offered.length > 0 && button(t('Add'), () => {
            if (!/^[a-z][a-z0-9_]*$/.test(spec.name)) return showError([{ text: t('Name it in lowercase, with underscores, such as pay or mark_shipped.') }]);
            if (!spec.action) return showError([{ text: t('Choose the action it runs.') }]);
            const args = { model: d.model, name: spec.name, action: spec.action, api: ctrls[0].entry.api, allow: spec.allow };
            if (spec.method !== 'post') args.method = spec.method;
            if (spec.on === 'collection') args.collection = true;
            act(tool('add_endpoint', args), () => { d.spec = null; });
          }, 'primary'),
          button(t('+ New action for {a_model}', { a_model: an(d.model) }), () => openPanel('new-action', { takes: d.model })))),
    ],
  };
};
