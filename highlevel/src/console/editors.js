// The drawers: where a frame of the storyboard is changed. Every change is one
// of the operations the command line has, or a checked write of an entry.
'use strict';

const DRAWERS = {};

const sec = (heading, ...kids) => h('section', { class: 'sec' }, heading && h('h4', {}, heading), kids);
const para = (...kids) => h('p', { class: 'para' }, kids);

const ACCESS = {
  members: { label: 'Signed-in users may do everything', rules: ['list,show,create,update,delete=authenticated'] },
  readers: { label: 'Anyone may read; signed-in users change', rules: ['list,show=public', 'create,update,delete=authenticated'] },
  admins: { label: 'Signed-in users read; admins change', rules: ['list,show=authenticated', 'create,update,delete=role:admin'] },
  open: { label: 'Anyone may do everything', rules: ['list,show,create,update,delete=public'] },
  none: { label: 'Not in the API', rules: null },
};

const VALUE_TYPES = ['text', 'integer', 'decimal', 'boolean', 'datetime', 'any'];

/// Run operations one after another, stopping at the first that is refused.
async function sequence(steps) {
  let last = { ok: true, data: {} };
  const notes = [];
  for (const step of steps) {
    last = await step();
    if (!last.ok) return last;
    notes.push(...((last.data && last.data.notes) || []));
  }
  return { ok: true, data: { ...(last.data || {}), notes } };
}

const folderOf = (domain) => 'highlevel/' + (domain ? 'domains/' + domain.toLowerCase() + '/' : '');
const modelPath = (name, domain) => folderOf(domain) + 'models/' + name + '.json';

// ---------------------------------------------------------------- fields

const isNumber = (f) => ['integer', 'decimal', 'money'].includes(f.type);
const isText = (f) => ['text', 'longtext', 'email'].includes(f.type);
const isRelation = (f) => f.type === 'belongs_to' || f.type === 'has_many';

/// A field as it is written in an entry: only the keys its type takes, in the usual order.
function tidy(f) {
  const out = { name: (f.name || '').trim(), type: f.type };
  if (f.type === 'enum') out.values = f.values || [];
  if (isRelation(f)) out.model = f.model || '';
  if (f.optional && f.type !== 'has_many') out.optional = true;
  if (f.unique && !isRelation(f) && f.type !== 'boolean') out.unique = true;
  if (isNumber(f) || isText(f)) {
    if (f.min !== undefined && f.min !== '') out.min = Number(f.min);
    if (f.max !== undefined && f.max !== '') out.max = Number(f.max);
  }
  if (!isRelation(f) && f.default !== undefined && f.default !== '') {
    out.default = isNumber(f) ? Number(f.default) : f.type === 'boolean' ? (f.default === true || /^(true|yes|1)$/i.test(String(f.default))) : String(f.default);
  }
  return out;
}

function FieldForm(f, redraw) {
  const others = [...new Set([...modelNames(), 'User'])];
  const relation = isRelation(f);
  const bounded = isNumber(f) || isText(f);
  return h('div', { class: 'field-form' },
    h('div', { class: 'row2' },
      field('Name', input(f.name, (v) => { f.name = v; }, { placeholder: 'total' })),
      field('Type', select(f.type, TYPES.map((t) => [t, TYPE_WORDS[t]]), (v) => { f.type = v; redraw(); }))),
    f.type === 'enum' && field('Values', input((f.values || []).join(', '), (v) => { f.values = v.split(',').map((x) => x.trim()).filter(Boolean); }, { placeholder: 'draft, paid, shipped' }), 'Separate them with commas.'),
    relation && field('Of which entity', select(f.model || '', [['', 'Choose…'], ...others], (v) => { f.model = v; }),
      f.type === 'has_many' ? 'That entity needs a “belongs to” field pointing back at this one.' : null),
    bounded && h('div', { class: 'row2' },
      field(isNumber(f) ? 'Smallest' : 'Shortest', input(f.min, (v) => { f.min = v; }, { inputmode: 'decimal' })),
      field(isNumber(f) ? 'Largest' : 'Longest', input(f.max, (v) => { f.max = v; }, { inputmode: 'decimal' }))),
    !relation && field('Starts as', f.type === 'boolean'
      ? select(f.default === undefined ? '' : String(f.default), [['', 'Nothing'], ['true', 'Yes'], ['false', 'No']], (v) => { f.default = v === '' ? undefined : v; })
      : f.type === 'enum'
        ? select(f.default === undefined ? '' : f.default, [['', 'Nothing'], ...(f.values || [])], (v) => { f.default = v === '' ? undefined : v; })
        : input(f.default === undefined ? '' : String(f.default), (v) => { f.default = v; }), 'The value a new record starts with, if any.'),
    f.type !== 'has_many' && h('div', { class: 'checks' },
      check('May be empty', f.optional, (v) => { f.optional = v; }),
      !relation && f.type !== 'boolean' && check('No two records alike', f.unique, (v) => { f.unique = v; })));
}

// ---------------------------------------------------------------- entity

DRAWERS.missing = () => ({ title: 'Nothing here', body: para('That part of the app is gone.') });

DRAWERS.entity = (d) => {
  const ref = named('model', d.model);
  const m = ref.entry;
  const fs = m.fields || [];
  const ctrls = controllersOf(d.model);
  const exposed = ctrls.length > 0;
  const redraw = redrawDrawer;

  const saveField = () => {
    const next = tidy(d.draft);
    if (!next.name) return showError([{ text: 'Give the field a name.' }]);
    const steps = [];
    if (d.edit !== '+' && next.name !== d.edit) {
      steps.push(() => tool('rename', { what: 'field', names: [d.model, d.edit, next.name] }));
    }
    steps.push(async () => {
      // After a rename the entry on disk has changed: start from it.
      if (steps.length > 1) await reload();
      const now = named('model', d.model);
      const entry = copy(now.entry);
      entry.fields = entry.fields || [];
      const files = {};
      if (d.edit === '+') {
        entry.fields.push(next);
        if (next.type !== 'has_many') {
          for (const c of controllersOf(d.model)) {
            const res = named('resource', c.entry.resource);
            if (d.show && res) files[res.file] = fileWith(res, { ...res.entry, fields: [...(res.entry.fields || []), next.name] });
            for (const req of Object.values(c.entry.requests || {})) {
              const r = named('request', req);
              if (d.ask && r) files[r.file] = fileWith(r, { ...r.entry, fields: [...(r.entry.fields || []), next.name] });
            }
          }
        }
      } else {
        entry.fields = entry.fields.map((f) => (f.name === next.name ? next : f));
      }
      files[now.file] = fileWith(now, entry);
      return writeFiles(files);
    });
    return act(sequence(steps), () => { d.edit = null; d.draft = null; });
  };

  const editor = () => h('div', { class: 'inline-edit' },
    FieldForm(d.draft, redraw),
    d.edit === '+' && exposed && d.draft.type !== 'has_many' && h('div', { class: 'checks' },
      check('Show it in the table', d.show, (v) => { d.show = v; }),
      check('Ask for it in the forms', d.ask, (v) => { d.ask = v; })),
    h('div', { class: 'actions' },
      button(d.edit === '+' ? 'Add field' : 'Save field', saveField, 'primary'),
      button('Cancel', () => { d.edit = null; d.draft = null; redraw(); }),
      d.edit !== '+' && button('Remove', () => {
        if (confirm('Remove ' + d.model + '.' + d.edit + '? It is taken out of the forms and the table too. Its column and the values in it are dropped at the next apply.')) {
          act(tool('remove', { what: 'field', names: [d.model, d.edit] }), () => { d.edit = null; d.draft = null; });
        }
      }, 'danger')));

  const textFields = fs.filter(isText);
  const searchable = m.searchable || [];
  const setSearch = (name, on) => {
    const next = on ? [...searchable, name] : searchable.filter((x) => x !== name);
    const entry = copy(m);
    if (next.length) entry.searchable = next; else delete entry.searchable;
    const changes = [[ref, entry]];
    const app = ofKind('app')[0];
    if (next.length && app && !(app.entry.primitives || {}).search) {
      changes.push([app, { ...app.entry, primitives: { ...(app.entry.primitives || {}), search: 'database' } }]);
    }
    saveEntries(changes);
  };

  return {
    over: 'Entity',
    title: d.model,
    body: [
      sec('What it is',
        h('div', { class: 'inline' },
          input(d.meaning !== undefined ? d.meaning : (glossary()[d.model] || ''), (v) => { d.meaning = v; }, { placeholder: 'One or two plain sentences: what a ' + lower(d.model) + ' is.' }),
          button('Save', () => {
            const text = (d.meaning || '').trim();
            act(text ? tool('add_term', { term: d.model, text }) : tool('remove', { what: 'term', names: [d.model] }), () => { d.meaning = undefined; });
          })),
        para('It becomes a comment in the code and a description in the API document.')),
      sec('Fields',
        h('ul', { class: 'list' }, fs.map((f) => (d.edit === f.name
          ? h('li', { class: 'editing' }, editor())
          : h('li', { class: 'pick-row', onclick: () => { d.edit = f.name; d.draft = copy(f); redraw(); } },
            h('strong', {}, f.name), h('span', { class: 'muted' }, typeText(f)),
            f.optional && tag('may be empty'), f.unique && tag('unique'), f.default !== undefined && tag('= ' + f.default),
            h('span', { class: 'edit-hint' }, 'Edit'))))),
        d.edit === '+' ? editor() : button('+ Field', () => { d.edit = '+'; d.draft = { name: '', type: 'text' }; d.show = true; d.ask = true; redraw(); }),
        para('Every entity also has ', code('id'), ', ', code('created_at'), ' and ', code('updated_at'), '.')),
      textFields.length ? sec('Search',
        para('The table’s search box looks in the fields ticked here.'),
        h('div', { class: 'checks' }, textFields.map((f) => check(f.name, searchable.includes(f.name), (v) => setSearch(f.name, v))))) : '',
      sec('Rename or remove',
        h('div', { class: 'inline' },
          input(d.rename !== undefined ? d.rename : d.model, (v) => { d.rename = v.trim(); }),
          button('Rename', () => {
            const to = d.rename;
            if (!to || to === d.model) return;
            act(tool('rename', { what: 'model', names: [d.model, to] }), () => { d.model = to; d.rename = undefined; });
          })),
        para('A renamed entity keeps its records: its table is renamed at the next apply.'),
        h('div', { class: 'actions' },
          button('Remove ' + d.model, () => {
            if (confirm('Remove ' + d.model + ', with its policy, forms and table? Its records are dropped at the next apply.')) {
              act(tool('remove', { what: 'model', names: [d.model] }), () => { S.drawer = null; });
            }
          }, 'danger'),
          button('Edit as JSON', () => openPanel('raw', { file: ref.file })))),
    ],
  };
};

/// The rows of fields a new entity starts with: used by the wizard too.
function FieldRows(fields, redraw, entityNames) {
  const others = [...new Set([...entityNames, 'User'])];
  return h('div', { class: 'field-rows' },
    fields.map((f, i) => h('div', { class: 'field-row' },
      input(f.name, (v) => { f.name = v; }, { placeholder: 'field name', 'aria-label': 'Field name' }),
      select(f.type, TYPES.map((t) => [t, TYPE_WORDS[t]]), (v) => { f.type = v; redraw(); }, { 'aria-label': 'Type' }),
      f.type === 'enum'
        ? input((f.values || []).join(', '), (v) => { f.values = v.split(',').map((x) => x.trim()).filter(Boolean); }, { placeholder: 'draft, paid, shipped', 'aria-label': 'Values' })
        : isRelation(f)
          ? select(f.model || '', [['', 'which entity…'], ...others], (v) => { f.model = v; }, { 'aria-label': 'Entity' })
          : h('span', { class: 'spacer' }),
      f.type !== 'has_many' ? check('may be empty', f.optional, (v) => { f.optional = v; }) : h('span', { class: 'spacer' }),
      h('button', { class: 'x', title: 'Remove this field', onclick: () => { fields.splice(i, 1); redraw(); } }, '×'))),
    button('+ Field', () => { fields.push({ name: '', type: 'text' }); redraw(); }, 'small'));
}

/// Create entities with their rules and their place in the API.
function createEntities(specs, api) {
  const files = {};
  for (const spec of specs) {
    const entry = { kind: 'model', name: spec.name };
    if (spec.domain) entry.domain = spec.domain;
    entry.fields = spec.fields.filter((f) => (f.name || '').trim()).map(tidy);
    files[modelPath(spec.name, spec.domain)] = entry;
  }
  const steps = [() => writeFiles(files)];
  for (const spec of specs) {
    const rules = (ACCESS[spec.access] || ACCESS.none).rules;
    if (!rules) continue;
    steps.push(() => tool('add_policy', { model: spec.name, rules }));
    steps.push(() => tool('add_resource', { model: spec.name, api: api || 'v1' }));
  }
  return sequence(steps);
}

const signsIn = () => (appEntry().apis || []).every((a) => a.auth !== 'none');
const accessChoices = (auth) => Object.entries(ACCESS).filter(([key]) => auth || ['open', 'none'].includes(key)).map(([key, a]) => [key, a.label]);

DRAWERS['new-entity'] = (d) => {
  if (!d.spec) d.spec = { name: '', domain: '', fields: [{ name: 'name', type: 'text' }], access: signsIn() ? 'members' : 'open' };
  const spec = d.spec;
  const domains = [...new Set(S.entries.map((e) => e.entry.domain).filter(Boolean))];
  const apis = (appEntry().apis || []).map((a) => a.version);
  return {
    over: 'New',
    title: 'Entity',
    body: [
      h('div', { class: 'row2' },
        field('Name', input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'Order', autofocus: true }), 'One thing, capitalised: Order, Customer.'),
        field('Domain', [input(spec.domain, (v) => { spec.domain = v.trim(); }, { placeholder: 'none', list: 'domains' }), h('datalist', { id: 'domains' }, domains.map((x) => h('option', { value: x })))], 'Optional. Groups the code: Sales.')),
      sec('Fields', FieldRows(spec.fields, redrawDrawer, modelNames())),
      sec('Who may use it', select(spec.access, accessChoices(signsIn()), (v) => { spec.access = v; }),
        para('This draws its table and forms and puts it in the API. Each part can be changed afterwards.')),
    ],
    foot: button('Create entity', () => {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(spec.name)) return showError([{ text: 'Name the entity with a capitalised word, such as Order.' }]);
      act(createEntities([spec], apis[0]), () => { S.drawer = { type: 'entity', model: spec.name }; });
    }, 'primary'),
  };
};

// ---------------------------------------------------------------- table and forms

const requestName = (model, op) => (op === 'create' ? 'Store' : 'Update') + model + 'Request';

/// Put an operation in the API or take it out, with the request entry a form needs.
function setOperation(ctrl, op, on) {
  const c = copy(ctrl.entry);
  const files = {};
  c.operations = OPS.filter((o) => (o === op ? on : (c.operations || []).includes(o)));
  if (op === 'create' || op === 'update') {
    c.requests = c.requests || {};
    if (on && !c.requests[op]) {
      const name = requestName(c.model, op);
      const entry = { kind: 'request', name };
      if (c.domain) entry.domain = c.domain;
      Object.assign(entry, { api: c.api, model: c.model, operation: op, fields: storedFields(c.model).map((f) => f.name) });
      files[ctrl.file.replace('/controllers/', '/requests/').replace(/[^/]+$/, name + '.json')] = entry;
      c.requests[op] = name;
    } else if (!on && c.requests[op]) {
      const req = named('request', c.requests[op]);
      if (req) files[req.file] = req.list ? S.files[req.file].filter((_, i) => i !== req.at) : null;
      delete c.requests[op];
    }
    if (!Object.keys(c.requests).length) delete c.requests;
  }
  files[ctrl.file] = fileWith(ctrl, c);
  return act(writeFiles(files));
}

function Expose(d) {
  const apis = (appEntry().apis || []).map((a) => a.version);
  const policy = policyOf(d.model);
  if (d.access === undefined) d.access = signsIn() ? 'members' : 'open';
  return [
    para(d.model + ' is not in the API: it has no table and no forms yet.'),
    !policy && field('Who may use it', select(d.access, accessChoices(signsIn()).filter(([k]) => k !== 'none'), (v) => { d.access = v; })),
    h('div', { class: 'actions' }, button('Put it in the API', () => {
      const steps = [];
      if (!policy) steps.push(() => tool('add_policy', { model: d.model, rules: ACCESS[d.access].rules }));
      const allowed = policy ? OPS.filter((op) => ((policy.entry.rules || {})[op] || []).length) : OPS;
      steps.push(() => tool('add_resource', { model: d.model, api: apis[0] || 'v1', only: allowed }));
      act(sequence(steps));
    }, 'primary')),
    policy && para('Only what its access rules allow is exposed. Change them under Access.'),
  ];
}

/// A list whose order matters, with a way to add from what is left.
function Ordered(items, choices, onchange, label) {
  const move = (i, by) => { const next = [...items]; const [x] = next.splice(i, 1); next.splice(i + by, 0, x); onchange(next); };
  const left = choices.filter((c) => !items.includes(c));
  return h('div', {},
    h('ul', { class: 'list ordered' }, items.map((item, i) => h('li', {},
      h('strong', {}, item),
      h('span', { class: 'row-actions' },
        h('button', { class: 'x', title: 'Move up', disabled: i === 0, onclick: () => move(i, -1) }, '↑'),
        h('button', { class: 'x', title: 'Move down', disabled: i === items.length - 1, onclick: () => move(i, 1) }, '↓'),
        h('button', { class: 'x', title: 'Remove', onclick: () => onchange(items.filter((_, j) => j !== i)) }, '×'))))),
    left.length ? select('', [['', label], ...left], (v) => { if (v) onchange([...items, v]); }) : '');
}

DRAWERS.table = (d) => {
  const ctrl = controllersOf(d.model)[0];
  if (!ctrl) return { over: d.model, title: 'Table', body: Expose(d) };
  const c = ctrl.entry;
  const res = named('resource', c.resource);
  const stored = storedFields(d.model);
  const reach = stored.filter((f) => f.type === 'belongs_to').flatMap((f) => storedFields(f.model).filter((x) => x.type !== 'belongs_to').map((x) => f.name + '.' + x.name));
  const columns = ['id', ...stored.map((f) => f.name), ...reach, 'created_at', 'updated_at'];
  const toggle = (key, name, on) => {
    const next = copy(c);
    next[key] = on ? [...(next[key] || []), name] : (next[key] || []).filter((x) => x !== name);
    if (!next[key].length) delete next[key];
    saveEntries([[ctrl, next]]);
  };
  return {
    over: d.model,
    title: 'Table',
    body: [
      sec('Columns', para('What a record shows, in this order. ', code('customer.name'), ' reaches into a related record.'),
        res ? Ordered(res.entry.fields || [], columns, (next) => saveEntries([[res, { ...res.entry, fields: next }]]), 'Add a column…') : para('Its resource entry is missing.')),
      sec('Filters', para('Fields a list can be narrowed by.'),
        h('div', { class: 'checks' }, stored.map((f) => check(f.name, (c.filters || []).includes(f.name), (v) => toggle('filters', f.name, v))))),
      sec('Sorting', para('Fields a list can be ordered by.'),
        h('div', { class: 'checks' }, ['id', ...stored.filter((f) => f.type !== 'belongs_to').map((f) => f.name), 'created_at', 'updated_at'].map((name) => check(name, (c.sorts || []).includes(name), (v) => toggle('sorts', name, v))))),
      sec('What can be done',
        h('div', { class: 'checks' }, OPS.map((op) => check(op, (c.operations || []).includes(op), (v) => setOperation(ctrl, op, v)))),
        para('Each one needs a rule under Access.')),
      sec('API', para('Version ', code(c.api), '. ', routes().filter((r) => r.model === d.model && r.api === c.api).length + ' endpoints.'),
        h('div', { class: 'actions' },
          button('Take out of the API', () => {
            if (confirm('Take ' + d.model + ' out of API ' + c.api + '? Its table and forms go; the entity and its records stay.')) act(tool('remove', { what: 'resource', names: [d.model], api: c.api }));
          }, 'danger'),
          button('Edit as JSON', () => openPanel('raw', { file: ctrl.file })))),
    ],
  };
};

DRAWERS.form = (d) => {
  const ctrl = controllersOf(d.model)[0];
  const heading = d.op === 'create' ? 'New form' : 'Edit form';
  if (!ctrl) return { over: d.model, title: heading, body: Expose(d) };
  const c = ctrl.entry;
  if (!(c.operations || []).includes(d.op)) {
    return {
      over: d.model, title: heading,
      body: [para(d.op === 'create' ? 'Records are not created through the API, so there is no form.' : 'Records are not changed through the API, so there is no form.'),
        h('div', { class: 'actions' }, button(d.op === 'create' ? 'Allow creating' : 'Allow changing', () => setOperation(ctrl, d.op, true), 'primary')),
        para('It needs a rule for “' + d.op + '” under Access.')],
    };
  }
  const req = named('request', (c.requests || {})[d.op]);
  const wanted = (req && req.entry.fields) || [];
  const stored = storedFields(d.model);
  return {
    over: d.model,
    title: heading,
    body: [
      sec('Inputs', para(d.op === 'create' ? 'What is asked for when a record is created.' : 'What may be changed afterwards.'),
        req ? Ordered(wanted, stored.map((f) => f.name), (next) => saveEntries([[req, { ...req.entry, fields: next }]]), 'Add an input…') : para('Its request entry is missing.'),
        para('Each input is checked by its field’s type and rules: a required field must be given, an email must be one, a number stays in its bounds.')),
      sec('', h('div', { class: 'actions' },
        button('Remove this form', () => setOperation(ctrl, d.op, false), 'danger'),
        req && button('Edit as JSON', () => openPanel('raw', { file: req.file })))),
    ],
  };
};

// ---------------------------------------------------------------- access

DRAWERS.access = (d) => {
  const policy = policyOf(d.model);
  const owners = fieldsOf(d.model).filter((f) => f.type === 'belongs_to' && f.model === 'User').map((f) => f.name);
  if (!policy) {
    return {
      over: d.model, title: 'Access',
      body: [para('There are no rules, so nobody may use ' + d.model + ' through the API. Start from one of these:'),
        h('div', { class: 'stack' }, accessChoices(signsIn()).filter(([k]) => k !== 'none').map(([key, label]) => button(label, () => act(tool('add_policy', { model: d.model, rules: ACCESS[key].rules })))))],
    };
  }
  const rules = policy.entry.rules || {};
  const save = (op, list) => {
    const next = copy(policy.entry);
    next.rules = next.rules || {};
    if (list.length) next.rules[op] = list; else delete next.rules[op];
    saveEntries([[policy, next]]);
  };
  d.add = d.add || {};
  const adder = (op) => {
    const a = d.add[op] || (d.add[op] = { kind: '', value: '' });
    const have = rules[op] || [];
    const kinds = [['', 'Allow…'], ['public', 'anyone'], ['authenticated', 'signed-in users'], ['role', 'a role…']];
    if (owners.length && op !== 'list' && op !== 'create') kinds.push(['owner', 'its owner…']);
    return h('span', { class: 'adder' },
      select(a.kind, kinds, (v) => {
        a.kind = v;
        if (v === 'public' || v === 'authenticated') { d.add[op] = null; if (!have.includes(v)) save(op, [...have, v]); else redrawDrawer(); } else redrawDrawer();
      }),
      a.kind === 'role' && [input(a.value, (v) => { a.value = v.trim(); }, { placeholder: 'admin' }), button('Add', () => { if (a.value) { d.add[op] = null; save(op, [...have, 'role:' + a.value]); } }, 'small')],
      a.kind === 'owner' && [select(a.value || owners[0], owners, (v) => { a.value = v; }), button('Add', () => { const who = 'owner:' + (a.value || owners[0]); d.add[op] = null; save(op, [...have, who]); }, 'small')]);
  };
  return {
    over: d.model,
    title: 'Access',
    body: [
      para('Who may do what. Any one of those listed is enough; an operation with nobody listed is closed to everyone.'),
      h('table', { class: 'access-edit' }, h('tbody', {}, OPS.map((op) => h('tr', {},
        h('th', {}, op),
        h('td', {},
          (rules[op] || []).map((who) => h('span', { class: 'who who-' + who.split(':')[0] }, whoText(who),
            h('button', { class: 'x', title: 'Remove', onclick: () => save(op, rules[op].filter((w) => w !== who)) }, '×'))),
          !(rules[op] || []).length && h('span', { class: 'who none' }, 'no one'),
          adder(op)))))),
      !owners.length && para('To allow “its owner”, give ' + d.model + ' a “belongs to” field of User.'),
      sec('', h('div', { class: 'actions' }, button('Edit as JSON', () => openPanel('raw', { file: policy.file })))),
    ],
  };
};

// ---------------------------------------------------------------- triggers

DRAWERS.triggers = (d) => {
  const hooks = hooksOf(d.model);
  const fitting = jobs().filter((j) => (j.entry.params || []).length === 1 && j.entry.params[0].type === d.model).map((j) => j.entry.name);
  if (!d.on) d.on = 'created';
  if (!d.pick || !fitting.includes(d.pick)) d.pick = fitting[0] || '';
  return {
    over: d.model,
    title: 'Triggers',
    body: [
      para('Jobs that start when a ' + lower(d.model) + ' is created, updated or deleted.'),
      h('ul', { class: 'list' }, hooks.map((hook) => h('li', {},
        h('span', {}, 'when ' + hook.on + ' → '), h('strong', {}, hook.job),
        h('span', { class: 'row-actions' },
          h('button', { class: 'x', title: 'Open the job', onclick: () => openPanel('job', { job: hook.job }) }, '↗'),
          h('button', { class: 'x', title: 'Remove', onclick: () => act(tool('remove', { what: 'hook', names: [d.model, hook.on, hook.job] })) }, '×')))),
        !hooks.length && h('li', { class: 'muted' }, 'None.')),
      sec('Start a job',
        fitting.length
          ? h('div', { class: 'inline' },
            select(d.on, ['created', 'updated', 'deleted'].map((x) => [x, 'when ' + x]), (v) => { d.on = v; }),
            select(d.pick, fitting, (v) => { d.pick = v; }),
            button('Add', () => act(tool('add_hook', { model: d.model, on: d.on, job: d.pick })), 'primary'))
          : para('No job takes a ' + lower(d.model) + ' yet. A job started this way is given the record as its one parameter.'),
        h('div', { class: 'actions' }, button('+ New job for a ' + lower(d.model), () => openPanel('new-job', { takes: d.model })))),
    ],
  };
};

// ---------------------------------------------------------------- jobs

/// What a step can refer to: the job's parameters, their fields, and earlier results.
function refsAt(job, at) {
  const out = [];
  for (const p of job.params || []) {
    out.push('$' + p.name);
    for (const f of storedFields(p.type)) if (f.type !== 'belongs_to') out.push('$' + p.name + '.' + f.name);
  }
  (job.steps || []).slice(0, at).forEach((s) => { if (s.as) out.push('$' + s.as); });
  return out;
}

const argShown = (arg) => (arg === undefined || arg === null ? '' : typeof arg === 'string' ? arg : JSON.stringify(arg));
function argRead(text, type) {
  const t = text.trim();
  if (t.startsWith('$')) return t;
  if (/^-?\d+(\.\d+)?$/.test(t) && type !== 'text') return Number(t);
  if ((t === 'true' || t === 'false') && type !== 'text') return t === 'true';
  return text;
}

function StepForm(step, job, at, redraw) {
  const fns = functions();
  const fn = fns.find((f) => f.name === step.call);
  const groups = {};
  for (const f of fns) {
    const group = f.kind === 'native' ? 'This app’s own' : f.name.split('.')[0];
    (groups[group] = groups[group] || []).push(f);
  }
  const refs = refsAt(job, at);
  step.args = step.args || [];
  return h('div', { class: 'step-form' },
    field('Call', h('select', { onchange: (e) => { step.call = e.target.value; step.args = []; redraw(); } },
      !fn && h('option', { value: step.call || '', selected: true }, step.call || 'Choose a function…'),
      Object.keys(groups).map((group) => h('optgroup', { label: group }, groups[group].map((f) => h('option', { value: f.name, selected: f.name === step.call }, f.name))))),
    fn ? fn.about : null),
    fn && fn.params.map((p, i) => field(title(p.name) + ' (' + p.type + ')',
      input(argShown(step.args[i]), (v) => { step.args[i] = argRead(v, p.type); }, { list: 'refs', placeholder: 'a value, or $name' }))),
    h('datalist', { id: 'refs' }, refs.map((r) => h('option', { value: r }))),
    refs.length ? h('p', { class: 'hint' }, 'Refer to: ', refs.map((r) => code(r + ' '))) : '',
    fn && fn.returns && field('Keep the result as', input(step.as || '', (v) => { step.as = v.trim(); }, { placeholder: 'a name for later steps (optional)' })),
    field('Only when', input(step.when || '', (v) => { step.when = v.trim(); }, { list: 'refs', placeholder: 'always' }), 'A yes/no result of an earlier step, such as $any_removed.'));
}

function tidyStep(step) {
  const out = { call: step.call };
  if ((step.args || []).length) out.args = step.args.map((a) => (a === undefined ? '' : a));
  if (step.as) out.as = step.as;
  if (step.when) out.when = step.when.startsWith('$') ? step.when : '$' + step.when;
  return out;
}

DRAWERS.job = (d) => {
  const ref = named('job', d.job);
  const j = ref.entry;
  const steps = j.steps || [];
  const starts = startsOf(d.job);
  const redraw = redrawDrawer;
  if (d.step !== undefined && d.step !== null && (!d.draft || d.drafted !== d.step)) {
    d.draft = copy(steps[d.step] || { call: '', args: [] });
    d.drafted = d.step;
  }
  if (!d.set) d.set = { run: j.run === 'sync' ? 'sync' : 'async', timeout: j.timeout || '', retries: j.retries || '', queue: j.queue || '' };
  const write = (entry, done) => saveEntries([[ref, entry]], done);
  const withSteps = (next) => ({ ...copy(j), steps: next });
  const closeStep = () => { d.step = null; d.draft = null; d.drafted = null; };
  const move = (i, by) => { const next = copy(steps); const [x] = next.splice(i, 1); next.splice(i + by, 0, x); write(withSteps(next), closeStep); };

  const stepEditor = () => h('div', { class: 'inline-edit' },
    StepForm(d.draft, j, d.step, redraw),
    h('div', { class: 'actions' },
      button(d.step >= steps.length ? 'Add step' : 'Save step', () => {
        if (!d.draft.call) return showError([{ text: 'Choose the function this step calls.' }]);
        const next = copy(steps);
        next[d.step] = tidyStep(d.draft);
        write(withSteps(next), closeStep);
      }, 'primary'),
      button('Cancel', () => { closeStep(); redraw(); render(); }),
      d.step < steps.length && steps.length > 1 && button('Remove', () => write(withSteps(steps.filter((_, i) => i !== d.step)), closeStep), 'danger')));

  const noParams = !(j.params || []).length;
  if (!d.cadence) d.cadence = '';
  return {
    over: 'Job',
    title: d.job,
    body: [
      sec('Steps', para('Each step calls one function. A later step can use what an earlier one kept.'),
        h('ol', { class: 'list steps' }, steps.map((s, i) => (d.step === i
          ? h('li', { class: 'editing' }, stepEditor())
          : h('li', { class: 'pick-row', onclick: () => { d.step = i; redraw(); render(); } },
            h('span', { class: 'step-line' }, s.as && [h('span', { class: 'ref' }, s.as), ' = '], h('strong', {}, s.call), '(', (s.args || []).map((a, k) => [k ? ', ' : '', argText(a)]), ')', s.when && h('span', { class: 'muted' }, ' if ' + String(s.when).replace(/^\$/, ''))),
            h('span', { class: 'row-actions' },
              h('button', { class: 'x', title: 'Move up', disabled: i === 0, onclick: (e) => { e.stopPropagation(); move(i, -1); } }, '↑'),
              h('button', { class: 'x', title: 'Move down', disabled: i === steps.length - 1, onclick: (e) => { e.stopPropagation(); move(i, 1); } }, '↓')))))),
        d.step !== null && d.step !== undefined && d.step >= steps.length ? stepEditor() : button('+ Step', () => { d.step = steps.length; redraw(); })),
      sec('What starts it',
        h('ul', { class: 'list' },
          starts.hooks.map((s) => h('li', {}, 'when ', h('strong', {}, s.model), ' is ' + s.on,
            h('span', { class: 'row-actions' }, h('button', { class: 'x', title: 'Remove', onclick: () => act(tool('remove', { what: 'hook', names: [s.model, s.on, d.job] })) }, '×')))),
          starts.schedules.map((s) => h('li', {}, h('strong', {}, s.when), s.timezone ? ' (' + s.timezone + ')' : '',
            h('span', { class: 'row-actions' }, h('button', { class: 'x', title: 'Remove', onclick: () => act(tool('remove', { what: 'schedule', names: [d.job, s.when] })) }, '×')))),
          starts.commands.map((c) => h('li', {}, code('php artisan ' + c.signature))),
          !starts.hooks.length && !starts.schedules.length && !starts.commands.length && h('li', { class: 'muted' }, 'Nothing yet.')),
        noParams
          ? [h('div', { class: 'inline' },
            input(d.cadence, (v) => { d.cadence = v; }, { placeholder: 'daily at 02:00', list: 'cadences' }),
            h('datalist', { id: 'cadences' }, ['every 5 minutes', 'hourly', 'daily at 02:00', 'weekly on monday at 08:00', 'monthly on 1 at 00:00'].map((c) => h('option', { value: c }))),
            button('Schedule', () => { if (d.cadence.trim()) act(tool('add_schedule', { cadence: d.cadence.trim(), job: d.job }), () => { d.cadence = ''; }); })),
          S.state.laravel && h('div', { class: 'actions' }, button('Run once now', async () => {
            const ran = await tool('schedule_run', { job: d.job });
            toast(ran.ok ? d.job + ' ran.' : problems(ran).map((p) => p.text).join(' '), ran.ok ? 'ok' : 'bad');
          }))]
          : para('It is given ', (j.params || []).map((p, i) => [i ? ', ' : '', code(p.name + ': ' + p.type)]), '. Start it from that entity’s Triggers frame.')),
      sec('How it runs',
        h('div', { class: 'row2' },
          field('Where', select(d.set.run, [['async', 'On the queue'], ['sync', 'In place']], (v) => { d.set.run = v; })),
          field('Queue', input(d.set.queue, (v) => { d.set.queue = v.trim(); }, { placeholder: 'default' }))),
        h('div', { class: 'row2' },
          field('Stop after (seconds)', input(d.set.timeout, (v) => { d.set.timeout = v.trim(); }, { inputmode: 'numeric' })),
          field('Tries', input(d.set.retries, (v) => { d.set.retries = v.trim(); }, { inputmode: 'numeric' }))),
        h('div', { class: 'actions' }, button('Save', () => {
          const next = copy(j);
          if (d.set.run === 'sync') next.run = 'sync'; else delete next.run;
          for (const key of ['timeout', 'retries']) { if (d.set[key]) next[key] = Number(d.set[key]); else delete next[key]; }
          if (d.set.queue) next.queue = d.set.queue; else delete next.queue;
          const { steps: kept, ...head } = next;
          write({ ...head, steps: kept }, () => { d.set = null; });
        }))),
      sec('Rename or remove',
        h('div', { class: 'inline' },
          input(d.rename !== undefined ? d.rename : d.job, (v) => { d.rename = v.trim(); }),
          button('Rename', () => { const to = d.rename; if (to && to !== d.job) act(tool('rename', { what: 'job', names: [d.job, to] }), () => { d.job = to; d.rename = undefined; }); })),
        h('div', { class: 'actions' },
          button('Remove ' + d.job, () => { if (confirm('Remove ' + d.job + ', with its triggers and schedules?')) act(tool('remove', { what: 'job', names: [d.job] }), () => { S.drawer = null; }); }, 'danger'),
          button('Edit as JSON', () => openPanel('raw', { file: ref.file })))),
    ],
  };
};

DRAWERS['new-job'] = (d) => {
  if (!d.spec) d.spec = { name: '', domain: '', takes: d.takes || '', run: 'async', timeout: '30', step: { call: 'log.info', args: [''] } };
  const spec = d.spec;
  const shape = { params: spec.takes ? [{ name: lower(spec.takes).replace(/ /g, '_'), type: spec.takes }] : [], steps: [] };
  return {
    over: 'New',
    title: 'Job',
    body: [
      h('div', { class: 'row2' },
        field('Name', input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'SendReceipt', autofocus: true }), 'What it does, capitalised.'),
        field('Is given', select(spec.takes, [['', 'Nothing'], ...modelNames().map((m) => [m, 'A ' + lower(m)])], (v) => { spec.takes = v; redrawDrawer(); }), 'A job started by a record takes that record.')),
      h('div', { class: 'row2' },
        field('Runs', select(spec.run, [['async', 'On the queue'], ['sync', 'In place']], (v) => { spec.run = v; })),
        field('Stop after (seconds)', input(spec.timeout, (v) => { spec.timeout = v.trim(); }, { inputmode: 'numeric' }))),
      sec('First step', StepForm(spec.step, shape, 0, redrawDrawer), para('A job does at least one thing. Add the rest once it exists.')),
    ],
    foot: button('Create job', () => {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(spec.name)) return showError([{ text: 'Name the job with a capitalised word, such as SendReceipt.' }]);
      if (!spec.step.call) return showError([{ text: 'Choose the function its first step calls.' }]);
      const entry = { kind: 'job', name: spec.name };
      if (shape.params.length) entry.params = shape.params;
      if (spec.run === 'sync') entry.run = 'sync';
      if (spec.timeout) entry.timeout = Number(spec.timeout);
      entry.steps = [tidyStep(spec.step)];
      act(writeFiles({ ['highlevel/jobs/' + spec.name + '.json']: entry }), () => { S.drawer = { type: 'job', job: spec.name }; });
    }, 'primary'),
  };
};

// ---------------------------------------------------------------- functions

DRAWERS.functions = (d) => {
  const fns = functions();
  const native = fns.filter((f) => f.kind === 'native');
  const written = Object.fromEntries(((S.state.status && S.state.status.native_functions) || []).map((n) => [n.name, n.php]));
  const groups = {};
  for (const f of fns.filter((x) => x.kind !== 'native')) (groups[f.name.split('.')[0]] = groups[f.name.split('.')[0]] || []).push(f);
  if (!d.spec) d.spec = { name: '', params: [], returns: '', uses: [] };
  const spec = d.spec;
  const types = [...VALUE_TYPES, ...modelNames()];
  const signature = (f) => [h('strong', {}, f.name), '(', f.params.map((p, i) => [i ? ', ' : '', p.name, h('span', { class: 'muted' }, ': ' + p.type)]), ')', f.returns && h('span', { class: 'muted' }, ' → ' + f.returns)];
  return {
    over: 'Logic',
    title: 'Functions',
    body: [
      para('A step of a job calls one function. The standard ones are built in; a native one is written by hand, once per language, in ', code('highlevel/native/'), '.'),
      sec('This app’s own',
        h('ul', { class: 'list' }, native.map((f) => h('li', {},
          h('span', { class: 'sig' }, signature(f)),
          tag(written[f.name] === 'written' ? 'written' : 'stub', written[f.name] === 'written' ? 'ok' : 'warn'),
          h('span', { class: 'row-actions' }, h('button', { class: 'x', title: 'Remove', onclick: () => { if (confirm('Remove ' + f.name + '? A body written by hand is kept.')) act(tool('remove', { what: 'native', names: [f.name] })); } }, '×')),
          h('span', { class: 'about' }, code('highlevel/native/' + f.name + '.php'), (f.uses || []).length ? ' · uses ' + f.uses.join(', ') : ''))),
          !native.length && h('li', { class: 'muted' }, 'None yet.')),
        h('details', { class: 'more', open: d.adding, ontoggle: (e) => { d.adding = e.target.open; } }, h('summary', {}, '+ Native function'),
          field('Name', input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'send_receipt' }), 'Lowercase, with underscores.'),
          h('div', { class: 'field-rows' }, spec.params.map((p, i) => h('div', { class: 'field-row narrow' },
            input(p.name, (v) => { p.name = v.trim(); }, { placeholder: 'parameter' }),
            select(p.type, types, (v) => { p.type = v; }),
            h('button', { class: 'x', onclick: () => { spec.params.splice(i, 1); redrawDrawer(); } }, '×'))),
            button('+ Parameter', () => { spec.params.push({ name: '', type: 'text' }); redrawDrawer(); }, 'small')),
          field('Returns', select(spec.returns, [['', 'Nothing'], ...types], (v) => { spec.returns = v; })),
          field('Uses', h('div', { class: 'checks' }, ['http', 'mail', 'storage', 'cache'].map((u) => check(u, spec.uses.includes(u), (v) => { spec.uses = v ? [...spec.uses, u] : spec.uses.filter((x) => x !== u); })))),
          h('div', { class: 'actions' }, button('Declare it', () => {
            const args = { name: spec.name, params: spec.params.filter((p) => p.name).map((p) => p.name + ':' + p.type) };
            if (spec.returns) args.returns = spec.returns;
            if (spec.uses.length) args.uses = spec.uses;
            act(tool('add_native', args), () => { d.spec = null; d.adding = false; });
          }, 'primary')),
          para('Its body starts as a stub. Write it by hand, or ask the agent to.'))),
      sec('Standard', Object.keys(groups).map((g) => h('details', { class: 'more' }, h('summary', {}, g, h('span', { class: 'muted' }, ' · ' + groups[g].length)),
        h('ul', { class: 'list' }, groups[g].map((f) => h('li', {}, h('span', { class: 'sig' }, signature(f)), h('span', { class: 'about' }, f.about, (f.uses || []).length ? ' Needs ' + f.uses + '.' : ''))))))),
    ],
  };
};

// ---------------------------------------------------------------- app

const DRIVERS = [['sqlite', 'SQLite'], ['pgsql', 'PostgreSQL'], ['mysql', 'MySQL'], ['mariadb', 'MariaDB'], ['sqlsrv', 'SQL Server']];
const PRIMITIVES = [
  ['queue', 'Queue', 'Runs jobs in the background.', [['', 'None'], ['database', 'Database'], ['redis', 'Redis'], ['sqs', 'SQS']]],
  ['scheduler', 'Scheduler', 'Runs jobs at set times.', [['', 'None'], ['cron', 'Cron']]],
  ['mail', 'Mail', 'Sends email.', [['', 'None'], ['log', 'Log (for now)'], ['smtp', 'SMTP'], ['ses', 'SES'], ['postmark', 'Postmark'], ['resend', 'Resend']]],
  ['search', 'Search', 'Search boxes over tables.', [['', 'None'], ['database', 'Database'], ['collection', 'Collection'], ['meilisearch', 'Meilisearch']]],
  ['cache', 'Cache', 'Remembers values for a time.', [['', 'None'], ['database', 'Database'], ['redis', 'Redis'], ['file', 'Files']]],
  ['storage', 'Storage', 'Keeps files.', [['', 'None'], ['local', 'Local disk'], ['s3', 'S3']]],
  ['http', 'HTTP', 'Calls other services.', [['', 'None'], ['client', 'Client']]],
];

/// The inputs for the app itself: shared by the wizard and the settings drawer.
function AppForm(a) {
  return [
    h('div', { class: 'row2' },
      field('Name', input(a.name, (v) => { a.name = v.trim(); }, { placeholder: 'shop' }), 'Lowercase, as in a folder name.'),
      field('Time zone', input(a.timezone, (v) => { a.timezone = v.trim(); }, { placeholder: 'UTC', list: 'zones' }), 'Schedules run in it.')),
    h('datalist', { id: 'zones' }, ['UTC', 'Europe/London', 'Europe/Berlin', 'America/New_York', 'America/Los_Angeles', 'Asia/Dubai', 'Asia/Kolkata', 'Asia/Singapore', 'Asia/Tokyo', 'Australia/Sydney'].map((z) => h('option', { value: z }))),
    field('Database', select(a.connections.default, DRIVERS, (v) => { a.connections.default = v; }), 'Where the records live. Its address and password stay in the app’s .env file, never here.'),
  ];
}

function PrimitivesForm(prims) {
  return h('div', { class: 'prims' }, PRIMITIVES.map(([key, label, about, options]) => h('label', { class: 'prim' },
    h('span', {}, h('strong', {}, label), h('span', { class: 'hint' }, about)),
    select(prims[key] || '', options.some(([v]) => v === (prims[key] || '')) ? options : [...options, [prims[key], prims[key]]], (v) => { if (v) prims[key] = v; else delete prims[key]; }))));
}

DRAWERS.app = (d) => {
  const ref = ofKind('app')[0];
  if (!d.draft) {
    d.draft = copy(ref.entry);
    d.draft.connections = d.draft.connections || { default: 'sqlite' };
    d.draft.primitives = d.draft.primitives || {};
    d.draft.apis = d.draft.apis || [];
    d.conn = { name: '', driver: 'pgsql' };
  }
  const a = d.draft;
  const extra = Object.keys(a.connections).filter((k) => k !== 'default');
  return {
    over: 'App',
    title: a.name || 'Settings',
    body: [
      sec('The app', AppForm(a)),
      sec('More databases', para('A second database open at the same time, by name.'),
        h('ul', { class: 'list' }, extra.map((name) => h('li', {}, h('strong', {}, name), h('span', { class: 'muted' }, a.connections[name]),
          h('span', { class: 'row-actions' }, h('button', { class: 'x', onclick: () => { delete a.connections[name]; redrawDrawer(); } }, '×'))))),
        h('div', { class: 'inline' }, input(d.conn.name, (v) => { d.conn.name = v.trim(); }, { placeholder: 'analytics' }), select(d.conn.driver, DRIVERS, (v) => { d.conn.driver = v; }),
          button('Add', () => { if (d.conn.name) { a.connections[d.conn.name] = d.conn.driver; d.conn = { name: '', driver: 'pgsql' }; redrawDrawer(); } }))),
      sec('What it runs on', PrimitivesForm(a.primitives)),
      sec('API', a.apis.map((api) => h('div', { class: 'api-row' },
        h('strong', {}, api.version),
        select(api.auth || 'token', [['token', 'Sign in with a token'], ['none', 'No sign-in']], (v) => { api.auth = v; if (v === 'none') delete api.register; redrawDrawer(); }),
        api.auth !== 'none' && check('Anyone may register', api.register, (v) => { if (v) api.register = true; else delete api.register; }))),
        !a.apis.length && para('No API yet. Putting an entity in the API adds version v1.')),
      sec('', h('div', { class: 'actions' }, button('Edit as JSON', () => openPanel('raw', { file: ref.file })))),
    ],
    foot: button('Save settings', () => saveEntries([[ref, a]], () => { d.draft = null; }), 'primary'),
  };
};

// ---------------------------------------------------------------- review and apply

DRAWERS.review = (d) => {
  const st = S.state;
  const bad = diagnostics();
  const plan = (st.status && st.status.pending) || {};
  const files = plan.files || [];
  const changed = files.filter((f) => f.action !== 'unchanged');
  const destructive = (plan.schema || []).some((s) => s.destructive);
  const breaking = (plan.api || []).some((s) => s.breaking);
  const stubs = ((st.status && st.status.native_functions) || []).filter((n) => n.php !== 'written').map((n) => n.name);
  d.allow = d.allow || {};
  const live = !!st.app;
  // What needs consent first, and no more than a few lines until asked.
  const lines = (items, flag, word) => {
    const sorted = [...items.filter((s) => s[flag]), ...items.filter((s) => !s[flag])];
    const row = (s) => h('li', {}, s.text, s[flag] && tag(word, 'warn'));
    const first = sorted.slice(0, 6);
    const rest = sorted.slice(6);
    return [h('ul', { class: 'list changes' }, first.map(row)),
      rest.length ? h('details', { class: 'more' }, h('summary', {}, 'and ' + rest.length + ' more'), h('ul', { class: 'list changes' }, rest.map(row))) : ''];
  };
  const by = (action) => changed.filter((f) => f.action === action);
  return {
    over: live ? 'Running' : 'Review',
    title: live ? 'Applied as you go' : 'Review and apply',
    body: [
      bad.length ? sec('Problems', para('Nothing is generated until these are fixed.'), Problems(bad.map((x) => ({ text: x.message, at: [x.file, x.at].filter(Boolean).join(' · '), help: x.help })))) : '',
      live && para('The app is running at ', h('a', { href: st.app, target: '_blank', rel: 'noreferrer' }, st.app), '. ', code('highlevel dev'), ' applies each change and migrates the database as you make it.', changed.length ? ' What is listed below is waiting: usually for your consent.' : ''),
      !bad.length && !changed.length && para('Everything is applied: the code matches the entries.'),
      (plan.schema || []).length ? sec('Database', lines(plan.schema, 'destructive', 'loses data')) : '',
      (plan.api || []).length ? sec('API', lines(plan.api, 'breaking', 'breaks clients')) : '',
      changed.length ? sec('Code',
        para([by('create').length && by('create').length + ' new', by('update').length && by('update').length + ' changed', by('delete').length && by('delete').length + ' removed', by('conflict').length && by('conflict').length + ' edited by hand'].filter(Boolean).join(', ') + (changed.length === 1 ? ' file.' : ' files.')),
        h('details', { class: 'more' }, h('summary', {}, 'Show the files'),
          h('ul', { class: 'list files' }, changed.map((f) => h('li', {}, tag(f.action, f.action), code(f.path)))))) : '',
      (destructive || breaking || stubs.length) && !bad.length && changed.length ? sec('Your consent',
        destructive && check('Drop the tables and columns listed, and the data in them', d.allow.allow_destructive, (v) => { d.allow.allow_destructive = v; }),
        breaking && check('Change the API in ways that break existing clients', d.allow.allow_breaking, (v) => { d.allow.allow_breaking = v; }),
        stubs.length ? check('Generate although ' + stubs.join(', ') + (stubs.length === 1 ? ' is' : ' are') + ' still a stub', d.allow.allow_stubs, (v) => { d.allow.allow_stubs = v; }) : '') : '',
      d.result && sec('Done', para(d.result.count + (d.result.count === 1 ? ' file written.' : ' files written.')),
        (d.result.next || []).length ? h('ul', { class: 'list' }, d.result.next.map((n) => h('li', {}, n))) : '',
        d.result.migrated && para(d.result.migrated.ok ? 'The database was migrated.' : 'The migration failed: ' + d.result.migrated.text)),
    ],
    foot: !bad.length && changed.length ? button('Apply', async () => {
      const flags = Object.fromEntries(Object.entries(d.allow).filter(([, v]) => v));
      let result;
      await act(tool('apply', flags).then((r) => { result = r; return r; }), () => {
        d.result = { count: changed.length, next: (result.data && result.data.next) || [], migrated: result.migrated };
        d.allow = {};
      });
    }, 'primary') : null,
  };
};

// ---------------------------------------------------------------- raw entries

DRAWERS.raw = (d) => {
  const names = Object.keys(S.files).sort();
  if (!d.file || !(d.file in S.files)) d.file = names[0];
  if (d.text === undefined || d.of !== d.file) { d.text = (S.state.files[d.file] || '').trimEnd(); d.of = d.file; }
  return {
    over: 'Entry',
    title: d.file.replace(/^highlevel\//, ''),
    body: [
      field('File', select(d.file, names.map((n) => [n, n.replace(/^highlevel\//, '')]), (v) => { d.file = v; redrawDrawer(); })),
      para('The entry as it is stored. Saving checks the whole app with it first; nothing is written if it would not be valid.'),
      h('textarea', { class: 'json', spellcheck: 'false', oninput: (e) => { d.text = e.target.value; } }, d.text),
    ],
    foot: button('Save', () => {
      try { JSON.parse(d.text); } catch (e) { return showError([{ text: 'That is not JSON: ' + e.message }]); }
      act(tool('write', { file: d.file, content: d.text }), () => { d.text = undefined; });
    }, 'primary'),
  };
};
