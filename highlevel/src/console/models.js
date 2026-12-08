// The Models and API sections: the data as a table of fields and as a
// diagram of how the models relate, and the endpoints that serve it.
'use strict';

S.models = { filter: '', add: null, zoom: 1 };
S.api = { filter: '', exporting: false };

// ---------------------------------------------------------------- the rail

function ModelsRail() {
  const q = S.models.filter.trim().toLowerCase();
  const byDomain = {};
  for (const m of models()) {
    const name = m.entry.name;
    if (q && !name.toLowerCase().includes(q) && !(m.entry.domain || '').toLowerCase().includes(q)) continue;
    (byDomain[m.entry.domain || ''] = byDomain[m.entry.domain || ''] || []).push(m.entry);
  }
  const on = S.route.item;
  return h('nav', { class: 'rail', 'aria-label': 'Models' },
    h('div', { class: 'rail-head' }, 'Models', h('button', { class: 'add', title: 'Add a model', 'aria-label': 'Add a model', onclick: () => openPanel('new-entity') }, Icon('Plus'))),
    h('div', { class: 'rail-search' }, Icon('Search'), h('input', { class: 'rail-filter', type: 'search', value: S.models.filter, placeholder: 'Find a model', 'aria-label': 'Find a model',
      oninput: (e) => { S.models.filter = e.target.value; render(); } })),
    h('a', { class: 'rail-link' + (!on ? ' on' : ''), href: hashFor('models') }, Icon('Network'), 'Schema', h('span', { class: 'sub' }, models().length || '')),
    Object.keys(byDomain).sort().map((domain) => [
      h('div', { class: 'rail-domain' }, domain || (Object.keys(byDomain).length > 1 ? 'No domain' : 'Tables')),
      byDomain[domain].map((m) => h('a', { class: 'rail-link' + (on === m.name ? ' on' : ''), href: hashFor('models', m.name) },
        Icon('Table2'), m.name, h('span', { class: 'sub' }, (m.fields || []).length || ''))),
    ]),
    !models().length && h('p', { class: 'rail-empty' }, 'No models yet. Add one here, or tell the agent what the app keeps track of.'),
    models().length > 0 && !Object.keys(byDomain).length && h('p', { class: 'rail-empty' }, 'None match.'));
}

// ---------------------------------------------------------------- a model

const MODEL_TABS = [['fields', 'Fields', 'Table2'], ['access', 'Access', 'Shield'], ['api', 'API', 'Webhook'], ['hooks', 'Hooks', 'Zap'], ['screens', 'Screens', 'AppWindow']];

function ModelsMain() {
  if (!S.route.item) return SchemaPage();
  const ref = named('model', S.route.item);
  if (!ref) {
    return h('main', { class: 'studio-page' }, h('div', { class: 'page-inner empty-page' },
      Icon('Database', 'huge'), h('h2', {}, 'No model called ' + S.route.item), para('It may have been renamed or removed.'),
      button('See the schema', () => navigate('models'), 'primary')));
  }
  return ModelPage(ref);
}

function ModelPage(ref) {
  const m = ref.entry;
  const name = m.name;
  const tab = MODEL_TABS.some(([key]) => key === S.route.tab) ? S.route.tab : 'fields';
  const ctrls = controllersOf(name);
  const counts = {
    fields: (m.fields || []).length,
    api: routes().filter((r) => r.model === name).length,
    hooks: hooksOf(name).length,
  };
  const meaning = glossary()[name];
  const body = {
    fields: () => FieldsGrid(m),
    access: () => AccessTab(name),
    api: () => ModelApiTab(name, ctrls),
    hooks: () => HooksTab(name),
    screens: () => h('div', { class: 'screens-tab board' }, EntityLane(ref)),
  }[tab]();
  return h('main', { class: 'studio-page model-page' },
    h('header', { class: 'page-head' },
      h('div', { class: 'page-head-main' },
        h('div', { class: 'page-kicker' }, Icon('Table2'), 'Model', m.domain && [h('span', { class: 'dot-sep' }), m.domain]),
        h('h1', {}, name),
        meaning ? h('p', { class: 'page-sub' }, meaning) : h('p', { class: 'page-sub muted' }, 'Say what ' + an(name) + ' is, and it becomes a comment in the code and a description in the API document. ',
          h('button', { class: 'linkbtn', onclick: () => openPanel('entity', { model: name }) }, 'Describe it'))),
      h('div', { class: 'page-actions' },
        ctrls.map((c) => tag('api ' + c.entry.api, 'api')),
        policyOf(name) ? '' : tag('no policy', 'warn'),
        button([Icon('Sparkles'), 'Ask the agent'], () => openDock(true)),
        button([Icon('Pencil'), 'Edit'], () => openPanel('entity', { model: name })))),
    h('div', { class: 'tabs', role: 'tablist' }, MODEL_TABS.map(([key, label, icon]) => h('a', {
      class: 'tab' + (key === tab ? ' on' : ''), role: 'tab', 'aria-selected': String(key === tab), href: hashFor('models', name, key === 'fields' ? null : key),
    }, Icon(icon), label, counts[key] ? h('span', { class: 'tab-n' }, counts[key]) : ''))),
    h('div', { class: 'tab-body tab-' + tab }, body));
}

/// What a field holds, in a few words, beside its type.
function fieldDetail(f) {
  if (f.type === 'belongs_to' || f.type === 'has_many') {
    return h('a', { class: 'rel-link', href: hashFor('models', f.model), onclick: (e) => e.stopPropagation() }, Icon('Link'), f.model);
  }
  if (f.type === 'enum' || (f.type === 'tags' && (f.values || []).length)) return h('span', { class: 'values' }, (f.values || []).map((v) => h('span', { class: 'value-chip' }, v)));
  if (f.min !== undefined || f.max !== undefined) return h('span', { class: 'muted' }, [f.min !== undefined && 'from ' + f.min, f.max !== undefined && 'up to ' + f.max].filter(Boolean).join(', '));
  if (f.accept) return h('span', { class: 'muted' }, [].concat(f.accept).join(', '));
  return '';
}

function FieldsGrid(m) {
  const name = m.name;
  const fs = m.fields || [];
  const exposed = controllersOf(name).length > 0;
  const searchable = m.searchable || [];
  const inbound = [];
  for (const other of models()) {
    for (const f of other.entry.fields || []) if (f.type === 'belongs_to' && f.model === name && other.entry.name !== name) inbound.push({ model: other.entry.name, field: f.name });
  }
  const given = (label, type, icon) => h('tr', { class: 'given' },
    h('td', { class: 'c-key' }, icon ? Icon(icon) : ''), h('td', { class: 'c-name' }, h('code', {}, label)), h('td', {}, h('span', { class: 'type-chip given' }, type)),
    h('td', { class: 'c-flag' }, h('span', { class: 'muted' }, '—')), h('td', { class: 'c-flag' }), h('td', {}), h('td', { class: 'muted' }, 'Given to every model'), h('td', {}));
  const open = (f) => openPanel('entity', { model: name, edit: f.name, draft: copy(f) });
  return h('div', { class: 'grid-card' },
    h('div', { class: 'grid-tools' },
      h('span', { class: 'muted' }, fs.length === 1 ? '1 field' : fs.length + ' fields', searchable.length ? [h('span', { class: 'dot-sep' }), 'search looks in ' + searchable.join(', ')] : ''),
      h('div', { class: 'grow' }),
      button([Icon('Plus'), 'Add field'], () => { S.models.add = { model: name, name: '', type: 'text', target: '' }; render(); focusAdd(); }, 'small')),
    h('div', { class: 'grid-scroll' },
      h('table', { class: 'grid fields-grid' },
        h('thead', {}, h('tr', {},
          h('th', { class: 'c-key' }), h('th', {}, 'Name'), h('th', {}, 'Type'), h('th', { class: 'c-flag', title: 'A value must be given' }, 'Required'),
          h('th', { class: 'c-flag', title: 'No two records share a value' }, 'Unique'), h('th', {}, 'Starts as'), h('th', {}, 'Details'), h('th', { class: 'c-act' }))),
        h('tbody', {},
          given('id', 'id', 'KeyRound'),
          fs.map((f) => h('tr', { class: 'field-row-' + f.type, tabindex: '0', onclick: () => open(f), onkeydown: (e) => { if (e.key === 'Enter') open(f); } },
            h('td', { class: 'c-key' }, f.type === 'belongs_to' ? Icon('Link') : f.unique ? Icon('KeyRound', 'faint') : ''),
            h('td', { class: 'c-name' }, h('code', {}, f.name), searchable.includes(f.name) && h('span', { class: 'mini', title: 'Searched' }, Icon('Search'))),
            h('td', {}, h('span', { class: 'type-chip ty-' + f.type }, TYPE_WORDS[f.type] || f.type)),
            h('td', { class: 'c-flag' }, f.type === 'has_many' ? h('span', { class: 'muted' }, '—') : f.optional ? '' : Icon('Check')),
            h('td', { class: 'c-flag' }, f.unique ? Icon('Check') : ''),
            h('td', { class: 'c-def' }, f.default !== undefined ? h('code', {}, [].concat(f.default).join(', ')) : ''),
            h('td', { class: 'c-detail' }, fieldDetail(f)),
            h('td', { class: 'c-act' }, h('span', { class: 'row-hint' }, Icon('Pencil'))))),
          S.models.add && S.models.add.model === name ? AddFieldRow(name, exposed) : '',
          given('created_at, updated_at', 'datetime', 'Clock')))),
    inbound.length ? h('div', { class: 'grid-foot' }, Icon('Link'), 'Pointed at by ', inbound.map((x, i) => [i ? ', ' : '', h('a', { href: hashFor('models', x.model) }, x.model + '.' + x.field)])) : '');
}

function focusAdd() {
  requestAnimationFrame(() => { const box = root.querySelector('.add-row input'); if (box) box.focus(); });
}

/// A new field, typed in a row of the table: a name and a type, and the model for a relation.
function AddFieldRow(model, exposed) {
  const a = S.models.add;
  const relation = a.type === 'belongs_to' || a.type === 'has_many';
  const cancel = () => { S.models.add = null; render(); };
  const save = () => {
    const name = a.name.trim();
    if (!name) return toast('Give the field a name.', 'bad');
    if (relation && !a.target) return toast('Choose the model it ' + (a.type === 'belongs_to' ? 'belongs to.' : 'has many of.'), 'bad');
    const f = { name, type: a.type };
    if (relation) f.model = a.target;
    if (a.optional) f.optional = true;
    act(tool('add_field', { model, field: JSON.stringify(f), show: exposed && a.type !== 'has_many', ask: exposed && a.type !== 'has_many' }), () => { S.models.add = { model, name: '', type: 'text', target: '' }; focusAdd(); });
  };
  const keys = (e) => { if (e.key === 'Enter') { e.preventDefault(); save(); } else if (e.key === 'Escape') { e.preventDefault(); cancel(); } };
  return h('tr', { class: 'add-row' },
    h('td', { class: 'c-key' }, Icon('Plus')),
    h('td', { class: 'c-name' }, input(a.name, (v) => { a.name = v; }, { placeholder: 'field_name', 'aria-label': 'The field’s name', onkeydown: keys })),
    h('td', {}, select(a.type, TYPES.map((t) => [t, TYPE_WORDS[t]]), (v) => { a.type = v; render(); focusAdd(); }, { 'aria-label': 'Its type' })),
    h('td', { class: 'c-flag' }, h('input', { type: 'checkbox', checked: !a.optional, 'aria-label': 'Required', onchange: (e) => { a.optional = !e.target.checked; } })),
    h('td', { class: 'c-flag' }),
    h('td', { colspan: '2' }, relation
      ? select(a.target, [['', a.type === 'belongs_to' ? 'Belongs to which model?' : 'Has many of which model?'], ...modelNames().filter((n) => n !== model), 'User'], (v) => { a.target = v; }, { 'aria-label': 'Which model' })
      : h('span', { class: 'muted add-hint' }, h('kbd', {}, '↵'), ' to add · ', h('button', { class: 'linkbtn', title: 'Values, limits, what it starts as', onclick: () => { S.models.add = null; openPanel('entity', { model, edit: '+', draft: { name: a.name, type: a.type }, show: exposed, ask: exposed }); } }, 'More options'))),
    h('td', { class: 'c-act' }, h('div', { class: 'row-actions' }, button('Add', save, 'primary small'), h('button', { class: 'icon-btn', title: 'Cancel', 'aria-label': 'Cancel', onclick: cancel }, Icon('X')))));
}

function AccessTab(name) {
  const policy = policyOf(name);
  return h('div', { class: 'tab-cards' },
    h('section', { class: 'card' },
      h('header', { class: 'card-head' }, h('h3', {}, 'Who may do what'), button(policy ? 'Change' : 'Add a policy', () => openPanel('access', { model: name }), policy ? '' : 'primary')),
      h('p', { class: 'card-sub' }, 'The policy decides who may call each endpoint. Its pages ask it too, so a button is shown only to who may press it.'),
      h('div', { class: 'screen access-screen' }, AccessScreen(name))));
}

const METHOD_CLASS = (method) => 'method m-' + String(method).toLowerCase();
const authWords = (auth) => ({ token: 'Needs a token', optional: 'Token optional', none: 'Open' }[auth] || auth);
const endpointKey = (r) => r.method + ' ' + r.path;

function ModelApiTab(name, ctrls) {
  const rs = routes().filter((r) => r.model === name);
  if (!ctrls.length) {
    return h('div', { class: 'tab-cards' }, h('section', { class: 'card empty-card' },
      Icon('Webhook', 'huge'), h('h3', {}, 'Not in the API yet'),
      h('p', { class: 'card-sub' }, An(name) + ' has no endpoints. Serving it adds its requests, resource and controller: list, show, create, update and delete, as its policy allows.'),
      h('div', { class: 'actions center' },
        policyOf(name) ? button('Serve it in the API', () => act(tool('add_resource', { model: name })), 'primary') : button('Add a policy first', () => openPanel('access', { model: name }), 'primary'),
        button([Icon('Sparkles'), 'Ask the agent'], () => askAgent('Serve the ' + name + ' model in the API, with a sensible policy.')))));
  }
  return h('div', { class: 'tab-cards' },
    h('section', { class: 'card flush' },
      h('header', { class: 'card-head' }, h('h3', {}, 'Endpoints'),
        h('div', { class: 'card-actions' },
          button('Table', () => openPanel('table', { model: name }), 'small'),
          button('Forms', () => openPanel('form', { model: name, op: 'create' }), 'small'),
          button('Own endpoints', () => openPanel('endpoints', { model: name }), 'small'))),
      RoutesTable(rs, false)));
}

function HooksTab(name) {
  return h('div', { class: 'tab-cards' },
    h('section', { class: 'card' },
      h('header', { class: 'card-head' }, h('h3', {}, 'When a record changes'), button('Change', () => openPanel('triggers', { model: name }))),
      h('p', { class: 'card-sub' }, 'A job can start when ' + an(name) + ' is created, updated or deleted.'),
      h('div', { class: 'screen' }, HooksScreen(name))));
}

// ---------------------------------------------------------------- the schema

/// How far down a chain of "belongs to" each model is: those that belong to
/// nothing first, so that arrows run from left to right.
function schemaColumns(names) {
  const depth = {};
  const of = (name, seen) => {
    if (depth[name] !== undefined) return depth[name];
    if (seen.has(name)) return 0;
    seen.add(name);
    const ups = fieldsOf(name).filter((f) => f.type === 'belongs_to' && f.model !== name && names.includes(f.model)).map((f) => of(f.model, seen) + 1);
    depth[name] = ups.length ? Math.max(...ups) : 0;
    return depth[name];
  };
  for (const n of names) of(n, new Set());
  return depth;
}

const ERD = { w: 232, head: 40, row: 26, gapX: 96, gapY: 28, pad: 32, most: 12 };

function schemaNames() {
  const names = modelNames();
  // The user model is the kit's own: drawn when another points at it.
  if (!names.includes('User') && models().some((m) => (m.entry.fields || []).some((f) => f.model === 'User'))) names.unshift('User');
  return names;
}

function boxHeight(name) {
  const n = fieldsOf(name).length;
  return ERD.head + (Math.min(n, ERD.most) + (n > ERD.most ? 1 : 0) + 1) * ERD.row + 8;
}

const layoutKey = () => 'highlevel-schema:' + (S.folder || S.state.root);

function schemaLayout(names) {
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem(layoutKey()) || '{}'); } catch (e) { saved = {}; }
  const depth = schemaColumns(names);
  const ys = {};
  const at = {};
  for (const name of names) {
    if (saved[name]) { at[name] = saved[name]; continue; }
    const col = depth[name] || 0;
    const y = ys[col] === undefined ? ERD.pad : ys[col];
    at[name] = [ERD.pad + col * (ERD.w + ERD.gapX), y];
    ys[col] = y + boxHeight(name) + ERD.gapY;
  }
  return at;
}

function SchemaPage() {
  const names = schemaNames();
  if (!names.length) {
    return h('main', { class: 'studio-page' }, h('div', { class: 'page-inner empty-page' },
      Icon('Network', 'huge'), h('h2', {}, 'No models yet'),
      para('Models are the data the app keeps: each one a table, its fields the columns. Add the first, or describe the app and let the agent set them up.'),
      h('div', { class: 'actions center' }, button([Icon('Plus'), 'Add a model'], () => openPanel('new-entity'), 'primary'), button([Icon('Sparkles'), 'Describe it to the agent'], () => openDock(true)), button('Use the wizard', () => startWizard()))));
  }
  const relations = names.reduce((n, name) => n + fieldsOf(name).filter((f) => f.type === 'belongs_to').length, 0);
  return h('main', { class: 'studio-page schema-page' },
    h('header', { class: 'page-head slim' },
      h('div', { class: 'page-head-main' }, h('h1', {}, 'Schema'), h('p', { class: 'page-sub' }, modelNames().length + (modelNames().length === 1 ? ' model' : ' models') + ', ' + relations + (relations === 1 ? ' relation' : ' relations') + '. Drag a table to move it; click it to open it.')),
      h('div', { class: 'page-actions' },
        button([Icon('RefreshCw'), 'Arrange'], () => { localStorage.removeItem(layoutKey()); render(); }, 'small'),
        button([Icon('Plus'), 'Add a model'], () => openPanel('new-entity'), 'small primary'))),
    SchemaCanvas(names),
    h('div', { class: 'stage-tools erd-tools' },
      h('button', { title: 'Smaller', 'aria-label': 'Smaller', disabled: S.models.zoom <= 0.3, onclick: () => zoomSchema(S.models.zoom - 0.1) }, '−'),
      h('button', { class: 'pct', title: 'Actual size', onclick: () => zoomSchema(1) }, Math.round(S.models.zoom * 100) + '%'),
      h('button', { title: 'Larger', 'aria-label': 'Larger', disabled: S.models.zoom >= 1.5, onclick: () => zoomSchema(S.models.zoom + 0.1) }, '+'),
      h('span', { class: 'sep' }),
      h('button', { class: 'word', title: 'Show every table', onclick: fitSchema }, 'Fit')));
}

function zoomSchema(z) {
  S.models.zoom = Math.round(Math.min(1.5, Math.max(0.3, z)) * 10) / 10;
  render();
}

/// The zoom at which every table is in view, but never larger than they are.
function fitSchema() {
  const wrap = root.querySelector('.erd-wrap');
  const canvas = root.querySelector('.erd');
  if (!wrap || !canvas) return;
  const w = Number(canvas.dataset.w) || 1;
  const hgt = Number(canvas.dataset.h) || 1;
  S.models.zoom = Math.max(0.3, Math.min(1, Math.floor(Math.min(wrap.clientWidth / w, wrap.clientHeight / hgt) * 20) / 20));
  render();
}

function SchemaCanvas(names) {
  const at = schemaLayout(names);
  const boxes = {};
  const canvas = h('div', { class: 'erd' });
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'erd-edges');
  canvas.append(svg);
  for (const name of names) {
    const box = SchemaBox(name, at);
    boxes[name] = box;
    canvas.append(box);
  }
  const size = () => {
    let w = 0;
    let hgt = 0;
    for (const name of names) { w = Math.max(w, at[name][0] + ERD.w); hgt = Math.max(hgt, at[name][1] + boxHeight(name)); }
    canvas.style.width = w + ERD.pad + 'px';
    canvas.style.height = hgt + ERD.pad + 'px';
    canvas.dataset.w = w + ERD.pad;
    canvas.dataset.h = hgt + ERD.pad;
    svg.setAttribute('width', w + ERD.pad);
    svg.setAttribute('height', hgt + ERD.pad);
  };
  const edges = () => {
    svg.replaceChildren();
    for (const name of names) {
      fieldsOf(name).forEach((f, i) => {
        if (f.type !== 'belongs_to' || !at[f.model] || i >= ERD.most) return;
        const [x1, y1] = at[name];
        const [x2, y2] = at[f.model];
        const fromY = y1 + ERD.head + (i + 1) * ERD.row + ERD.row / 2;
        const toY = y2 + ERD.head / 2;
        const self = f.model === name;
        let d;
        if (self) {
          const x = x1 + ERD.w;
          d = `M${x},${fromY} C${x + 56},${fromY} ${x + 56},${toY} ${x},${toY}`;
        } else if (x2 + ERD.w <= x1) {
          // The table it belongs to is to the left: from the field's left end to its right side.
          const bend = Math.max(40, (x1 - x2 - ERD.w) / 2);
          d = `M${x1},${fromY} C${x1 - bend},${fromY} ${x2 + ERD.w + bend},${toY} ${x2 + ERD.w},${toY}`;
        } else if (x2 >= x1 + ERD.w) {
          const bend = Math.max(40, (x2 - x1 - ERD.w) / 2);
          d = `M${x1 + ERD.w},${fromY} C${x1 + ERD.w + bend},${fromY} ${x2 - bend},${toY} ${x2},${toY}`;
        } else {
          // One above the other: round by the left.
          const x = Math.min(x1, x2);
          d = `M${x1},${fromY} C${x - 64},${fromY} ${x - 64},${toY} ${x2},${toY}`;
        }
        const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
        path.setAttribute('d', d);
        path.setAttribute('class', 'edge');
        path.dataset.from = name;
        path.dataset.to = f.model;
        svg.append(path);
      });
    }
  };
  size();
  edges();
  canvas.style.zoom = S.models.zoom;
  canvas.addEventListener('pointerdown', (e) => {
    const head = e.target.closest('.erd-box');
    if (!head || e.button !== 0) return;
    const name = head.dataset.model;
    const start = [e.clientX, e.clientY];
    const from = at[name].slice();
    let moved = false;
    head.setPointerCapture(e.pointerId);
    const move = (ev) => {
      // The pointer moves on the screen; the tables are placed on the canvas, which is zoomed.
      const dx = (ev.clientX - start[0]) / S.models.zoom;
      const dy = (ev.clientY - start[1]) / S.models.zoom;
      if (!moved && Math.abs(dx) + Math.abs(dy) < 4) return;
      moved = true;
      head.classList.add('dragging');
      at[name] = [Math.max(8, from[0] + dx), Math.max(8, from[1] + dy)];
      head.style.left = at[name][0] + 'px';
      head.style.top = at[name][1] + 'px';
      edges();
      size();
    };
    const up = () => {
      head.removeEventListener('pointermove', move);
      head.removeEventListener('pointerup', up);
      head.classList.remove('dragging');
      if (moved) localStorage.setItem(layoutKey(), JSON.stringify(at));
      else if (named('model', name)) navigate('models', name);
    };
    head.addEventListener('pointermove', move);
    head.addEventListener('pointerup', up);
  });
  const hot = (name, on) => svg.querySelectorAll('.edge').forEach((p) => p.classList.toggle('hot', on && (p.dataset.from === name || p.dataset.to === name)));
  canvas.addEventListener('pointerover', (e) => { const b = e.target.closest('.erd-box'); if (b) hot(b.dataset.model, true); });
  canvas.addEventListener('pointerout', (e) => { const b = e.target.closest('.erd-box'); if (b && !b.contains(e.relatedTarget)) hot(b.dataset.model, false); });
  return h('div', { class: 'erd-wrap' }, canvas);
}

function SchemaBox(name, at) {
  const fs = fieldsOf(name);
  const kit = !named('model', name);
  const row = (icon, label, type, cls) => h('div', { class: 'erd-row ' + (cls || '') }, h('span', { class: 'erd-ic' }, icon ? Icon(icon) : ''), h('span', { class: 'erd-name' }, label), h('span', { class: 'erd-type' }, type));
  return h('div', { class: 'erd-box' + (kit ? ' kit' : ''), 'data-model': name, style: `left:${at[name][0]}px;top:${at[name][1]}px;width:${ERD.w}px`, title: kit ? 'The kit’s own user model' : 'Open ' + name },
    h('div', { class: 'erd-head' }, Icon('Table2'), h('strong', {}, name), kit && h('span', { class: 'muted' }, 'kit')),
    row('KeyRound', 'id', 'id', 'pk'),
    fs.slice(0, ERD.most).map((f) => row(f.type === 'belongs_to' ? 'Link' : f.unique ? 'KeyRound' : null, f.name + (f.optional ? '?' : ''),
      f.type === 'belongs_to' ? '→ ' + f.model : f.type === 'has_many' ? '⇉ ' + f.model : f.type, f.type === 'belongs_to' ? 'fk' : f.type === 'has_many' ? 'many' : '')),
    fs.length > ERD.most && h('div', { class: 'erd-row more' }, h('span', { class: 'erd-ic' }), h('span', { class: 'erd-name muted' }, '+' + (fs.length - ERD.most) + ' more')));
}

// ---------------------------------------------------------------- the API

function ApiRail() {
  const byApi = {};
  for (const r of routes()) ((byApi[r.api] = byApi[r.api] || {})[r.model] = (byApi[r.api][r.model] || 0) + 1);
  const q = S.api.filter.trim().toLowerCase();
  return h('nav', { class: 'rail', 'aria-label': 'Endpoints' },
    h('div', { class: 'rail-head' }, 'API'),
    h('div', { class: 'rail-search' }, Icon('Search'), h('input', { class: 'rail-filter', type: 'search', value: S.api.filter, placeholder: 'Filter endpoints', 'aria-label': 'Filter endpoints',
      oninput: (e) => { S.api.filter = e.target.value; render(); } })),
    h('a', { class: 'rail-link' + (!S.route.item ? ' on' : ''), href: hashFor('api') }, Icon('Webhook'), 'All endpoints', h('span', { class: 'sub' }, routes().length || '')),
    Object.keys(byApi).sort().map((api) => [
      h('div', { class: 'rail-domain' }, api),
      Object.entries(byApi[api]).filter(([model]) => !q || model.toLowerCase().includes(q)).map(([model, n]) => h('button', { class: 'rail-link', onclick: () => { S.api.filter = model; navigate('api'); } }, Icon('Table2'), model, h('span', { class: 'sub' }, n))),
    ]),
    !routes().length && h('p', { class: 'rail-empty' }, 'No endpoints yet.'));
}

function ApiMain() {
  if (S.route.item) {
    const r = routes().find((x) => endpointKey(x) === S.route.item);
    if (r) return EndpointPage(r);
  }
  const q = S.api.filter.trim().toLowerCase();
  const rs = routes().filter((r) => !q || (r.method + ' ' + r.path + ' ' + r.model + ' ' + r.operation + ' ' + r.allowed).toLowerCase().includes(q));
  const apis = [...new Set(ofKind('controller').map((c) => c.entry.api))];
  return h('main', { class: 'studio-page api-page' },
    h('header', { class: 'page-head slim' },
      h('div', { class: 'page-head-main' }, h('h1', {}, 'API'),
        h('p', { class: 'page-sub' }, routes().length ? routes().length + ' endpoints' + (apis.length ? ' in ' + apis.join(', ') : '') + '. Each is checked by its policy, and documented in the OpenAPI file apply writes.' : 'What the app serves to other programs, and to its own pages.')),
      h('div', { class: 'page-actions' }, q && button([Icon('X'), 'Clear the filter'], () => { S.api.filter = ''; render(); }, 'small'), routes().length > 0 && ExportMenu(apis))),
    routes().length
      ? h('section', { class: 'card flush' }, RoutesTable(rs, true), !rs.length && h('p', { class: 'card-sub pad' }, 'No endpoint matches “' + S.api.filter + '”.'))
      : h('div', { class: 'page-inner empty-page' }, Icon('Webhook', 'huge'), h('h2', {}, 'No endpoints yet'),
        para('Serve a model in the API from its page, under API: list, show, create, update and delete, as its policy allows.'),
        models().length > 0 && button('Open the models', () => navigate('models'), 'primary')));
}

// ---------------------------------------------------------------- export

/// The API as a file to take elsewhere: the OpenAPI document apply writes,
/// or a Postman collection made from it, for each API version.
function ExportMenu(apis) {
  const versions = apis.length ? apis : ['v1'];
  return h('div', { class: 'export-wrap' },
    button([Icon('Download'), 'Export', Icon('ChevronDown')], (e) => { e.stopPropagation(); S.api.exporting = !S.api.exporting; render(); }, 'small export-btn', { 'aria-haspopup': 'menu', 'aria-expanded': String(S.api.exporting) }),
    S.api.exporting && h('div', { class: 'menu export-menu', role: 'menu' },
      versions.map((version) => [
        versions.length > 1 && h('div', { class: 'menu-head' }, version),
        h('button', { class: 'menu-item', role: 'menuitem', onclick: () => exportApi(version, 'openapi') },
          Icon('FileJson'), h('span', { class: 'menu-words' }, h('strong', {}, 'OpenAPI 3.1'), h('span', {}, 'For Swagger, Scalar or a client generator'))),
        h('button', { class: 'menu-item', role: 'menuitem', onclick: () => exportApi(version, 'postman') },
          Icon('Braces'), h('span', { class: 'menu-words' }, h('strong', {}, 'Postman collection'), h('span', {}, 'A folder for each model, signed in after login'))),
      ])));
}

document.addEventListener('click', (e) => {
  if (S.api.exporting && !e.target.closest('.export-wrap')) { S.api.exporting = false; render(); }
});

async function exportApi(version, as) {
  S.api.exporting = false;
  render();
  let text = '';
  let refused = null;
  try {
    const response = await fetch((S.base || '') + '/api/export?api=' + encodeURIComponent(version) + '&as=' + as, { headers: { 'X-Highlevel-Token': TOKEN } });
    text = await response.text();
    if (!response.ok) refused = (JSON.parse(text) || {}).error;
  } catch (e) { refused = 'The console did not answer.'; }
  if (refused !== null) { toast(refused || 'The API could not be exported.', 'bad'); return; }
  const app = String(appEntry().name || S.state.folder || 'app').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'app';
  const file = app + '-' + version + (as === 'postman' ? '.postman_collection.json' : '.openapi.json');
  const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
  const link = h('a', { href: url, download: file, hidden: true });
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
  toast(as === 'postman' ? 'Saved ' + file + '. In Postman, Import it, then set baseUrl to where the app answers.' : 'Saved ' + file + '.');
}

function RoutesTable(rs, withModel) {
  return h('div', { class: 'grid-scroll' }, h('table', { class: 'grid routes-grid' },
    h('thead', {}, h('tr', {}, h('th', { class: 'c-method' }, 'Method'), h('th', {}, 'Path'), withModel && h('th', {}, 'Model'), h('th', {}, 'Does'), h('th', {}, 'Who may'), h('th', {}, 'Sign-in'), h('th', { class: 'c-act' }))),
    h('tbody', {}, rs.map((r) => h('tr', { tabindex: '0', onclick: () => navigate('api', endpointKey(r)), onkeydown: (e) => { if (e.key === 'Enter') navigate('api', endpointKey(r)); } },
      h('td', { class: 'c-method' }, h('span', { class: METHOD_CLASS(r.method) }, r.method)),
      h('td', { class: 'c-path' }, h('code', {}, pathParts(r.path))),
      withModel && h('td', {}, h('a', { href: hashFor('models', r.model), onclick: (e) => e.stopPropagation() }, r.model)),
      h('td', {}, r.action ? [h('span', { class: 'type-chip' }, 'action'), ' ', r.action] : r.operation),
      h('td', {}, whoList(r.allowed)),
      h('td', { class: 'muted' }, authWords(r.auth)),
      h('td', { class: 'c-act' }, h('span', { class: 'row-hint' }, Icon('ChevronRight'))))))));
}

/// A path, its parameters picked out.
const pathParts = (path) => String(path).split(/(\{[^}]+\})/).map((part) => (/^\{/.test(part) ? h('span', { class: 'param' }, part) : part));

function whoList(allowed) {
  const who = String(allowed || '').split(/\s+or\s+|[,|]/).map((w) => w.trim()).filter(Boolean);
  if (!who.length) return h('span', { class: 'who none' }, 'no one');
  return who.map((w) => h('span', { class: 'who who-' + w.split(':')[0] }, whoText(w)));
}

/// A record as a response would show it, from the fields it exposes.
function sampleRecord(model, fields, row) {
  const out = { id: row + 1 };
  for (const path of fields.filter((f) => f !== 'id')) {
    const parts = path.split('.');
    let at = out;
    for (const p of parts.slice(0, -1)) at = at[p] = at[p] && typeof at[p] === 'object' ? at[p] : {};
    const f = fieldsOf(model).find((x) => x.name === parts[0]);
    let value = sample(model, path, row);
    if (f && parts.length === 1 && ['integer', 'decimal', 'money'].includes(f.type)) value = Number(String(value).replace(/,/g, '')) || 0;
    if (f && parts.length === 1 && f.type === 'boolean') value = value === 'Yes';
    if (f && parts.length === 1 && f.type === 'tags') value = String(value).split(', ');
    at[parts[parts.length - 1]] = value;
  }
  return out;
}

function EndpointPage(r) {
  const c = controllersOf(r.model).find((x) => x.entry.api === r.api);
  const req = c && named('request', ((c.entry.requests || {})[r.operation]));
  const asks = (req && req.entry.fields) || [];
  const base = (S.state.app || 'http://localhost:8000').replace(/\/$/, '');
  const concrete = r.path.replace(/\{[^}]+\}/g, '1');
  const body = asks.length ? JSON.stringify(Object.fromEntries(asks.map((n) => [n, sampleRecord(r.model, [n], 0)[n]])), null, 2) : (r.inputs || []).length ? JSON.stringify(Object.fromEntries(r.inputs.map((p) => [p.name, p.type])), null, 2) : null;
  const curl = ['curl -X ' + r.method + ' ' + base + concrete + (r.operation === 'list' && r.search ? '?search=ada' : ''),
    '  -H "Accept: application/json"',
    r.auth !== 'none' && '  -H "Authorization: Bearer $TOKEN"',
    body && '  -H "Content-Type: application/json"',
    body && "  -d '" + body.replace(/\n\s*/g, ' ') + "'"].filter(Boolean).join(' \\\n');
  const fields = r.fields || [];
  const answer = r.operation === 'delete' ? null
    : r.operation === 'list' ? { data: [0, 1].map((i) => sampleRecord(r.model, fields, i)), links: { next: base + concrete + '?page=2' }, meta: { current_page: 1, per_page: 15 } }
      : fields.length ? { data: sampleRecord(r.model, fields, 0) } : null;
  const copyText = (text) => navigator.clipboard && navigator.clipboard.writeText(text).then(() => toast('Copied.'));
  const facts = [
    ['Model', h('a', { href: hashFor('models', r.model) }, r.model)],
    ['Does', r.action ? ['runs the action ', h('code', {}, r.action)] : r.operation],
    ['Who may', whoList(r.allowed)],
    ['Sign-in', authWords(r.auth)],
    ['API', r.api],
    r.middleware && r.middleware.length && ['Passes through', r.middleware.map((m) => h('code', { class: 'chip-code' }, m))],
  ].filter(Boolean);
  return h('main', { class: 'studio-page endpoint-page' },
    h('div', { class: 'page-inner' },
      h('a', { class: 'back', href: hashFor('api') }, Icon('ChevronRight', 'flip'), 'All endpoints'),
      h('header', { class: 'endpoint-head' },
        h('span', { class: METHOD_CLASS(r.method) + ' big' }, r.method), h('code', { class: 'endpoint-path' }, pathParts(r.path)),
        h('button', { class: 'icon-btn', title: 'Copy the path', 'aria-label': 'Copy the path', onclick: () => copyText(r.path) }, Icon('Copy'))),
      h('div', { class: 'endpoint-grid' },
        h('div', { class: 'endpoint-col' },
          h('section', { class: 'card' }, h('dl', { class: 'facts' }, facts.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]))),
          (r.filters || []).length || (r.sorts || []).length || r.search ? h('section', { class: 'card' },
            h('header', { class: 'card-head' }, h('h3', {}, 'Query')),
            h('ul', { class: 'query-list' },
              r.search && h('li', {}, h('code', {}, '?search='), h('span', { class: 'muted' }, 'words to look for')),
              (r.filters || []).map((f) => h('li', {}, h('code', {}, '?filter[' + f + ']='), h('span', { class: 'muted' }, 'only records with this ' + lower(f)))),
              (r.sorts || []).length > 0 && h('li', {}, h('code', {}, '?sort=' + r.sorts[0]), h('span', { class: 'muted' }, 'by ' + r.sorts.join(', ') + '; a leading - sorts the other way')),
              r.operation === 'list' && h('li', {}, h('code', {}, '?page=2'), h('span', { class: 'muted' }, 'the next page')))) : '',
          asks.length || (r.inputs || []).length ? h('section', { class: 'card' },
            h('header', { class: 'card-head' }, h('h3', {}, 'Takes'), c && button('Change', () => openPanel(r.action ? 'endpoints' : 'form', { model: r.model, op: r.operation }), 'small')),
            h('ul', { class: 'query-list' },
              asks.map((n) => { const f = fieldsOf(r.model).find((x) => x.name === n) || { type: 'text' }; return h('li', {}, h('code', {}, n), h('span', { class: 'type-chip ty-' + f.type }, TYPE_WORDS[f.type] || f.type), f.optional ? h('span', { class: 'muted' }, 'optional') : h('span', { class: 'muted' }, 'required')); }),
              (r.inputs || []).map((p) => h('li', {}, h('code', {}, p.name), h('span', { class: 'type-chip' }, p.type), p.optional && h('span', { class: 'muted' }, 'optional'))))) : '',
          fields.length ? h('section', { class: 'card' },
            h('header', { class: 'card-head' }, h('h3', {}, 'Answers with'), c && button('Change', () => openPanel('table', { model: r.model }), 'small')),
            h('div', { class: 'chips-wrap' }, fields.map((f) => h('code', { class: 'chip-code' }, f)))) : ''),
        h('div', { class: 'endpoint-col' },
          h('section', { class: 'card code-card' },
            h('header', { class: 'card-head' }, h('h3', {}, 'Request'), h('button', { class: 'icon-btn', title: 'Copy', 'aria-label': 'Copy the request', onclick: () => copyText(curl) }, Icon('Copy'))),
            h('pre', { class: 'code' }, curl)),
          answer && h('section', { class: 'card code-card' },
            h('header', { class: 'card-head' }, h('h3', {}, 'Response'), h('span', { class: 'muted' }, r.operation === 'create' ? '201' : '200', ' · an example')),
            h('pre', { class: 'code' }, JSON.stringify(answer, null, 2)))))));
}

// ---------------------------------------------------------------- the sections

addSection({ id: 'models', label: 'Models', icon: 'Database', order: 10, group: 'data', keys: 'm', rail: ModelsRail, main: ModelsMain, count: () => models().length || null });
addSection({ id: 'api', label: 'API', icon: 'Webhook', order: 15, group: 'data', keys: 'a', rail: ApiRail, main: ApiMain, count: () => routes().length || null });
