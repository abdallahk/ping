// The drawers: where a frame of the storyboard is changed. Every change is one
// of the operations the command line has, or a checked write of an entry.
'use strict';

const DRAWERS = {};

const sec = (heading, ...kids) => h('section', { class: 'sec' }, heading && h('h4', {}, heading), kids);
const para = (...kids) => h('p', { class: 'para' }, kids);

const ACCESS = {
  members: { label: t('Signed-in users may do everything'), rules: ['list,show,create,update,delete=authenticated'] },
  readers: { label: t('Anyone may read; signed-in users change'), rules: ['list,show=public', 'create,update,delete=authenticated'] },
  admins: { label: t('Signed-in users read; admins change'), rules: ['list,show=authenticated', 'create,update,delete=role:admin'] },
  open: { label: t('Anyone may do everything'), rules: ['list,show,create,update,delete=public'] },
  none: { label: t('Not in the API'), rules: null },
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
const isFile = (f) => f.type === 'file' || f.type === 'image';
// Stored and shown, but not unique and not passed to logic: formatted text, tags, pairs, files.
const isRich = (f) => ['richtext', 'tags', 'keyvalue', 'file', 'image'].includes(f.type);
/// Whether the app keeps files; a file field needs it.
const storageOn = () => !!((ofKind('app')[0] || { entry: {} }).entry.primitives || {}).storage;
/// The app entry with local storage turned on, written beside a new file field.
function withStorage(files) {
  const app = ofKind('app')[0];
  if (app && !storageOn()) files[app.file] = fileWith(app, { ...app.entry, primitives: { ...(app.entry.primitives || {}), storage: 'local' } });
  return files;
}
const commaList = (v) => (Array.isArray(v) ? v : String(v || '').split(',')).map((x) => String(x).trim()).filter(Boolean);

/// A field as the form writes it again, with what a rename recorded on the
/// one on disk: the name it was applied with, and the values its rows hold
/// until the next apply, those it still has.
function kept(before, next) {
  const out = {};
  for (const [key, value] of Object.entries(next)) {
    out[key] = value;
    if (key === 'name' && before.was) out.was = before.was;
    if (key === 'values' && before.values_was) {
      const still = Object.entries(before.values_was).filter(([now]) => value.includes(now));
      if (still.length) out.values_was = Object.fromEntries(still);
    }
  }
  return out;
}

/// A field as it is written in an entry: only the keys its type takes, in the usual order.
function tidy(f) {
  const out = { name: (f.name || '').trim(), type: f.type };
  if (f.type === 'enum') out.values = f.values || [];
  if (f.type === 'tags' && commaList(f.values).length) out.values = commaList(f.values);
  if (isRelation(f)) out.model = f.model || '';
  if (f.optional && f.type !== 'has_many') out.optional = true;
  if (f.unique && !isRelation(f) && !isRich(f) && f.type !== 'boolean') out.unique = true;
  if (isFile(f) && commaList(f.accept).length) out.accept = commaList(f.accept).map((k) => k.replace(/^\./, '').toLowerCase());
  // Tags count them; a file's `max` is its size in kilobytes and it has no `min`.
  if (isNumber(f) || isText(f) || f.type === 'tags') {
    if (f.min !== undefined && f.min !== '') out.min = Number(f.min);
  }
  if (isNumber(f) || isText(f) || f.type === 'tags' || isFile(f)) {
    if (f.max !== undefined && f.max !== '') out.max = Number(f.max);
  }
  if (f.type === 'tags') {
    if (commaList(f.default).length) out.default = commaList(f.default);
  } else if (f.type === 'keyvalue') {
    // Pairs to start with are written in the entry itself; the form keeps them.
    if (f.default && typeof f.default === 'object' && Object.keys(f.default).length) out.default = f.default;
  } else if (!isRelation(f) && !isFile(f) && f.default !== undefined && f.default !== '') {
    out.default = isNumber(f) ? Number(f.default) : f.type === 'boolean' ? (f.default === true || /^(true|yes|1)$/i.test(String(f.default))) : String(f.default);
  }
  return out;
}

function FieldForm(f, redraw) {
  const others = [...new Set([...modelNames(), 'User'])];
  const relation = isRelation(f);
  const bounded = isNumber(f) || isText(f);
  const note = (text) => h('p', { class: 'hint' }, text);
  return h('div', { class: 'field-form' },
    h('div', { class: 'row2' },
      field(t('Name'), input(f.name, (v) => { f.name = v; }, { placeholder: 'total' })),
      field(t('Type'), select(f.type, TYPES.map((t) => [t, TYPE_WORDS[t]]), (v) => { f.type = v; redraw(); }))),
    f.type === 'enum' && field(t('Values'), input((f.values || []).join(', '), (v) => { f.values = v.split(',').map((x) => x.trim()).filter(Boolean); }, { placeholder: 'draft, paid, shipped' }), t('Separate them with commas.')),
    relation && field(t('Of which model'), select(f.model || '', [['', t('Choose…')], ...others], (v) => { f.model = v; }),
      f.type === 'has_many' ? t('That model needs a “belongs to” field pointing back at this one.') : null),
    bounded && h('div', { class: 'row2' },
      field(isNumber(f) ? t('Smallest') : t('Shortest'), input(f.min, (v) => { f.min = v; }, { inputmode: 'decimal' })),
      field(isNumber(f) ? t('Largest') : t('Longest'), input(f.max, (v) => { f.max = v; }, { inputmode: 'decimal' }))),
    f.type === 'tags' && field(t('Allowed tags'), input(commaList(f.values).join(', '), (v) => { f.values = commaList(v); }, { placeholder: 'new, sale, gift' }),
      t('Separate them with commas. Leave it empty to take any words.')),
    f.type === 'tags' && h('div', { class: 'row2' },
      field(t('Fewest tags'), input(f.min, (v) => { f.min = v; }, { inputmode: 'numeric' })),
      field(t('Most tags'), input(f.max, (v) => { f.max = v; }, { inputmode: 'numeric' }))),
    isFile(f) && h('div', { class: 'row2' },
      field(t('Kinds of file'), input(commaList(f.accept).join(', '), (v) => { f.accept = commaList(v); }, { placeholder: f.type === 'image' ? 'jpg, png, webp' : 'pdf, docx' }),
        f.type === 'image' ? t('Leave it empty for jpg, png, gif, webp and avif.') : t('Extensions, separated by commas. Leave it empty to take any file.')),
      field(t('Largest, in KB'), input(f.max, (v) => { f.max = v; }, { inputmode: 'numeric', placeholder: '10240' }), t('Up to 10 MB unless you say.'))),
    isFile(f) && !storageOn() && note(t('The app has no storage yet. Saving this field keeps files on the local disk; change it under App.')),
    !relation && !isFile(f) && f.type !== 'keyvalue' && field(t('Starts as'), f.type === 'boolean'
      ? select(f.default === undefined ? '' : String(f.default), [['', t('Nothing')], ['true', t('Yes')], ['false', t('No')]], (v) => { f.default = v === '' ? undefined : v; })
      : f.type === 'enum'
        ? select(f.default === undefined ? '' : f.default, [['', t('Nothing')], ...(f.values || [])], (v) => { f.default = v === '' ? undefined : v; })
        : f.type === 'tags'
          ? input(commaList(f.default).join(', '), (v) => { f.default = commaList(v); }, { placeholder: f.values && f.values.length ? commaList(f.values)[0] : '' })
          : input(f.default === undefined ? '' : String(f.default), (v) => { f.default = v; }), f.type === 'tags' ? t('The tags a new record starts with, if any.') : t('The value a new record starts with, if any.')),
    f.type !== 'has_many' && h('div', { class: 'checks' },
      check(t('May be empty'), f.optional, (v) => { f.optional = v; }),
      !relation && !isRich(f) && f.type !== 'boolean' && check(t('No two records alike'), f.unique, (v) => { f.unique = v; })));
}

// ---------------------------------------------------------------- entity

DRAWERS.missing = () => ({ title: t('Nothing here'), body: para(t('That part of the app is gone.')) });

DRAWERS.entity = (d) => {
  const ref = named('model', d.model);
  const m = ref.entry;
  const fs = m.fields || [];
  const ctrls = controllersOf(d.model);
  const exposed = ctrls.length > 0;
  const redraw = redrawDrawer;

  const saveField = () => {
    const next = tidy(d.draft);
    if (!next.name) return showError([{ text: t('Give the field a name.') }]);
    if (d.edit === '+') {
      // The CLI's own `add field`: the field, in the responses and the
      // requests as the two ticks say, and the app's storage for a file.
      const input = { model: d.model, field: JSON.stringify(next), show: exposed && !!d.show, ask: exposed && !!d.ask };
      return act(tool('add_field', input), () => { d.edit = null; d.draft = null; });
    }
    const steps = [];
    if (d.edit !== '+' && next.name !== d.edit) {
      steps.push(() => tool('rename', { what: 'field', names: [d.model, d.edit, next.name] }));
    }
    steps.push(async () => {
      // After a rename the entry on disk has changed: start from it.
      if (steps.length > 1) await reload();
      const now = named('model', d.model);
      const entry = copy(now.entry);
      entry.fields = (entry.fields || []).map((f) => (f.name === next.name ? kept(f, next) : f));
      const files = {};
      files[now.file] = fileWith(now, entry);
      if (isFile(next)) withStorage(files);
      return writeFiles(files);
    });
    return act(sequence(steps), () => { d.edit = null; d.draft = null; });
  };

  // A value of an enum renamed: the operation that renames it everywhere, its records with it.
  const saved = d.edit && d.edit !== '+' ? fs.find((f) => f.name === d.edit) : null;
  const valueRename = () => {
    if (!saved || saved.type !== 'enum' || !(saved.values || []).length) return null;
    // What the select shows, read again when the button is pressed: choosing does not redraw.
    const chosen = () => (saved.values.includes(d.valueFrom) ? d.valueFrom : saved.values[0]);
    return h('div', { class: 'field', 'data-rename-value': '' },
      h('span', { class: 'field-label' }, t('Rename a value')),
      h('div', { class: 'inline' },
        select(chosen(), saved.values, (v) => { d.valueFrom = v; }),
        input(d.valueTo || '', (v) => { d.valueTo = v.trim(); }, { placeholder: 'settled', 'aria-label': t('Its new name') }),
        button(t('Rename value'), () => {
          const from = chosen();
          const to = d.valueTo;
          if (!to || to === from) return;
          act(tool('rename', { what: 'value', names: [d.model, d.edit, from, to] }), () => {
            const now = (named('model', d.model).entry.fields || []).find((f) => f.name === d.edit);
            if (now) d.draft = copy(now);
            d.valueFrom = to;
            d.valueTo = undefined;
          });
        })),
      h('span', { class: 'hint' }, t('The steps, pages and forms that name it follow, and its records hold the new name after the next apply.')));
  };

  const editor = () => h('div', { class: 'inline-edit' },
    FieldForm(d.draft, redraw),
    valueRename(),
    d.edit === '+' && exposed && d.draft.type !== 'has_many' && h('div', { class: 'checks' },
      check(t('Show it in the table'), d.show, (v) => { d.show = v; }),
      check(t('Ask for it in the forms'), d.ask, (v) => { d.ask = v; })),
    h('div', { class: 'actions' },
      button(d.edit === '+' ? t('Add field') : t('Save field'), saveField, 'primary'),
      button(t('Cancel'), () => { d.edit = null; d.draft = null; redraw(); }),
      d.edit !== '+' && button(t('Remove'), () => {
        ask(t('Remove {name}?', { name: d.model + '.' + d.edit }), { yes: t('Remove it'), detail: t('It is taken out of the forms and the table too. Its column and the values in it are dropped at the next apply.') })
          .then((yes) => yes && act(tool('remove', { what: 'field', names: [d.model, d.edit] }), () => { d.edit = null; d.draft = null; }));
      }, 'danger')));

  const textFields = fs.filter((f) => isText(f) || f.type === 'richtext');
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
    over: t('Model'),
    title: d.model,
    body: [
      sec(t('What it is'),
        h('div', { class: 'inline' },
          input(d.meaning !== undefined ? d.meaning : (glossary()[d.model] || ''), (v) => { d.meaning = v; }, { placeholder: t('One or two plain sentences: what {a_model} is.', { a_model: an(d.model) }) }),
          button(t('Save'), () => {
            const text = (d.meaning || '').trim();
            act(text ? tool('add_term', { term: d.model, text }) : tool('remove', { what: 'term', names: [d.model] }), () => { d.meaning = undefined; });
          })),
        para(t('It becomes a comment in the code and a description in the API document.'))),
      sec(t('Fields'),
        h('ul', { class: 'list' }, fs.map((f) => (d.edit === f.name
          ? h('li', { class: 'editing' }, editor())
          : h('li', { class: 'pick-row', onclick: () => { d.edit = f.name; d.draft = copy(f); redraw(); } },
            h('strong', {}, f.name), h('span', { class: 'muted' }, typeText(f)),
            f.optional && tag(t('may be empty')), f.unique && tag(t('unique')), f.default !== undefined && tag('= ' + f.default),
            h('span', { class: 'edit-hint' }, t('Edit')))))),
        d.edit === '+' ? editor() : button(t('+ Field'), () => { d.edit = '+'; d.draft = { name: '', type: 'text' }; d.show = true; d.ask = true; redraw(); }),
        para(t('Every model also has {id}, {created_at} and {updated_at}.', { id: code('id'), created_at: code('created_at'), updated_at: code('updated_at') }))),
      textFields.length ? sec(t('Search'),
        para(t('The table’s search box looks in the fields ticked here.')),
        h('div', { class: 'checks' }, textFields.map((f) => check(f.name, searchable.includes(f.name), (v) => setSearch(f.name, v))))) : '',
      sec(t('Rename or remove'),
        h('div', { class: 'inline' },
          input(d.rename !== undefined ? d.rename : d.model, (v) => { d.rename = v.trim(); }),
          button(t('Rename'), () => {
            const to = d.rename;
            if (!to || to === d.model) return;
            act(tool('rename', { what: 'model', names: [d.model, to] }), () => { d.model = to; d.rename = undefined; });
          })),
        para(t('A renamed model keeps its records: its table is renamed at the next apply.')),
        h('div', { class: 'actions' },
          button(t('Remove {model}', { model: d.model }), () => {
            ask(t('Remove {model}, with its policy, its resource and requests, and its hooks?', { model: d.model }), { yes: t('Remove {model}', { model: d.model }), detail: t('Its records are dropped at the next apply.') })
              .then((yes) => yes && act(tool('remove', { what: 'model', names: [d.model] }), () => { S.drawer = null; }));
          }, 'danger'),
          button(t('Edit as JSON'), () => openPanel('raw', { file: ref.file })))),
    ],
  };
};

/// The rows of fields a new entity starts with: used by the wizard too.
function FieldRows(fields, redraw, entityNames) {
  const others = [...new Set([...entityNames, 'User'])];
  return h('div', { class: 'field-rows' },
    fields.map((f, i) => h('div', { class: 'field-row' },
      input(f.name, (v) => { f.name = v; }, { placeholder: t('field name'), 'aria-label': t('Field name') }),
      select(f.type, TYPES.map((t) => [t, TYPE_WORDS[t]]), (v) => { f.type = v; redraw(); }, { 'aria-label': t('Type') }),
      f.type === 'enum'
        ? input((f.values || []).join(', '), (v) => { f.values = v.split(',').map((x) => x.trim()).filter(Boolean); }, { placeholder: 'draft, paid, shipped', 'aria-label': t('Values') })
        : f.type === 'tags'
          ? input(commaList(f.values).join(', '), (v) => { f.values = commaList(v); }, { placeholder: t('any words, or: new, sale'), 'aria-label': t('Allowed tags') })
          : isRelation(f)
          ? select(f.model || '', [['', t('which model…')], ...others], (v) => { f.model = v; }, { 'aria-label': t('Model') })
          : h('span', { class: 'spacer' }),
      f.type !== 'has_many' ? check(t('may be empty'), f.optional, (v) => { f.optional = v; }) : h('span', { class: 'spacer' }),
      h('button', { class: 'x', title: t('Remove this field'), onclick: () => { fields.splice(i, 1); redraw(); } }, '×'))),
    button(t('+ Field'), () => { fields.push({ name: '', type: 'text' }); redraw(); }, 'small'));
}

/// Create models with their policies and their resources in the API.
function createEntities(specs, api) {
  const files = {};
  for (const spec of specs) {
    const entry = { kind: 'model', name: spec.name };
    if (spec.domain) entry.domain = spec.domain;
    entry.fields = spec.fields.filter((f) => (f.name || '').trim()).map(tidy);
    files[modelPath(spec.name, spec.domain)] = entry;
    if (entry.fields.some(isFile)) withStorage(files);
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
    over: t('New'),
    title: t('Model'),
    body: [
      h('div', { class: 'row2' },
        field(t('Name'), input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'Order', autofocus: true }), t('One thing, capitalised: Order, Customer.')),
        field(t('Domain'), [input(spec.domain, (v) => { spec.domain = v.trim(); }, { placeholder: t('none'), list: 'domains' }), h('datalist', { id: 'domains' }, domains.map((x) => h('option', { value: x })))], t('Optional. Groups the code: Sales.'))),
      sec(t('Fields'), FieldRows(spec.fields, redrawDrawer, modelNames())),
      sec(t('Who may use it'), select(spec.access, accessChoices(signsIn()), (v) => { spec.access = v; }),
        para(t('This writes its policy, and its resource in the API: the table and the forms are drawn from it. Each part can be changed afterwards.'))),
    ],
    foot: button(t('Create model'), () => {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(spec.name)) return showError([{ text: t('Name the model with a capitalised word, such as Order.') }]);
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
    para(t('{model} is not in the API: it has no resource, so no table and no forms yet.', { model: d.model })),
    !policy && field(t('Who may use it'), select(d.access, accessChoices(signsIn()).filter(([k]) => k !== 'none'), (v) => { d.access = v; })),
    h('div', { class: 'actions' }, button(t('Add its resource'), () => {
      const steps = [];
      if (!policy) steps.push(() => tool('add_policy', { model: d.model, rules: ACCESS[d.access].rules }));
      const allowed = policy ? OPS.filter((op) => ((policy.entry.rules || {})[op] || []).length) : OPS;
      steps.push(() => tool('add_resource', { model: d.model, api: apis[0] || 'v1', only: allowed }));
      act(sequence(steps));
    }, 'primary')),
    para(policy ? t('Only the operations its policy allows are put in the API. Change them under Policy.') : t('Its policy is written first.')),
    para(t('The same as {command}: a controller, a request for each form and a resource for the table.', { command: code('highlevel add resource ' + d.model) })),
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
        h('button', { class: 'x', title: t('Move up'), disabled: i === 0, onclick: () => move(i, -1) }, '↑'),
        h('button', { class: 'x', title: t('Move down'), disabled: i === items.length - 1, onclick: () => move(i, 1) }, '↓'),
        h('button', { class: 'x', title: t('Remove'), onclick: () => onchange(items.filter((_, j) => j !== i)) }, '×'))))),
    left.length ? select('', [['', label], ...left], (v) => { if (v) onchange([...items, v]); }) : '');
}

DRAWERS.table = (d) => {
  const ctrl = controllersOf(d.model)[0];
  if (!ctrl) return { over: d.model, title: t('Table'), body: Expose(d) };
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
    title: t('Table'),
    body: [
      sec(t('Columns'), para(t('What a record shows, in this order. {example} reaches into a related record.', { example: code('customer.name') })),
        res ? Ordered(res.entry.fields || [], columns, (next) => saveEntries([[res, { ...res.entry, fields: next }]]), t('Add a column…')) : para(t('Its resource entry is missing.')),
        res && para(t('The fields of {name}.', { name: code(c.resource) }))),
      sec(t('Filters'), para(t('Fields a list can be narrowed by.')),
        h('div', { class: 'checks' }, stored.map((f) => check(f.name, (c.filters || []).includes(f.name), (v) => toggle('filters', f.name, v))))),
      sec(t('Sorting'), para(t('Fields a list can be ordered by.')),
        h('div', { class: 'checks' }, ['id', ...stored.filter((f) => f.type !== 'belongs_to').map((f) => f.name), 'created_at', 'updated_at'].map((name) => check(name, (c.sorts || []).includes(name), (v) => toggle('sorts', name, v))))),
      sec(t('Operations'),
        h('div', { class: 'checks' }, OPS.map((op) => check(op, (c.operations || []).includes(op), (v) => setOperation(ctrl, op, v)))),
        para(t('Each one needs a rule in the policy.'))),
      sec(t('API'), para(t('Version {version}.', { version: code(c.api) }), ' ', t.n(routes().filter((r) => r.model === d.model && r.api === c.api).length, '{n} endpoints.', '{n} endpoints.')),
        h('div', { class: 'actions' },
          button(t('Take out of the API'), () => {
            ask(t('Take {model} out of API {api}?', { model: d.model, api: c.api }), { yes: t('Take it out'), detail: t('Its controller, resource and requests go, and with them its table and forms; the model and its records stay.') })
              .then((yes) => yes && act(tool('remove', { what: 'resource', names: [d.model], api: c.api })));
          }, 'danger'),
          button(t('Edit as JSON'), () => openPanel('raw', { file: ctrl.file })))),
    ],
  };
};

DRAWERS.form = (d) => {
  const ctrl = controllersOf(d.model)[0];
  const heading = d.op === 'create' ? t('New form') : t('Edit form');
  if (!ctrl) return { over: d.model, title: heading, body: Expose(d) };
  const c = ctrl.entry;
  if (!(c.operations || []).includes(d.op)) {
    return {
      over: d.model, title: heading,
      body: [para(d.op === 'create' ? t('Records are not created through the API, so there is no form.') : t('Records are not changed through the API, so there is no form.')),
        h('div', { class: 'actions' }, button(d.op === 'create' ? t('Allow creating') : t('Allow changing'), () => setOperation(ctrl, d.op, true), 'primary')),
        para(t('It needs a rule for “{operation}” in the policy.', { operation: d.op }))],
    };
  }
  const req = named('request', (c.requests || {})[d.op]);
  const wanted = (req && req.entry.fields) || [];
  const stored = storedFields(d.model);
  return {
    over: d.model,
    title: heading,
    body: [
      sec(t('Inputs'), para(d.op === 'create' ? t('What is asked for when a record is created.') : t('What may be changed afterwards.')),
        req ? Ordered(wanted, stored.map((f) => f.name), (next) => saveEntries([[req, { ...req.entry, fields: next }]]), t('Add an input…')) : para(t('Its request entry is missing.')),
        req && para(t('The fields of {name}.', { name: code(req.entry.name) })),
        para(t('Each input is checked by its field’s type and rules: a required field must be given, an email must be one, a number stays in its bounds.'))),
      sec('', h('div', { class: 'actions' },
        button(t('Remove this form'), () => setOperation(ctrl, d.op, false), 'danger'),
        req && button(t('Edit as JSON'), () => openPanel('raw', { file: req.file })))),
    ],
  };
};

// ---------------------------------------------------------------- access

DRAWERS.access = (d) => {
  const policy = policyOf(d.model);
  const owners = fieldsOf(d.model).filter((f) => f.type === 'belongs_to' && f.model === 'User').map((f) => f.name);
  if (!policy) {
    return {
      over: d.model, title: t('Policy'),
      body: [para(t('{model} has no policy, so nobody may use it through the API. Start from one of these:', { model: d.model })),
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
    const kinds = [['', t('Allow…')], ['public', t('anyone')], ['authenticated', t('signed-in users')], ['role', t('a role…')]];
    if (owners.length && op !== 'list' && op !== 'create') kinds.push(['owner', t('its owner…')]);
    return h('span', { class: 'adder' },
      select(a.kind, kinds, (v) => {
        a.kind = v;
        if (v === 'public' || v === 'authenticated') { d.add[op] = null; if (!have.includes(v)) save(op, [...have, v]); else redrawDrawer(); } else redrawDrawer();
      }),
      a.kind === 'role' && [input(a.value, (v) => { a.value = v.trim(); }, { placeholder: 'admin' }), button(t('Add'), () => { if (a.value) { d.add[op] = null; save(op, [...have, 'role:' + a.value]); } }, 'small')],
      a.kind === 'owner' && [select(a.value || owners[0], owners, (v) => { a.value = v; }), button(t('Add'), () => { const who = 'owner:' + (a.value || owners[0]); d.add[op] = null; save(op, [...have, who]); }, 'small')]);
  };
  return {
    over: d.model,
    title: t('Policy'),
    body: [
      para(t('Who may do what. Any one of those listed is enough; an operation with nobody listed is closed to everyone.')),
      h('table', { class: 'access-edit' }, h('tbody', {}, OPS.map((op) => h('tr', {},
        h('th', {}, op),
        h('td', {},
          (rules[op] || []).map((who) => h('span', { class: 'who who-' + who.split(':')[0] }, whoText(who),
            h('button', { class: 'x', title: t('Remove'), onclick: () => save(op, rules[op].filter((w) => w !== who)) }, '×'))),
          !(rules[op] || []).length && h('span', { class: 'who none' }, t('no one')),
          adder(op)))))),
      !owners.length && para(t('To allow “its owner”, give {model} a “belongs to” field of User.', { model: d.model })),
      sec('', h('div', { class: 'actions' }, button(t('Edit as JSON'), () => openPanel('raw', { file: policy.file })))),
    ],
  };
};

// ---------------------------------------------------------------- hooks

DRAWERS.triggers = (d) => {
  const hooks = hooksOf(d.model);
  const fitting = jobs().filter((j) => (j.entry.params || []).length === 1 && j.entry.params[0].type === d.model).map((j) => j.entry.name);
  if (!d.on) d.on = 'created';
  if (!d.pick || !fitting.includes(d.pick)) d.pick = fitting[0] || '';
  return {
    over: d.model,
    title: t('Hooks'),
    body: [
      para(t('Jobs that start when {a_model} is created, updated or deleted: each hook is an event and a listener.', { a_model: an(d.model) })),
      h('ul', { class: 'list' }, hooks.map((hook) => h('li', {},
        h('span', {}, [moment(hook.on, 'when'), ' → ']), h('strong', {}, hook.job),
        h('span', { class: 'row-actions' },
          h('button', { class: 'x', title: t('Open the job'), onclick: () => openPanel('job', { job: hook.job }) }, '↗'),
          h('button', { class: 'x', title: t('Remove'), onclick: () => act(tool('remove', { what: 'hook', names: [d.model, hook.on, hook.job] })) }, '×')))),
        !hooks.length && h('li', { class: 'muted' }, t('None.'))),
      sec(t('Add a hook'),
        fitting.length
          ? h('div', { class: 'inline' },
            select(d.on, ['created', 'updated', 'deleted'].map((x) => [x, moment(x, 'when')]), (v) => { d.on = v; }),
            select(d.pick, fitting, (v) => { d.pick = v; }),
            button(t('Add'), () => act(tool('add_hook', { model: d.model, on: d.on, job: d.pick })), 'primary'))
          : para(t('No job takes {a_model} yet. A job started this way is given the record as its one parameter.', { a_model: an(d.model) })),
        h('div', { class: 'actions' }, button(t('+ New job for {a_model}', { a_model: an(d.model) }), () => openPanel('new-job', { takes: d.model })))),
    ],
  };
};

// ---------------------------------------------------------------- functions

DRAWERS.functions = (d) => {
  const fns = functions();
  const native = fns.filter((f) => f.kind === 'native');
  const written = Object.fromEntries(((S.state.status && S.state.status.native_functions) || []).map((n) => [n.name, n.php]));
  const groups = {};
  for (const f of fns.filter((x) => x.kind === 'standard')) (groups[f.name.split('.')[0]] = groups[f.name.split('.')[0]] || []).push(f);
  if (!d.spec) d.spec = { name: '', params: [], returns: '', uses: [] };
  const spec = d.spec;
  const types = [...VALUE_TYPES, ...modelNames()];
  const signature = (f) => [h('strong', {}, f.name), '(', f.params.map((p, i) => [i ? ', ' : '', p.name, h('span', { class: 'muted' }, ': ' + p.type)]), ')', f.returns && h('span', { class: 'muted' }, ' → ' + f.returns)];
  return {
    over: t('Logic'),
    title: t('Functions'),
    body: [
      para(t('A step can call a function. The standard ones are built in; a native one is written by hand, once per language, in {folder}. An action is called the same way.', { folder: code('highlevel/native/') })),
      sec(t('This app’s own'),
        h('ul', { class: 'list' }, native.map((f) => h('li', {},
          h('span', { class: 'sig' }, signature(f)),
          tag(written[f.name] === 'written' ? t('written') : t('stub'), written[f.name] === 'written' ? 'ok' : 'warn'),
          h('span', { class: 'row-actions' }, h('button', { class: 'x', title: t('Remove'), onclick: () => ask(t('Remove {name}?', { name: f.name }), { yes: t('Remove it'), detail: t('A body written by hand is kept.') }).then((yes) => yes && act(tool('remove', { what: 'native', names: [f.name] }))) }, '×')),
          h('span', { class: 'about' }, code(nativeFile(f.name)), (f.uses || []).length ? ' · ' + t('uses {services}', { services: t.join(f.uses) }) : ''))),
          !native.length && h('li', { class: 'muted' }, t('None yet.'))),
        h('details', { class: 'more', open: d.adding, ontoggle: (e) => { d.adding = e.target.open; } }, h('summary', {}, t('+ Native function')),
          field(t('Name'), input(spec.name, (v) => { spec.name = v.trim(); }, { placeholder: 'send_receipt' }), t('Lowercase, with underscores.')),
          h('div', { class: 'field-rows' }, spec.params.map((p, i) => h('div', { class: 'field-row narrow' },
            input(p.name, (v) => { p.name = v.trim(); }, { placeholder: t('parameter') }),
            select(p.type, types, (v) => { p.type = v; }),
            h('button', { class: 'x', onclick: () => { spec.params.splice(i, 1); redrawDrawer(); } }, '×'))),
            button(t('+ Parameter'), () => { spec.params.push({ name: '', type: 'text' }); redrawDrawer(); }, 'small')),
          field(t('Returns'), select(spec.returns, [['', t('Nothing')], ...types], (v) => { spec.returns = v; })),
          field(t('Uses'), h('div', { class: 'checks' }, ['http', 'mail', 'storage', 'cache'].map((u) => check(u, spec.uses.includes(u), (v) => { spec.uses = v ? [...spec.uses, u] : spec.uses.filter((x) => x !== u); })))),
          h('div', { class: 'actions' }, button(t('Declare it'), () => {
            const args = { name: spec.name, params: spec.params.filter((p) => p.name).map((p) => p.name + ':' + p.type) };
            if (spec.returns) args.returns = spec.returns;
            if (spec.uses.length) args.uses = spec.uses;
            act(tool('add_native', args), () => { d.spec = null; d.adding = false; });
          }, 'primary')),
          para(t('Its body starts as a stub. Write it by hand, or ask the agent to.')))),
      sec(t('Standard'), Object.keys(groups).map((g) => h('details', { class: 'more' }, h('summary', {}, g, h('span', { class: 'muted' }, ' · ' + groups[g].length)),
        h('ul', { class: 'list' }, groups[g].map((f) => h('li', {}, h('span', { class: 'sig' }, signature(f)), h('span', { class: 'about' }, f.about, (f.uses || []).length ? ' ' + t('Needs {services}.', { services: String(f.uses) }) : ''))))))),
    ],
  };
};

// ---------------------------------------------------------------- app

const DRIVERS = [['sqlite', 'SQLite'], ['pgsql', 'PostgreSQL'], ['mysql', 'MySQL'], ['mariadb', 'MariaDB'], ['sqlsrv', 'SQL Server']];
const PRIMITIVES = [
  ['queue', t('Queue'), t('Runs jobs in the background.'), [['', t('None')], ['database', t('Database')], ['redis', 'Redis'], ['sqs', 'SQS']]],
  ['scheduler', t('Scheduler'), t('Runs jobs at set times.'), [['', t('None')], ['cron', 'Cron']]],
  ['mail', t('Mail'), t('Sends email.'), [['', t('None')], ['log', t('Log (for now)')], ['smtp', 'SMTP'], ['ses', 'SES'], ['postmark', 'Postmark'], ['resend', 'Resend']]],
  ['search', t('Search'), t('Search boxes over tables.'), [['', t('None')], ['database', t('Database')], ['collection', t('Collection')], ['meilisearch', 'Meilisearch']]],
  ['cache', t('Cache'), t('Remembers values for a time.'), [['', t('None')], ['database', t('Database')], ['redis', 'Redis'], ['file', t('Files')]]],
  ['storage', t('Storage'), t('Keeps files.'), [['', t('None')], ['local', t('Local disk')], ['s3', 'S3']]],
  ['http', 'HTTP', t('Calls other services.'), [['', t('None')], ['client', t('Client')]]],
];

/// The inputs for the app itself: shared by the wizard and the settings drawer.
function AppForm(a) {
  return [
    h('div', { class: 'row2' },
      field(t('Name'), input(a.name, (v) => { a.name = v.trim(); }, { placeholder: 'shop' }), t('Lowercase, as in a folder name.')),
      field(t('Time zone'), input(a.timezone, (v) => { a.timezone = v.trim(); }, { placeholder: 'UTC', list: 'zones' }), t('Schedules run in it.'))),
    h('datalist', { id: 'zones' }, ['UTC', 'Europe/London', 'Europe/Berlin', 'America/New_York', 'America/Los_Angeles', 'Asia/Dubai', 'Asia/Kolkata', 'Asia/Singapore', 'Asia/Tokyo', 'Australia/Sydney'].map((z) => h('option', { value: z }))),
    field(t('Database'), select(a.connections.default, DRIVERS, (v) => { a.connections.default = v; }), t('Where the records live. Its address and password stay in the app’s .env file, never here.')),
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
    over: t('App'),
    title: a.name || t('Settings'),
    body: [
      sec(t('The app'), AppForm(a)),
      sec(t('More databases'), para(t('A second database open at the same time, by name.')),
        h('ul', { class: 'list' }, extra.map((name) => h('li', {}, h('strong', {}, name), h('span', { class: 'muted' }, a.connections[name]),
          h('span', { class: 'row-actions' }, h('button', { class: 'x', onclick: () => { delete a.connections[name]; redrawDrawer(); } }, '×'))))),
        h('div', { class: 'inline' }, input(d.conn.name, (v) => { d.conn.name = v.trim(); }, { placeholder: 'analytics' }), select(d.conn.driver, DRIVERS, (v) => { d.conn.driver = v; }),
          button(t('Add'), () => { if (d.conn.name) { a.connections[d.conn.name] = d.conn.driver; d.conn = { name: '', driver: 'pgsql' }; redrawDrawer(); } }))),
      sec(t('Services'), para(t('Its queue, scheduler, mail, search, cache, storage and HTTP client: {key} in {file}.', { key: code('primitives'), file: code('app.json') })), PrimitivesForm(a.primitives)),
      sec(t('API'), a.apis.map((api) => h('div', { class: 'api-row' },
        h('strong', {}, api.version),
        select(api.auth || 'token', [['token', t('Sign in with a token')], ['none', t('No sign-in')]], (v) => { api.auth = v; if (v === 'none') delete api.register; redrawDrawer(); }),
        api.auth !== 'none' && check(t('Anyone may register'), api.register, (v) => { if (v) api.register = true; else delete api.register; }))),
        !a.apis.length && para(t('No API yet. Adding a resource adds version v1.'))),
      sec('', h('div', { class: 'actions' }, button(t('Edit as JSON'), () => openPanel('raw', { file: ref.file })))),
    ],
    foot: button(t('Save settings'), () => saveEntries([[ref, a]], () => { d.draft = null; }), 'primary'),
  };
};

// ---------------------------------------------------------------- review and apply

DRAWERS.review = (d) => {
  const st = S.state;
  const bad = diagnostics();
  const stuck = unplanned();
  const plan = (st.status && st.status.pending) || {};
  // Only a plan that was made can say that nothing is left to apply.
  const made = !!plan.summary && !stuck.length;
  const files = plan.files || [];
  const changed = files.filter((f) => f.action !== 'unchanged');
  // The app's own files that apply edits in place, beside what it generates.
  const own = plan.own_files || [];
  // A consent `dev` gives each apply is not asked for again here.
  const allowed = devAllows();
  const destructive = (plan.schema || []).some((s) => s.destructive) && !allowed.includes('allow_destructive');
  const breaking = (plan.api || []).some((s) => s.breaking) && !allowed.includes('allow_breaking');
  const stubs = allowed.includes('allow_stubs') ? [] : stubbed();
  d.allow = d.allow || {};
  d.diffs = d.diffs || {};
  const live = !!st.app;
  const blocked = blockedNow();
  const applying = live && !!(st.dev && st.dev.applying);
  const unmigrated = migrationFailed();
  // A first apply writes into the app around the entries, and is refused
  // where there is none, unless told to write the code here all the same.
  const noApp = !madeHere() && !((st.status && st.status.generated_files) || 0);
  const l = LANGS[appLang()] || LANGS.php;
  // What needs consent first, and no more than a few lines until asked.
  const lines = (items, flag, word) => {
    const sorted = [...items.filter((s) => s[flag]), ...items.filter((s) => !s[flag])];
    const row = (s) => h('li', {}, s.text, s[flag] && tag(word, 'warn'));
    const first = sorted.slice(0, 6);
    const rest = sorted.slice(6);
    return [h('ul', { class: 'list changes' }, first.map(row)),
      rest.length ? h('details', { class: 'more' }, h('summary', {}, t.n(rest.length, 'and {n} more', 'and {n} more')), h('ul', { class: 'list changes' }, rest.map(row))) : ''];
  };
  const by = (action) => changed.filter((f) => f.action === action);
  // The consents ticked here, given with every apply made from here.
  const ticked = () => Object.fromEntries(Object.entries(d.allow).filter(([, v]) => v));
  const applyNow = (more) => {
    let result;
    return act(tool('apply', { ...ticked(), ...(more || {}) }).then((r) => { result = r; return r; }), () => {
      d.result = { count: changed.length, next: (result.data && result.data.next) || [], migrated: result.migrated };
      d.allow = {};
      d.diffs = {};
    });
  };
  return {
    over: live ? t('Running') : t('Review'),
    title: live ? (blocked ? t('Not applied') : unmigrated ? t('Not migrated') : t('Applied as you go')) : t('Review and apply'),
    body: [
      bad.length ? sec(t('Problems'), para(t('Nothing is generated until these are fixed.')), Problems(blockers())) : '',
      stuck.length ? sec(t('The plan cannot be made'), para(t('Nothing can be applied until this is fixed.')), Problems(blockers())) : '',
      live && para(t('The app is running at {address}. {command} applies each change and migrates the database as you make it.', { address: h('a', { href: st.app, target: '_blank', rel: 'noreferrer' }, st.app), command: code('highlevel dev') }),
        blocked ? '' : applying ? ' ' + t('A change is being applied now.') : changed.length ? ' ' + t('What is listed below is not applied yet: Apply applies it.') : ''),
      blocked ? Blocked(blocked, { live, applyNow, d }) : '',
      unmigrated ? MigrationFailed(unmigrated) : '',
      // Not while the database is behind the code: the section above says so.
      made && !bad.length && !changed.length && !unmigrated && (madeHere()
        ? para(t('Everything is applied: the code matches the entries.'))
        // Written with no app to run it: what makes the app, and no steps for an app that is not there.
        : [para(t('Everything is applied: the code matches the entries. There is no app here to run it yet: make it around them, in this folder.')),
          h('details', { class: 'more', open: S.make.running || S.make.lines.length > 0 }, h('summary', {}, t('Make the app')), MakeApp(appLang(), !!st.ui))]),
      noApp && !bad.length && changed.length ? sec(t('No app here yet'),
        h('p', { class: 'notice' }, t('{not_an_app} so apply refuses to write the code here: it would have nothing to run in. Make the app around the entries first, or tick below to write the code here all the same.', { not_an_app: h('strong', {}, t('This folder is not a {framework} app yet,', { framework: l.framework })) })),
        h('details', { class: 'more', open: S.make.running || S.make.lines.length > 0 }, h('summary', {}, t('Make the app')), MakeApp(appLang(), !!st.ui))) : '',
      (plan.schema || []).length ? sec(t('Database'), lines(plan.schema, 'destructive', t('loses data'))) : '',
      (plan.api || []).length ? sec(t('API'), lines(plan.api, 'breaking', t('breaks clients'))) : '',
      changed.length ? sec(t('Code'),
        para(t.n(changed.length, '{counts} file.', '{counts} files.', { counts: t.join([by('create').length && t.n(by('create').length, '{n} new', '{n} new'), by('update').length && t.n(by('update').length, '{n} changed', '{n} changed'), by('delete').length && t.n(by('delete').length, '{n} removed', '{n} removed'), by('conflict').length && t.n(by('conflict').length, '{n} edited by hand', '{n} edited by hand')].filter(Boolean)) })),
        h('details', { class: 'more' }, h('summary', {}, t('Show the files')),
          h('ul', { class: 'list files' }, changed.map((f) => h('li', {}, tag(f.action, f.action), code(f.path)))))) : '',
      own.length ? sec(t('Files of yours'),
        para(t.n(own.length, 'Apply also edits this file of yours in place, a few lines each.', 'Apply also edits these {n} files of yours in place, a few lines each.')),
        h('details', { class: 'more' }, h('summary', {}, t('Show what it changes')),
          h('ul', { class: 'list files' }, own.map((f) => h('li', {}, tag(t('edit'), 'update'), code(f.path), h('span', { class: 'muted' }, f.why.join('; '))))))) : '',
      (destructive || breaking || stubs.length || noApp) && !bad.length && !stuck.length && changed.length ? sec(t('Your consent'),
        noApp && check(t('Write the code here all the same, with no app to run it'), d.allow.no_app, (v) => { d.allow.no_app = v; }),
        noApp && h('p', { class: 'hint consent-cost' }, t('{command} still makes the app around the code later, but only while its files are left as Highlevel wrote them.', { command: code('highlevel new') })),
        destructive && check(t('Drop the tables and columns listed, and the data in them'), d.allow.allow_destructive, (v) => { d.allow.allow_destructive = v; }),
        breaking && check(t('Change the API in ways that break existing clients'), d.allow.allow_breaking, (v) => { d.allow.allow_breaking = v; }),
        stubs.length ? check(t.n(stubs.length, 'Generate although {names} is still a stub', 'Generate although {names} are still a stub', { names: t.join(stubs) }), d.allow.allow_stubs, (v) => { d.allow.allow_stubs = v; }) : '') : '',
      d.result && sec(t('Done'), para(t.n(d.result.count, '{n} file written.', '{n} files written.')),
        (d.result.next || []).length && madeHere() ? h('ul', { class: 'list' }, d.result.next.map((n) => h('li', {}, n))) : '',
        // A migration that failed is shown above, with the ways on, until one succeeds.
        d.result.migrated && d.result.migrated.ok && para(t('The database was migrated.'))),
    ],
    foot: !bad.length && !stuck.length && changed.length ? button(blocked && blocked.last ? t('Apply again') : t('Apply'), () => applyNow(), 'primary') : null,
  };
};

/// Why the changes are not applied, as `apply` said it or would, and each
/// way on that its refusal names: see the difference, move the change,
/// eject the file, overwrite it, or give the consent asked for.
function Blocked(blocked, { live, applyNow, d }) {
  const { why, last } = blocked;
  const ways = [];
  for (const w of why) {
    if (w.kind === 'edited' || w.kind === 'other') {
      ways.push(h('li', {}, h('strong', {}, w.text),
        h('ul', { class: 'list ways' }, w.files.slice(0, 8).map((f) => h('li', {},
          h('div', { class: 'way-file' }, code(f.path),
            h('span', { class: 'actions' },
              w.kind === 'edited' && button(d.diffs[f.path] ? t('Hide the difference') : t('Show the difference'), async () => {
                if (d.diffs[f.path]) { delete d.diffs[f.path]; redrawDrawer(); return; }
                const r = await tool('diff', { file: f.path });
                d.diffs[f.path] = r.ok && r.data ? r.data : { error: problems(r)[0].text };
                redrawDrawer();
              }, 'small', { title: 'highlevel diff ' + f.path }),
              button(t('Eject it'), async () => {
                // A generated base under a class of yours is ejected only when asked for by name.
                const base = f.yours ? ' ' + t('It is the generated base that keeps {name} in step with the entries; ejected, it stops following them.', { name: f.yours }) : '';
                if (!await ask(t('Eject {file}?', { file: f.path }), { yes: t('Eject it'), detail: t('Highlevel stops writing it: it stays as it is, with the change, and keeping it in step with the entries is yours from now on.') + base })) return;
                // Under `dev` the apply follows at once, as it would have.
                act(tool('eject', f.yours ? { target: f.path, base: true } : { target: f.path }).then((r) => (r.ok && live ? tool('apply', d.allow) : r)), () => { d.diffs = {}; });
              }, 'small', { title: 'highlevel eject ' + f.path + (f.yours ? ' --base' : '') }))),
          w.kind === 'edited'
            ? h('span', { class: 'hint' }, f.yours ? t('Or move the change into {class_name}, the class of yours over it, where Highlevel does not write, and apply again.', { class_name: code(f.yours) }) : t('Or move the change into the entries or a native function, where Highlevel does not write, and apply again.'))
            : h('span', { class: 'hint' }, f.note || ''),
          d.diffs[f.path] ? Diff(d.diffs[f.path]) : ''))),
        h('div', { class: 'actions' }, button(t.n(w.files.length, 'Overwrite it', 'Overwrite them'), async () => {
          const question = w.files.length === 1 ? t('Overwrite {file} with what Highlevel writes?', { file: w.files[0].path }) : t.n(w.files.length, 'Overwrite {n} file with what Highlevel writes?', 'Overwrite {n} files with what Highlevel writes?');
          if (!await ask(question, { yes: t.n(w.files.length, 'Overwrite it', 'Overwrite them'), detail: t('The changes made by hand are lost.') })) return;
          applyNow({ force: true });
        }, 'small danger', { title: 'highlevel apply --force' }), h('span', { class: 'hint' }, t('with what Highlevel writes, as {command} does.', { command: code('highlevel apply --force') })))));
    } else {
      const tick = last
        ? { destructive: t('Tick “Drop the tables and columns listed…” below, then Apply again.'), breaking: t('Tick “Change the API in ways that break existing clients…” below, then Apply again.'), stubs: t('Tick “Generate although…” below, then Apply again.') }[w.kind]
        : { destructive: t('Tick “Drop the tables and columns listed…” below, then Apply.'), breaking: t('Tick “Change the API in ways that break existing clients…” below, then Apply.'), stubs: t('Tick “Generate although…” below, then Apply.') }[w.kind];
      ways.push(h('li', {}, h('strong', {}, w.text), h('span', { class: 'help' }, tick,
        live && w.kind === 'destructive' ? [' ', t('Or restart dev as {command} to allow it as you go.', { command: code('highlevel dev --allow-destructive') })] : '')));
    }
  }
  return sec(last ? t('The last apply was refused') : t('Apply is blocked'),
    last
      ? para(last.by === 'console'
        ? (live ? t('The apply made from here was refused: nothing was changed, and the app runs as it was last applied.') : t('The apply made from here was refused: nothing was changed, and the code is as it was last applied.'))
        : (live ? t('{command} tried to apply the change and was refused: nothing was changed, and the app runs as it was last applied.', { command: code('highlevel dev') }) : t('{command} tried to apply the change and was refused: nothing was changed, and the code is as it was last applied.', { command: code('highlevel dev') })))
      : para(t('Apply would be refused, and change nothing, until one of the ways below is taken.')),
    last && last.text ? h('details', { class: 'more said-by', open: !why.length }, h('summary', {}, t('What it said')), h('pre', { class: 'said-text' }, last.text)) : '',
    ways.length ? h('ul', { class: 'problems ways-on' }, ways) : para(t('Apply again once the cause is put right.')));
}

/// The migration after an apply failed: the code is applied and the
/// database is not. What the migrator said, and the two ways on: put the
/// cause right and migrate again, or change the entries.
function MigrationFailed(m) {
  return sec(t('The migration failed'),
    para(m.by === 'console' ? t('The apply made from here wrote the code, then {command} failed: the code is applied, and the database is not up to date with it.', { command: code('php artisan migrate') })
      : t('{dev} applied the change, then {command} failed: the code is applied, and the database is not up to date with it.', { dev: code('highlevel dev'), command: code('php artisan migrate') })),
    m.text ? h('details', { class: 'more said-by', open: true }, h('summary', {}, t('What the migrator said')), h('pre', { class: 'said-text' }, m.text)) : '',
    h('ul', { class: 'problems ways-on' },
      h('li', {}, h('strong', {}, t('Put the cause right, then migrate again.')),
        h('span', { class: 'help' }, t('Migrate again runs {command} here. Run in another terminal instead, it is seen here at the next apply.', { command: code('php artisan migrate') })),
        h('div', { class: 'actions' }, button(t('Migrate again'), () => act(api('POST', '/api/migrate')), 'small', { title: 'php artisan migrate' }))),
      h('li', {}, h('strong', {}, t('Or change the entries.')),
        h('span', { class: 'help' }, t('{command} applies the change, then migrates again.', { command: code('highlevel dev') })))));
}

/// How a file Highlevel writes differs from what it wrote, as `highlevel diff <file>` shows it.
function Diff(data) {
  if (data.error) return h('p', { class: 'hint' }, data.error);
  if (data.same) return h('p', { class: 'hint' }, t('It is as Highlevel writes it.'));
  const kind = (line) => (line.startsWith('@@') ? 'hunk' : line[0] === '+' ? 'add' : line[0] === '-' ? 'del' : '');
  return h('pre', { class: 'diff' },
    h('span', { class: 'del' }, '--- ' + data.path + '   (' + data.compared_with + ')\n'),
    h('span', { class: 'add' }, '+++ ' + data.path + '   (' + t('as it is') + ')\n'),
    (data.diff || []).map((line) => h('span', { class: kind(line) }, line + '\n')));
}

// ---------------------------------------------------------------- raw entries

DRAWERS.raw = (d) => {
  const names = Object.keys(S.files).sort();
  if (!d.file || !(d.file in S.files)) d.file = names[0];
  if (d.text === undefined || d.of !== d.file) { d.text = (S.state.files[d.file] || '').trimEnd(); d.of = d.file; }
  return {
    over: t('Entry'),
    title: d.file.replace(/^highlevel\//, ''),
    body: [
      field(t('File'), select(d.file, names.map((n) => [n, n.replace(/^highlevel\//, '')]), (v) => { d.file = v; redrawDrawer(); })),
      para(t('The entry as it is stored. Saving checks the whole app with it first; nothing is written if it would not be valid.')),
      h('textarea', { class: 'json', spellcheck: 'false', oninput: (e) => { d.text = e.target.value; } }, d.text),
    ],
    foot: button(t('Save'), () => {
      try { JSON.parse(d.text); } catch (e) { return showError([{ text: t('That is not JSON: {error}', { error: e.message }) }]); }
      act(tool('write', { file: d.file, content: d.text }), () => { d.text = undefined; });
    }, 'primary'),
  };
};
