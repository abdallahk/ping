// The Pages view: each page of the app as the blocks it is made of. The
// outline says what is on a page and where, the inspector sets a block's
// props from the component catalog, and the preview draws the page in the
// app's tokens with the data its blocks would read, from the dry run.
// Every change is one of the operations an agent has: add_block,
// change_block, remove.
'use strict';

VIEWS.push(['pages', t('Pages')]);
if (sessionStorage.getItem('highlevel-view') === 'pages') S.view = 'pages';

const RANGES = ['today', '7d', '30d', '90d', '12m', 'mtd', 'qtd', 'ytd', 'all'];
const PAGE_RANGES = ['7d', '30d', '90d', '12m', 'all'];
const RANGE_LABEL = { page: 'Page', today: 'Today', '7d': '7D', '30d': '30D', '90d': '90D', '12m': '12M', mtd: 'MTD', qtd: 'QTD', ytd: 'YTD', all: 'All' };
const RANGE_SAID = { page: t('Page'), today: t('Today'), '7d': t('7D'), '30d': t('30D'), '90d': t('90D'), '12m': t('12M'), mtd: t('MTD'), qtd: t('QTD'), ytd: t('YTD'), all: t('All') };
// As a menu says a range, as a sentence does, and the range before it.
const RANGE_NAME = { today: 'Today', '7d': 'Last 7 days', '30d': 'Last 30 days', '90d': 'Last 90 days', '12m': 'Last 12 months', mtd: 'Month to date', qtd: 'Quarter to date', ytd: 'Year to date', all: 'All time' };
const OVER = { today: t('today so far'), '7d': t('over the last 7 days'), '30d': t('over the last 30 days'), '90d': t('over the last 90 days'), '12m': t('over the last 12 months'), mtd: t('this month so far'), qtd: t('this quarter so far'), ytd: t('this year so far'), all: t('over all time') };
const EARLIER = { today: 'yesterday', '7d': 'the 7 days before', '30d': 'the 30 days before', '90d': 'the 90 days before', '12m': 'the 12 months before', mtd: 'the same days last month', qtd: 'the same days last quarter', ytd: 'the same days last year' };
const HOLDS = ['grid', 'section', 'tabs'];
const PAGE_MEASURES = ['count', 'sum', 'avg', 'min', 'max'];
const SUMS = { count: t('Count'), sum: t('Sum'), avg: t('Average'), min: t('Min'), max: t('Max') };
const VIEW_WORD = { list: t('List'), create: t('New'), record: t('Record') };

function pg() {
  if (!S.pg) {
    S.pg = {
      name: sessionStorage.getItem('highlevel-page'), sel: null, draft: {}, text: {}, bad: {},
      mode: sessionStorage.getItem('highlevel-design-mode') || 'light',
      chrome: sessionStorage.getItem('highlevel-page-chrome') !== 'off',
      range: null, as: null, record: null, tabs: {}, keys: {}, loading: {}, armed: null,
      list: null, comps: null, shown: null, data: null,
    };
  }
  return S.pg;
}

/// True for a page anyone opens, signed in or not.
const opensForAnyone = (page) => (page.allow || []).includes('public');

/// Where a page's link is: the app's sidebar, or, for a page open to anyone,
/// the header those pages share.
const navWord = (page) => (opensForAnyone(page) ? t('In the header of the pages open to anyone') : t('In the sidebar'));

// ---------------------------------------------------------------- reading

/// Ask for what the view shows: once per revision of the entries, and again
/// when the page or what the preview is set to changes.
function syncPages() {
  const P = pg();
  load('list', S.rev, () => tool('page_list'), (r) => { P.list = r.ok ? r.data.pages : []; P.listError = r.ok ? null : r.text; });
  load('comps', 'once', () => tool('components'), (r) => { P.comps = r.ok ? r.data.components : []; });
  if (!P.list) return;
  if (!P.loading.list && !P.list.some((p) => p.name === P.name)) {
    P.name = (P.list.find((p) => p.view === 'custom') || P.list[0] || {}).name || null;
    P.sel = null;
  }
  if (!P.name) return;
  load('shown', S.rev + '|' + P.name, () => tool('page_show', { name: P.name }), (r) => {
    P.shown = r.ok ? r.data.page : null;
    P.showError = r.ok ? null : problems(r)[0].text;
    if (P.sel && !nodes().some((n) => n.id === P.sel)) { P.sel = null; P.draft = {}; P.text = {}; P.bad = {}; }
    chooseAdded();
  });
  const args = { name: P.name };
  if (P.range) args.range = P.range;
  if (P.as) args.as = P.as;
  if (P.record) args.record = String(P.record);
  load('data', S.rev + '|' + JSON.stringify(args), () => tool('page_data', args), (r) => {
    P.data = r.ok ? r.data : null;
    P.dataError = r.ok ? null : problems(r)[0].text;
  });
}

function load(slot, key, ask, done) {
  const P = pg();
  if (P.keys[slot] === key) return;
  P.keys[slot] = key;
  P.loading[slot] = true;
  const settle = (r) => {
    if (P.keys[slot] !== key) return;
    P.loading[slot] = false;
    done(r);
    if (S.view === 'pages' && !S.wizard) render();
  };
  ask().then(settle, () => settle({ ok: false, text: t('The console is not answering.') }));
}

const currentPage = () => { const P = pg(); return (P.list || []).find((p) => p.name === P.name) || null; };
const shownFor = () => { const P = pg(); return P.shown && P.shown.name === P.name ? P.shown : null; };
const dataFor = () => { const P = pg(); return P.data && P.data.page === P.name ? P.data : null; };
const component = (type) => (pg().comps || []).find((c) => c.name === type);

/// The page's entry as written, if it has one: a model's page has none
/// until one of its blocks is changed.
function pageEntry(page) {
  if (!page) return null;
  const found = S.entries.find((e) => e.entry.kind === 'page' && (page.view === 'custom'
    ? !e.entry.resource && e.entry.name === page.name
    : e.entry.resource === page.model && e.entry.view === page.view));
  return found ? found.entry : null;
}

/// Every block of the page, in the order the outline lists them, each with
/// the props it is written with (`raw`) beside the props it is drawn with.
function nodes() {
  const shown = shownFor();
  if (!shown) return [];
  const entry = pageEntry(currentPage());
  const out = [];
  const walk = (list, raw, parent, tab, depth) => list.forEach((b, i) => {
    const r = raw && raw[i] && raw[i].type === b.type ? raw[i] : null;
    const node = { id: b.id, type: b.type, shown: b, raw: r, parent, tab, depth, index: i, list };
    out.push(node);
    if (b.type === 'tabs') {
      (b.tabs || []).forEach((t, ti) => walk(t.blocks || [], r && r.tabs && r.tabs[ti] && r.tabs[ti].blocks, node, t.label, depth + 1));
    } else if (Array.isArray(b.blocks)) {
      walk(b.blocks, r && r.blocks, node, null, depth + 1);
    }
  });
  walk(shown.blocks || [], entry && entry.blocks, null, null, 0);
  return out;
}

const nodeOf = (id) => nodes().find((n) => n.id === id) || null;

// ---------------------------------------------------------------- changing

/// Open a page, at one of its records when `record` is given.
function pickPage(name, record = null) {
  const P = pg();
  if (P.name === name) {
    if (record != null && P.record !== record) { P.record = record; render(); }
    return;
  }
  P.name = name;
  P.sel = null; P.draft = {}; P.text = {}; P.bad = {}; P.record = record; P.range = null; P.armed = null;
  sessionStorage.setItem('highlevel-page', name);
  render();
}

async function pickBlock(id) {
  const P = pg();
  if (P.sel === id) return;
  if (Object.keys(P.draft).length && !await ask(t('Leave the changes to {block} unsaved?', { block: P.sel }), { yes: t('Leave them'), no: t('Keep editing') })) return;
  P.sel = id; P.draft = {}; P.text = {}; P.bad = {}; P.armed = null;
  render();
  const inspect = root.querySelector('.pg-inspect');
  if (inspect) inspect.scrollTop = 0;
  const row = root.querySelector('.pg-row.on');
  if (row) row.scrollIntoView({ block: 'nearest' });
  const shown = root.querySelector('.pv-block.on');
  if (shown) shown.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
}

/// A prop as the block is written with it, or as the draft changes it.
function draftAt(node, name) {
  const P = pg();
  if (Object.prototype.hasOwnProperty.call(P.draft, name)) return P.draft[name] === null ? { set: false } : { set: true, value: P.draft[name] };
  return node.raw && node.raw[name] !== undefined ? { set: true, value: node.raw[name] } : { set: false };
}

function setDraft(node, name, value) {
  const P = pg();
  const written = node.raw ? node.raw[name] : undefined;
  if (value === undefined) {
    if (written !== undefined) P.draft[name] = null;
    else delete P.draft[name];
  } else if (written !== undefined && JSON.stringify(written) === JSON.stringify(value)) {
    delete P.draft[name];
  } else {
    P.draft[name] = value;
  }
}

const dirty = () => Object.keys(pg().draft).length > 0;

function saveBlock() {
  const P = pg();
  if (!dirty() || Object.values(P.bad).some(Boolean)) return;
  const props = Object.entries(P.draft).map(([k, v]) => k + '=' + (v === null ? 'null' : JSON.stringify(v)));
  act(tool('change_block', { page: P.name, id: P.sel, props }), () => { P.draft = {}; P.text = {}; P.bad = {}; });
}

function discardBlock() {
  const P = pg();
  P.draft = {}; P.text = {}; P.bad = {};
  render();
}

function moveBlock(id, where) {
  const P = pg();
  act(tool('change_block', { page: P.name, id, ...where }), () => { P.sel = id; });
}

function removeBlock(id) {
  const P = pg();
  if (P.armed !== 'block:' + id) { P.armed = 'block:' + id; render(); return; }
  act(tool('remove', { what: 'block', names: [P.name, id] }), () => { P.sel = null; P.draft = {}; P.armed = null; });
}

/// Where a block goes when it moves one place up or down among its siblings.
function stepOf(node, by) {
  const next = node.list[node.index + by];
  if (!next) return null;
  return by < 0 ? { before: next.id } : null;
}

function moveUp(node) {
  const where = stepOf(node, -1);
  if (where) moveBlock(node.id, where);
}

/// Down one: the block after it moves before it.
function moveDown(node) {
  const next = node.list[node.index + 1];
  if (next) moveBlock(next.id, { before: node.id });
}

/// Where "after this block" is, as a move says it.
function afterOf(node) {
  const next = node.list[node.index + 1];
  if (next) return { before: next.id };
  if (!node.parent) return { last: true };
  return node.tab != null ? { into: node.parent.id, tab: node.tab } : { into: node.parent.id };
}

// ---------------------------------------------------------------- the rail

function PagesRail() {
  syncPages();
  const P = pg();
  const list = P.list || [];
  const custom = list.filter((p) => p.view === 'custom');
  const byModel = {};
  for (const p of list.filter((x) => x.view !== 'custom')) (byModel[p.model] = byModel[p.model] || []).push(p);
  const link = (p, label, sub) => h('button', {
    class: 'rail-link pg-link' + (p.name === P.name ? ' on' : '') + (p.written ? ' written' : ''),
    title: p.written ? t('Its blocks are written in an entry') : t('Its default blocks'),
    'data-page': p.name,
    onclick: () => pickPage(p.name),
  }, h('span', {}, label), h('span', { class: 'sub mono' }, sub));
  return h('nav', { class: 'rail rail-pages' },
    h('div', { class: 'rail-head' }, t('Pages'), h('button', { class: 'add', title: t('Add a page'), onclick: () => openPanel('page-new') }, '+')),
    P.list === null
      ? h('p', { class: 'rail-note muted' }, t('Reading…'))
      : custom.length ? custom.map((p) => link(p, p.title, p.url)) : h('p', { class: 'rail-note muted' }, t('None yet.')),
    Object.keys(byModel).length > 0 && h('div', { class: 'rail-head' }, t('Resources')),
    Object.entries(byModel).map(([model, views]) => [
      h('div', { class: 'rail-domain' }, Many(model)),
      views.map((p) => link(p, VIEW_WORD[p.view] || p.view, t.n(p.blocks, '{n} block', '{n} blocks'))),
    ]),
    h('div', { class: 'rail-foot' },
      h('button', { class: 'rail-link', onclick: () => openPanel('page-new') }, t('Add a page')),
      h('button', { class: 'rail-link', onclick: () => switchView('design') }, t('Design tokens'))));
}

// ---------------------------------------------------------------- the view

function Pages() {
  syncPages();
  syncDesign();
  const P = pg();
  const page = currentPage();
  if (P.list && !page) {
    return h('main', { class: 'pg pg-none' },
      h('div', { class: 'pg-empty' },
        h('h1', {}, t('No pages yet')),
        h('p', { class: 'muted' }, t('A model has its pages already: a list, a form to make one, and a page for each record. Add a model, or a page of your own.')),
        button(t('Add a page'), () => openPanel('page-new'), 'primary')));
  }
  if (!page) return h('main', { class: 'pg' }, h('p', { class: 'loading' }, t('Reading the pages…')));
  const data = dataFor();
  return h('main', { class: 'pg', 'data-view': 'pages' },
    h('header', { class: 'pg-top' },
      h('div', { class: 'pg-title' },
        h('h1', {}, (data && data.title) || page.title),
        h('p', {},
          h('span', { class: 'mono' }, data && data.url ? data.url : page.url),
          h('span', { class: 'muted' }, page.view === 'custom' ? t('A page of its own') : t('{view} of {models}', { view: VIEW_WORD[page.view] || page.view, models: many(page.model) })),
          opensForAnyone(page)
            ? h('span', { class: 'muted' }, t('Opens for anyone, signed in or not'))
            : data && data.for && h('span', { class: 'muted' }, t('Opens for {who}', { who: h('code', {}, data.for) })))),
      h('div', { class: 'pg-actions' },
        page.view === 'custom'
          ? button(P.armed === 'page' ? t('Remove {name}?', { name: page.name }) : t('Remove page'), () => {
            if (P.armed !== 'page') { P.armed = 'page'; render(); return; }
            act(tool('remove', { what: 'page', names: [page.name] }), () => { P.name = null; P.sel = null; P.armed = null; });
          }, 'danger')
          : page.written
            ? button(P.armed === 'page' ? t('Put the defaults back?') : t('Reset to default'), () => {
              if (P.armed !== 'page') { P.armed = 'page'; render(); return; }
              act(tool('remove', { what: 'page', names: [page.name] }), () => { P.sel = null; P.armed = null; });
            }, P.armed === 'page' ? 'danger' : '', { title: t('Its entry goes, and the page draws its default blocks again') })
            : h('span', { class: 'pg-note' }, t('Its default blocks: the first change writes them out')))),
    h('div', { class: 'pg-split' },
      h('section', { class: 'pg-side' + (P.sel ? ' choosing' : '') }, Outline(), Inspector()),
      h('section', { class: 'pg-stage' }, StageBar(page, data), PagePreview(page, data))));
}

// ---------------------------------------------------------------- outline

function Outline() {
  const P = pg();
  const shown = shownFor();
  if (P.showError) return h('div', { class: 'pg-outline' }, h('p', { class: 'refused' }, P.showError));
  if (!shown) return h('div', { class: 'pg-outline' }, h('p', { class: 'muted pg-pad' }, t('Reading…')));
  const all = nodes();
  const rows = [];
  const addRow = (depth, label, place) => h('button', {
    class: 'pg-add', style: '--depth:' + depth, onclick: () => openPanel('page-block', { page: P.name, place }),
    ondragover: (e) => { if (dragging()) { e.preventDefault(); e.currentTarget.classList.add('drop-in'); } },
    ondragleave: (e) => e.currentTarget.classList.remove('drop-in'),
    ondrop: (e) => { e.preventDefault(); const id = dragging(); if (id) moveBlock(id, place); },
  }, h('span', { class: 'pg-plus' }, '+'), label);
  const walk = (list, depth, parent, tab) => {
    for (const b of list) {
      const node = all.find((n) => n.id === b.id);
      rows.push(OutlineRow(node));
      if (b.type === 'tabs') {
        for (const tab of b.tabs || []) {
          rows.push(h('div', { class: 'pg-tab', style: '--depth:' + (depth + 1) }, tab.label));
          walk(tab.blocks || [], depth + 2, node, tab.label);
          rows.push(addRow(depth + 2, t('Add to {tab}', { tab: tab.label }), { into: b.id, tab: tab.label }));
        }
      } else if (Array.isArray(b.blocks)) {
        walk(b.blocks, depth + 1, node, null);
        rows.push(addRow(depth + 1, t('Add into {block}', { block: b.id }), { into: b.id }));
      }
    }
  };
  walk(shown.blocks || [], 0, null, null);
  return h('div', { class: 'pg-outline' },
    h('div', { class: 'pg-outline-head' },
      h('h2', {}, t('Blocks')), h('span', { class: 'muted' }, all.length),
      button(t('Add a block'), () => openPanel('page-block', { page: P.name, place: { last: true } }), 'small')),
    h('div', { class: 'pg-rows', role: 'tree', 'aria-label': t('Blocks') }, rows),
    addRow(0, t('Add at the end of the page'), { last: true }));
}

let dragId = null;
const dragging = () => dragId;

function OutlineRow(node) {
  const P = pg();
  const b = node.shown;
  const holds = b.type === 'grid' || b.type === 'section';
  const at = (e) => {
    const box = e.currentTarget.getBoundingClientRect();
    const y = (e.clientY - box.top) / box.height;
    if (holds && y > 0.3 && y < 0.7) return 'in';
    return y < 0.5 ? 'before' : 'after';
  };
  const clear = (el) => el.classList.remove('drop-before', 'drop-after', 'drop-in');
  return h('div', {
    class: 'pg-row' + (P.sel === node.id ? ' on' : '') + (dataFor() && hiddenWhy(node.id) ? ' hidden-row' : ''),
    role: 'treeitem', 'aria-selected': P.sel === node.id ? 'true' : 'false', tabindex: 0,
    style: '--depth:' + node.depth, draggable: 'true', 'data-id': node.id,
    onclick: () => pickBlock(node.id),
    onkeydown: (e) => {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pickBlock(node.id); }
      if (e.altKey && e.key === 'ArrowUp') { e.preventDefault(); moveUp(node); }
      if (e.altKey && e.key === 'ArrowDown') { e.preventDefault(); moveDown(node); }
    },
    ondragstart: (e) => { dragId = node.id; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', node.id); e.currentTarget.classList.add('dragged'); },
    ondragend: (e) => { dragId = null; e.currentTarget.classList.remove('dragged'); root.querySelectorAll('.drop-before, .drop-after, .drop-in').forEach(clear); },
    ondragover: (e) => {
      if (!dragId || dragId === node.id) return;
      e.preventDefault();
      clear(e.currentTarget);
      e.currentTarget.classList.add('drop-' + at(e));
    },
    ondragleave: (e) => clear(e.currentTarget),
    ondrop: (e) => {
      e.preventDefault();
      const id = dragId;
      const where = at(e);
      clear(e.currentTarget);
      if (!id || id === node.id) return;
      if (where === 'in') moveBlock(id, { into: node.id });
      else if (where === 'before') moveBlock(id, { before: node.id });
      else {
        const after = afterOf(node);
        if (after.before !== id) moveBlock(id, after);
      }
    },
  },
  h('span', { class: 'pg-glyph', 'aria-hidden': 'true' }, Glyph(b.type)),
  h('span', { class: 'pg-what' }, h('span', { class: 'pg-type' }, b.type), blockSummary(b) && h('span', { class: 'pg-sum' }, blockSummary(b))),
  h('span', { class: 'pg-id mono' }, node.id));
}

/// What a block is, in a few words, for the outline.
// The header's buttons as the app orders them: the rest, then the one that
// leads, then delete, in a menu of its own beside other buttons.
function pvButtons(buttons) {
  const lead = buttons.find((x) => x.kind === 'create') || (buttons.length === 1 && buttons[0].kind === 'endpoint' ? buttons[0] : null);
  const place = (x) => (x.kind === 'delete' ? 2 : x === lead ? 1 : 0);
  return [...buttons].sort((a, c) => place(a) - place(c)).map((x) => {
    if (x.kind === 'delete' && buttons.length > 1) return h('span', { class: 'pv-btn outline', title: t('{label} is in this menu', { label: String(x.label) }) }, '⋯');
    const cls = x === lead ? 'primary' : x.kind === 'delete' ? 'outline danger' : 'outline';
    const icon = buttonIcon(x);
    return h('span', { class: 'pv-btn ' + cls, 'data-button': x.key }, PageIcon(icon), x.kind === 'create' && !icon ? '+ ' + x.label : x.label);
  });
}

/// The icon a button is drawn with: its endpoint's, or the standard action's.
function buttonIcon(x) {
  if (x.kind === 'endpoint' && x.model && x.endpoint) return slotIcon(x.model + '.' + x.endpoint);
  if (x.kind === 'create' || x.kind === 'delete') return actionIcon(x.kind);
  return null;
}

function blockSummary(b) {
  const named = b.title || b.label;
  if (b.type === 'header') return named || '';
  if (b.type === 'text') return String(b.body || '').split('\n')[0].slice(0, 60);
  if (b.type === 'grid') return t.n(b.columns || 2, '{n} column', '{n} columns');
  if (b.type === 'tabs') return t.join((b.tabs || []).map((tab) => tab.label));
  if (b.type === 'action') return named || b.endpoint;
  if (b.type === 'custom') return b.component || '';
  if (b.type === 'form') return named || (b.mode === 'update' ? t('Change {model}', { model: lower(b.model || '') }) : t('New {model}', { model: lower(b.model || '') }));
  if (named) return named;
  if (b.model) return many(b.model);
  return '';
}

/// A small drawing of what each component is, in the outline.
function Glyph(type) {
  const s = (d) => {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('width', '16');
    svg.setAttribute('height', '16');
    svg.innerHTML = d;
    return svg;
  };
  const line = 'fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"';
  const paths = {
    header: `<path ${line} d="M2.5 4.5h8M2.5 8h11M2.5 11.5h6"/>`,
    text: `<path ${line} d="M2.5 4h11M2.5 7h11M2.5 10h11M2.5 13h6"/>`,
    callout: `<rect ${line} x="2" y="3" width="12" height="10" rx="2"/><path ${line} d="M8 6v3M8 11v.01"/>`,
    grid: `<rect ${line} x="2" y="2.5" width="5" height="5" rx="1"/><rect ${line} x="9" y="2.5" width="5" height="5" rx="1"/><rect ${line} x="2" y="9.5" width="5" height="4" rx="1"/><rect ${line} x="9" y="9.5" width="5" height="4" rx="1"/>`,
    section: `<path ${line} d="M2.5 3.5h7"/><rect ${line} x="2" y="6.5" width="12" height="7" rx="1.5"/>`,
    tabs: `<path ${line} d="M2 13.5V5.5h4V3h4v2.5h4v8z"/>`,
    divider: `<path ${line} d="M2 8h12"/>`,
    stat: `<path ${line} d="M3 13V9M6.5 13V5M10 13V7.5M13.5 13V3"/>`,
    chart: `<path ${line} d="M2 13.5h12M3.5 11l3-3.5 2.5 2 4-5"/>`,
    table: `<rect ${line} x="2" y="3" width="12" height="10" rx="1.5"/><path ${line} d="M2 6.5h12M2 10h12M6.5 6.5V13"/>`,
    list: `<path ${line} d="M5.5 4h8M5.5 8h8M5.5 12h8M2.5 4h.01M2.5 8h.01M2.5 12h.01"/>`,
    kanban: `<rect ${line} x="2" y="2.5" width="3.5" height="11" rx="1"/><rect ${line} x="6.25" y="2.5" width="3.5" height="7" rx="1"/><rect ${line} x="10.5" y="2.5" width="3.5" height="9" rx="1"/>`,
    timeline: `<path ${line} d="M4 2.5v11M4 4.5h.01M4 8h.01M4 11.5h.01M7 4.5h6.5M7 8h5M7 11.5h6"/>`,
    progress: `<rect ${line} x="2" y="6" width="12" height="4" rx="2"/><path fill="currentColor" d="M3 7h6v2H3z"/>`,
    details: `<path ${line} d="M2.5 4h4M9 4h4.5M2.5 8h4M9 8h4.5M2.5 12h4M9 12h3"/>`,
    form: `<rect ${line} x="2" y="2.5" width="12" height="4" rx="1"/><rect ${line} x="2" y="9" width="12" height="4.5" rx="1"/>`,
    action: `<path ${line} d="M6 3.5 11.5 8 6 12.5z"/>`,
    custom: `<path ${line} d="M5.5 4.5 2.5 8l3 3.5M10.5 4.5l3 3.5-3 3.5"/>`,
  };
  return s(paths[type] || `<rect ${line} x="2.5" y="2.5" width="11" height="11" rx="2"/>`);
}

// ---------------------------------------------------------------- inspector

function Inspector() {
  const P = pg();
  if (!P.sel) {
    return h('div', { class: 'pg-inspect pg-inspect-none' },
      h('p', { class: 'muted' }, t('Choose a block, here or in the page, to set its props. Drag one to move it; Alt+↑ and Alt+↓ move the one chosen.')));
  }
  const node = nodeOf(P.sel);
  const comp = node && component(node.type);
  if (!node || !comp) return h('div', { class: 'pg-inspect' }, h('p', { class: 'muted' }, t('Reading…')));
  const page = currentPage();
  const model = (draftAt(node, 'model').value) || node.shown.model || (page && page.model) || null;
  const ctx = {
    key: node.id,
    type: node.type,
    model,
    pageModel: page && page.view !== 'custom' ? page.model : null,
    at: (name) => draftAt(node, name),
    effective: (name) => effectiveOf(comp, node.shown, name),
    set: (name, value, redraw) => { setDraft(node, name, value); if (redraw) render(); else touchSave(); },
    redraw: render,
    reset: (name) => { setDraft(node, name, undefined); delete P.text[name]; P.bad[name] = false; render(); },
    text: P.text,
    bad: P.bad,
    tabsOf: () => (node.raw && node.raw.tabs) || node.shown.tabs || [],
  };
  const armed = P.armed === 'block:' + node.id;
  const containers = nodes().filter((n) => HOLDS.includes(n.type) && n.id !== node.id && !within(n, node));
  const intoOptions = [['', t('Move to…')]];
  if (node.parent) intoOptions.push(['before:' + node.parent.id, t('Out of {block}', { block: node.parent.id })]);
  if (node.parent || node.index < node.list.length - 1) intoOptions.push(['last', t('The end of the page')]);
  for (const c of containers) {
    if (c.type === 'tabs') for (const tab of c.shown.tabs || []) intoOptions.push(['tab:' + c.id + ':' + tab.label, t('The tab {tab} of {block}', { tab: tab.label, block: c.id })]);
    else intoOptions.push(['into:' + c.id, t('Into {block} ({type})', { block: c.id, type: c.type })]);
  }
  return h('div', { class: 'pg-inspect' },
    h('header', { class: 'pg-inspect-head' },
      h('div', {},
        h('h2', {}, title(node.type), h('span', { class: 'mono muted' }, node.id)),
        h('p', { class: 'pg-about' }, About(t.sent(comp.about)))),
      h('div', { class: 'pg-tools' },
        h('button', { class: 'x', title: t('Move up (Alt+↑)'), 'aria-label': t('Move up'), disabled: node.index === 0, onclick: () => moveUp(node) }, '↑'),
        h('button', { class: 'x', title: t('Move down (Alt+↓)'), 'aria-label': t('Move down'), disabled: node.index === node.list.length - 1, onclick: () => moveDown(node) }, '↓'),
        intoOptions.length > 1 && select('', intoOptions, (v) => {
          if (v === 'last') moveBlock(node.id, { last: true });
          else if (v.startsWith('before:')) moveBlock(node.id, { before: v.slice(7) });
          else if (v.startsWith('into:')) moveBlock(node.id, { into: v.slice(5) });
          else if (v.startsWith('tab:')) { const [, into, ...label] = v.split(':'); moveBlock(node.id, { into, tab: label.join(':') }); }
        }, { class: 'pg-move', 'aria-label': t('Move to') }),
        h('button', { class: 'btn small danger', onclick: () => removeBlock(node.id) }, armed ? t('Remove it and what is in it?') : t('Remove')))),
    PropsForm(comp, ctx),
    h('div', { class: 'pg-save' + (dirty() ? ' dirty' : '') },
      h('span', { class: 'muted pg-save-note' }, dirty() ? changedWords() : t('Saved')),
      button(t('Discard'), discardBlock, 'small pg-discard', { disabled: !dirty() }),
      button(t('Save'), saveBlock, 'small primary pg-commit', { disabled: !dirty() || Object.values(P.bad).some(Boolean) })),
    h('div', { class: 'error-slot' }),
    Reads(node));
}

const within = (n, ancestor) => { for (let p = n.parent; p; p = p.parent) if (p.id === ancestor.id) return true; return false; };

function changedWords() {
  const keys = Object.keys(pg().draft);
  return t('Changed: {props}', { props: t.join(keys.map(words)) });
}

/// Keep the save bar in step while a prop is typed, without drawing again.
function touchSave() {
  const P = pg();
  const bar = root.querySelector('.pg-save');
  if (!bar) return;
  bar.classList.toggle('dirty', dirty());
  bar.querySelector('.pg-save-note').textContent = dirty() ? changedWords() : t('Saved');
  bar.querySelector('.pg-discard').disabled = !dirty();
  bar.querySelector('.pg-commit').disabled = !dirty() || Object.values(P.bad).some(Boolean);
  for (const [name, bad] of Object.entries(P.bad)) {
    const row = root.querySelector('.pg-prop[data-prop="' + name + '"]');
    if (row) row.classList.toggle('bad', !!bad);
  }
}

/// Text with `code` in it, as the catalog writes its help.
function About(text) {
  return String(text || '').split('`').map((part, i) => (i % 2 ? h('code', {}, part) : part));
}

/// What a block does with a prop it does not set: as the page draws it.
function effectiveOf(comp, shown, name) {
  const v = shown ? shown[name] : undefined;
  const p = comp.props.find((x) => x.name === name) || {};
  if (v === undefined || v === null) {
    if (p.type === 'boolean') return p.default === 'true';
    return p.default;
  }
  if (p.type === 'field') return typeof v === 'object' ? v.key : v;
  if (p.type === 'fields') {
    // A form's fields are drawn by column (`customer_id`); the entry names the field.
    const named = (x) => (x.kind === 'belongs_to' && x.name ? x.name.replace(/_id$/, '') : x.name);
    return Array.isArray(v) ? v.map((x) => (typeof x === 'object' ? x.key || named(x) : x)) : v;
  }
  if (p.type === 'boolean') return !!v;
  if (p.type === 'buttons') return Array.isArray(v) ? v.map((x) => (typeof x === 'object' ? x.key || x.label : x)) : v;
  if (p.type === 'actions') return Array.isArray(v) ? v.filter((x) => typeof x !== 'object' || x.kind !== 'set').map((x) => (typeof x === 'object' ? x.key : x)) : v;
  if (p.type === 'columns') return Array.isArray(v) ? v.map((x) => (typeof x === 'object' && x ? x.field || x.key : x)) : v;
  return v;
}

// ---------------------------------------------------------------- props

function PropsForm(comp, ctx) {
  const props = comp.props.filter((p) => p.type !== 'blocks');
  if (!props.length) return h('p', { class: 'muted pg-pad' }, t('It has no props.'));
  const ordered = [...props.filter((p) => p.required), ...props.filter((p) => !p.required)];
  return h('div', { class: 'pg-props' }, ordered.map((p) => PropRow(p, ctx)));
}

function PropRow(p, ctx) {
  const { set, value } = ctx.at(p.name);
  const eff = ctx.effective(p.name);
  return h('div', { class: 'pg-prop' + (set ? ' is-set' : '') + (ctx.bad[p.name] ? ' bad' : ''), 'data-prop': p.name },
    h('div', { class: 'pg-prop-head' },
      h('label', { for: 'pp-' + ctx.key + '-' + p.name }, title(p.name)),
      p.required && h('span', { class: 'pg-req' }, t('required')),
      set && !p.required && h('button', { type: 'button', class: 'pg-reset', title: t('Take it out: the default applies'), onclick: () => ctx.reset(p.name) }, t('Use the default'))),
    PropControl(p, set ? value : undefined, eff, ctx),
    p.about && h('p', { class: 'pg-about' }, About(t.sent(p.about))));
}

function PropControl(p, value, eff, ctx) {
  const id = 'pp-' + ctx.key + '-' + p.name;
  const focus = ctx.key + ':' + p.name;
  const plain = (v) => (v == null ? '' : typeof v === 'object' ? JSON.stringify(v) : String(v));
  switch (p.type) {
    case 'boolean': {
      const on = value !== undefined ? !!value : !!eff;
      return h('div', { class: 'pg-inline' },
        Switch(on, (v) => ctx.set(p.name, v, true), title(p.name), id, value === undefined),
        h('span', { class: 'muted' }, value === undefined ? (on ? t('Yes, the default') : t('No, the default')) : on ? t('Yes') : t('No')));
    }
    case 'choice':
      return Choice(value !== undefined ? value : eff, (p.values || []).map((v) => [v, RANGE_SAID[v] && p.name === 'range' ? RANGE_SAID[v] : title(v)]),
        (v) => ctx.set(p.name, v, true), title(p.name), value === undefined);
    case 'number':
      return h('input', { type: 'number', id, class: 'pg-num', value: value === undefined ? '' : value, placeholder: plain(eff), 'data-focus': focus,
        oninput: (e) => ctx.set(p.name, e.target.value === '' ? undefined : Number(e.target.value)), onkeydown: enterSaves(ctx) });
    case 'model': {
      const first = ctx.pageModel ? [['', t('{model}, the page’s', { model: ctx.pageModel })]] : [['', eff ? eff : t('Choose a model')]];
      return select(value || '', [...first, ...allModels().map((m) => [m, m])], (v) => ctx.set(p.name, v || undefined, true), { id });
    }
    case 'field':
      return select(value || '', [['', eff ? t('{field}, the default', { field: eff }) : t('None')], ...fieldPaths(ctx.model).map((f) => [f, f])], (v) => ctx.set(p.name, v || undefined, true), { id });
    case 'fields':
      return FieldChips(value, eff, ctx.type === 'form' ? storedFields(ctx.model).map((f) => f.name) : fieldPaths(ctx.model), (v) => ctx.set(p.name, v, true), id);
    case 'buttons':
      return FieldChips(value, eff, ['create', 'delete', ...endpointsOf(ctx.pageModel)], (v) => ctx.set(p.name, v, true), id);
    case 'measure':
      return Measure(value, eff, ctx, p, id);
    case 'sort':
      return Sort(value, eff, ctx, p, id);
    case 'endpoint':
      return select(value || '', [['', t('Choose an endpoint')], ...endpointsOf(ctx.pageModel, true).map((e) => [e, e])], (v) => ctx.set(p.name, v || undefined, true), { id });
    case 'tabs':
      return TabsEditor(value, ctx, p);
    case 'icon':
      return IconField({ key: 'block:' + ctx.key + ':' + p.name, id, current: value, redraw: ctx.redraw,
        onpick: (name) => ctx.set(p.name, name, true), ondefault: () => ctx.set(p.name, undefined, true) });
    case 'columns':
      return ColumnsEditor(value, eff, ctx, p, id);
    case 'views':
      return ViewsEditor(value, ctx, p);
    case 'actions': {
      // `false` turns them off; a list names them, in order.
      const off = value === false;
      const options = ['delete', ...recordEndpoints(ctx.model)];
      return h('div', { class: 'pg-stack' },
        h('div', { class: 'pg-inline' },
          Switch(!off, (on) => ctx.set(p.name, on ? undefined : false, true), title(p.name), id + '-on', value === undefined),
          h('span', { class: 'muted' }, off ? t('None') : value === undefined ? t('Every one the user may do, the default') : t('These'))),
        !off && FieldChips(Array.isArray(value) ? value : undefined, eff, options, (v) => ctx.set(p.name, v.length ? v : false, true), id));
    }
    case 'search': {
      const off = value === false;
      return h('div', { class: 'pg-stack' },
        h('div', { class: 'pg-inline' },
          Switch(!off, (on) => ctx.set(p.name, on ? undefined : false, true), title(p.name), id + '-on', value === undefined),
          h('span', { class: 'muted' }, off ? t('No search') : value === undefined || value === true ? t('Its text columns, the default') : t('These columns'))),
        !off && FieldChips(Array.isArray(value) ? value : undefined, Array.isArray(eff) ? eff : undefined, searchable(ctx.model), (v) => ctx.set(p.name, v.length ? v : true, true), id));
    }
    case 'ranges':
      return FieldChips(value, eff, RANGES, (v) => ctx.set(p.name, v.length ? v : undefined, true), id);
    case 'numbers': {
      const now = Array.isArray(value) ? value.join(', ') : '';
      return h('input', { type: 'text', id, value: now, placeholder: Array.isArray(eff) ? eff.join(', ') : '10, 25, 50, 100', 'data-focus': focus, spellcheck: 'false', autocomplete: 'off',
        oninput: (e) => {
          const t = e.target.value.trim();
          const list = t.split(/[\s,]+/).filter(Boolean).map(Number);
          ctx.set(p.name, t === '' ? undefined : list.every((n) => Number.isInteger(n)) ? list : t);
        }, onkeydown: enterSaves(ctx) });
    }
    case 'where':
    case 'widgets':
    case 'props':
      return JsonArea(p, value, eff, ctx, id, focus);
    case 'template':
    case 'text':
    default:
      if (p.name === 'body') {
        return h('textarea', { id, rows: 4, class: 'pg-text', 'data-focus': focus, placeholder: plain(eff), oninput: (e) => ctx.set(p.name, e.target.value === '' ? undefined : e.target.value) }, value || '');
      }
      return h('input', { type: 'text', id, value: value || '', placeholder: plain(eff), 'data-focus': focus, spellcheck: 'false', autocomplete: 'off',
        oninput: (e) => ctx.set(p.name, e.target.value === '' ? undefined : e.target.value), onkeydown: enterSaves(ctx) });
  }
}

const enterSaves = (ctx) => (e) => { if (e.key === 'Enter' && ctx.save !== false && S.view === 'pages' && !e.target.closest('.drawer')) { e.preventDefault(); saveBlock(); } };

/// `off`, when given, is why the switch cannot be pressed now.
function Switch(on, onchange, label, id, quiet, off) {
  return h('button', { type: 'button', id, role: 'switch', 'aria-checked': on ? 'true' : 'false', 'aria-label': label,
    class: 'pg-switch' + (quiet ? ' quiet' : ''), disabled: !!off, title: off || null, onclick: () => onchange(!on) }, h('i'));
}

/// Options are `[value, text]`, or `[value, text, why]` for one that
/// cannot be picked now, and why.
function Choice(value, options, onpick, label, quiet) {
  return h('div', { class: 'pg-seg' + (quiet ? ' quiet' : ''), role: 'radiogroup', 'aria-label': label },
    options.map(([v, text, off]) => {
      const on = String(v) === String(value);
      return h('button', { type: 'button', role: 'radio', 'aria-checked': on ? 'true' : 'false', class: on ? 'on' : '', disabled: !!off, title: off || null, onclick: () => onpick(v) }, text);
    }));
}

/// Fields in order, as chips: the ones the default uses until one changes.
function FieldChips(value, eff, options, onchange, id) {
  const own = Array.isArray(value);
  const list = own ? value : Array.isArray(eff) ? eff : [];
  const keyOf = (x) => (typeof x === 'object' && x ? x.key || x.label || x.to : x);
  const put = (next) => onchange(next);
  let dragAt = null;
  const left = options.filter((o) => !list.some((x) => keyOf(x) === o));
  return h('div', { class: 'pg-chips' + (own ? '' : ' quiet') },
    list.map((x, i) => h('span', {
      class: 'pg-chip', draggable: 'true',
      ondragstart: (e) => { dragAt = i; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', String(i)); e.stopPropagation(); },
      ondragover: (e) => { e.preventDefault(); e.stopPropagation(); },
      ondrop: (e) => {
        e.preventDefault(); e.stopPropagation();
        const from = dragAt !== null ? dragAt : Number(e.dataTransfer.getData('text/plain'));
        if (Number.isNaN(from) || from === i) return;
        const next = [...list];
        const [moved] = next.splice(from, 1);
        next.splice(i, 0, moved);
        put(next);
      },
    }, String(keyOf(x)), h('button', { type: 'button', class: 'pg-chip-x', 'aria-label': t('Take out {name}', { name: String(keyOf(x)) }), onclick: () => put(list.filter((_, j) => j !== i)) }, '×'))),
    left.length > 0 && select('', [['', list.length ? t('Add…') : t('Choose…')], ...left.map((o) => [o, o])], (v) => { if (v) put([...list, v]); }, { id, class: 'pg-chip-add' }),
    !own && list.length > 0 && h('span', { class: 'muted pg-chip-note' }, t('the default')));
}

function Measure(value, eff, ctx, p, id) {
  const now = String(value !== undefined ? value : eff || 'count');
  const [agg, field] = now.includes(':') ? now.split(':') : [now, ''];
  const numeric = numericFields(ctx.model);
  const put = (a, f) => ctx.set(p.name, a === 'count' ? 'count' : a + ':' + (f || numeric[0] || ''), true);
  return h('div', { class: 'pg-measure' },
    Choice(agg, PAGE_MEASURES.map((a) => [a, SUMS[a] || title(a)]), (a) => put(a, field), t('Measure'), value === undefined),
    agg !== 'count' && select(field, numeric.map((f) => [f, f]), (f) => put(agg, f), { id, 'aria-label': t('Of the field') }));
}

function Sort(value, eff, ctx, p, id) {
  const now = String(value !== undefined ? value : eff || '-created_at');
  const down = now.startsWith('-');
  const field = now.replace(/^-/, '');
  const put = (f, d) => ctx.set(p.name, (d ? '-' : '') + f, true);
  return h('div', { class: 'pg-inline' },
    select(field, fieldPaths(ctx.model).filter((f) => !f.includes('.')).map((f) => [f, f]), (f) => put(f, down), { id }),
    Choice(down ? 'down' : 'up', [['down', t('High to low')], ['up', t('Low to high')]], (d) => put(field, d === 'down'), t('Order'), value === undefined));
}

function TabsEditor(value, ctx, p) {
  const tabs = Array.isArray(value) ? value : ctx.tabsOf();
  const put = (next) => ctx.set(p.name, next, true);
  return h('div', { class: 'pg-tabs-edit' },
    tabs.map((tab, i) => h('div', { class: 'pg-inline' },
      h('input', { type: 'text', value: tab.label || '', 'aria-label': t('Tab {n}', { n: i + 1 }), 'data-focus': ctx.key + ':tab' + i,
        oninput: (e) => { const next = copy(tabs); next[i].label = e.target.value; ctx.set(p.name, next); } }),
      h('span', { class: 'muted pg-count' }, t.n((tab.blocks || []).length, '{n} block', '{n} blocks')),
      h('button', { type: 'button', class: 'x', disabled: (tab.blocks || []).length > 0, title: (tab.blocks || []).length ? t('Move its blocks out first') : t('Take the tab out'), onclick: () => put(tabs.filter((_, j) => j !== i)) }, '×'))),
    button(t('Add a tab'), () => put([...copy(tabs), { label: 'Tab ' + (tabs.length + 1), blocks: [] }]), 'small quiet'));
}

/// The kind of a field, or of a relation's field: `customer.name`.
function kindOf(model, path) {
  const [first, rest] = String(path).split(/\.(.*)/s);
  if (['id'].includes(first) && !rest) return 'integer';
  if (['created_at', 'updated_at'].includes(first) && !rest) return 'datetime';
  const f = storedFields(model).find((x) => x.name === first);
  if (!f) return null;
  if (rest) return f.type === 'belongs_to' && f.model ? kindOf(f.model, rest) : null;
  return f.type;
}

/// The columns a table can search: text, email and enum, its own or one relation away.
const searchable = (model) => fieldPaths(model).filter((f) => ['text', 'longtext', 'richtext', 'email', 'enum'].includes(kindOf(model, f)));

/// The endpoints run on one record of a model, which a table can run on its rows.
function recordEndpoints(model) {
  const out = [];
  for (const c of controllersOf(model)) for (const e of c.entry.endpoints || []) if ((e.on || 'record') === 'record' && !out.includes(e.name)) out.push(e.name);
  return out;
}

/// A table's columns, a row each: the field, its label, how it is shown,
/// what it sums up to, whether it starts hidden, whether it can be changed
/// in place. A column that says only its field stays a name.
function ColumnsEditor(value, eff, ctx, p, id) {
  const own = Array.isArray(value);
  const asObject = (x) => (typeof x === 'string' ? { field: x } : x && typeof x === 'object' ? { ...x, field: x.field || x.key } : { field: '' });
  // The default is what the page draws: its columns by key.
  const list = (own ? value : Array.isArray(eff) ? eff.map((c) => (typeof c === 'object' && c ? c.key || c.field : c)) : []).map(asObject);
  const plain = (c) => {
    const out = {};
    for (const [k, v] of Object.entries(c)) if (v !== undefined && v !== '' && v !== false) out[k] = v;
    return Object.keys(out).length === 1 && out.field ? out.field : out;
  };
  const put = (next) => ctx.set(p.name, next.map(plain), true);
  const change = (i, key, v) => { const next = list.map((c) => ({ ...c })); next[i][key] = v; put(next); };
  const move = (i, by) => { const next = [...list]; const [c] = next.splice(i, 1); next.splice(i + by, 0, c); put(next); };
  const shownAs = p.shown_as || {};
  const ways = (kind) => Object.entries(shownAs).filter(([, kinds]) => !kinds.length || kinds.includes(kind)).map(([name]) => name);
  const numeric = (kind) => ['integer', 'decimal', 'money'].includes(kind);
  const left = fieldPaths(ctx.model).filter((f) => !list.some((c) => c.field === f));
  return h('div', { class: 'pg-cols' + (own ? '' : ' quiet') },
    list.map((c, i) => {
      const kind = kindOf(ctx.model, c.field);
      const ownField = !String(c.field).includes('.');
      const sums = ownField && kind ? (p.summaries || []).filter((how) => how === 'count' || numeric(kind)) : [];
      const editable = ownField && (kind === 'enum' || kind === 'boolean');
      return h('div', { class: 'pg-col', 'data-col': c.field },
        h('div', { class: 'pg-inline' },
          h('code', { class: 'pg-col-field', title: kind ? c.field + ', ' + kind : t('{field}, not a field of {model}', { field: String(c.field), model: String(ctx.model) }) }, c.field),
          h('input', { type: 'text', value: c.label || '', placeholder: title(String(c.field).split('.').pop()), 'aria-label': t('Label of {field}', { field: String(c.field) }), 'data-focus': ctx.key + ':col' + i + ':label',
            oninput: (e) => { const next = list.map((x) => ({ ...x })); next[i].label = e.target.value || undefined; ctx.set(p.name, next.map(plain)); } }),
          h('button', { type: 'button', class: 'x', disabled: i === 0, 'aria-label': t('Move {field} up', { field: String(c.field) }), onclick: () => move(i, -1) }, '↑'),
          h('button', { type: 'button', class: 'x', disabled: i === list.length - 1, 'aria-label': t('Move {field} down', { field: String(c.field) }), onclick: () => move(i, 1) }, '↓'),
          h('button', { type: 'button', class: 'x', 'aria-label': t('Take out {name}', { name: String(c.field) }), onclick: () => put(list.filter((_, j) => j !== i)) }, '×')),
        h('div', { class: 'pg-inline pg-col-more' },
          kind && select(c.as || '', [['', t('Shown as its kind')], ...ways(kind).map((w) => [w, title(w)])], (v) => change(i, 'as', v || undefined), { 'aria-label': t('How {field} is shown', { field: String(c.field) }) }),
          sums.length > 0 && select(c.summary || '', [['', t('No total')], ...sums.map((w) => [w, SUMS[w] || title(w)])], (v) => change(i, 'summary', v || undefined), { 'aria-label': t('What {field} sums up to', { field: String(c.field) }) }),
          h('label', { class: 'pg-check' }, h('input', { type: 'checkbox', checked: !!c.hidden, onchange: (e) => change(i, 'hidden', e.target.checked || undefined) }), t('Hidden at first')),
          editable && h('label', { class: 'pg-check' }, h('input', { type: 'checkbox', checked: !!c.editable, onchange: (e) => change(i, 'editable', e.target.checked || undefined) }), t('Change in place'))));
    }),
    h('div', { class: 'pg-inline' },
      left.length > 0 && select('', [['', list.length ? t('Add a column…') : t('Choose columns…')], ...left.map((o) => [o, o])], (v) => { if (v) put([...list, { field: v }]); }, { id, class: 'pg-chip-add' }),
      !own && list.length > 0 && h('span', { class: 'muted pg-chip-note' }, t('the default'))));
}

/// A table's views: tabs over its records, each a label and a `where`.
function ViewsEditor(value, ctx, p) {
  const views = Array.isArray(value) ? value : [];
  const put = (next) => ctx.set(p.name, next.length ? next : undefined, true);
  return h('div', { class: 'pg-views' },
    views.map((v, i) => {
      const key = ctx.key + ':view' + i;
      const text = ctx.text[key] !== undefined ? ctx.text[key] : v.where ? JSON.stringify(v.where) : '';
      return h('div', { class: 'pg-inline pg-view' },
        h('input', { type: 'text', value: v.label || '', placeholder: t('Label'), 'aria-label': t('View {n}', { n: i + 1 }), 'data-focus': key + ':label',
          oninput: (e) => { const next = copy(views); next[i].label = e.target.value; ctx.set(p.name, next); } }),
        h('input', { type: 'text', class: 'mono', value: text, placeholder: '{"status": "paid"}', 'aria-label': t('Where of view {n}', { n: i + 1 }), 'data-focus': key + ':where', spellcheck: 'false',
          oninput: (e) => {
            ctx.text[key] = e.target.value;
            try {
              const where = e.target.value.trim() ? JSON.parse(e.target.value) : undefined;
              const next = copy(views);
              next[i].where = where;
              delete ctx.text[key];
              ctx.set(p.name, next);
            } catch { /* kept as typed until it reads */ }
          } }),
        h('button', { type: 'button', class: 'x', 'aria-label': v.label ? t('Take out {name}', { name: String(v.label) }) : t('Take out this view'), onclick: () => put(views.filter((_, j) => j !== i)) }, '×'));
    }),
    button(t('Add a view'), () => put([...copy(views), { label: 'View ' + (views.length + 1), where: {} }]), 'small quiet'),
    views.length > 0 && h('p', { class: 'muted pg-about' }, t('“All” comes first, before these.')));
}

function JsonArea(p, value, eff, ctx, id, focus) {
  const text = ctx.text[p.name] !== undefined ? ctx.text[p.name] : value === undefined ? '' : JSON.stringify(value);
  return h('textarea', {
    id, rows: 2, class: 'mono pg-json', spellcheck: 'false', 'data-focus': focus,
    placeholder: eff !== undefined && p.type !== 'props' ? JSON.stringify(eff) : p.type === 'where' ? '{"status": "paid"}' : p.type === 'props' ? '{"region": "emea"}' : '{}',
    oninput: (e) => {
      const t = e.target.value;
      ctx.text[p.name] = t;
      if (t.trim() === '') { ctx.bad[p.name] = false; ctx.set(p.name, undefined); return; }
      try { ctx.bad[p.name] = false; ctx.set(p.name, JSON.parse(t)); } catch (err) { ctx.bad[p.name] = true; ctx.set(p.name, value); }
    },
  }, text);
}

const allModels = () => { const names = modelNames(); return names.includes('User') ? names : [...names, 'User']; };

/// What a field prop can name: the model's own fields, and one step into
/// each record it belongs to.
function fieldPaths(model) {
  if (!model) return [];
  const out = ['id'];
  for (const f of storedFields(model)) {
    out.push(f.name);
    if (f.type === 'belongs_to' && f.model) {
      for (const g of storedFields(f.model)) if (g.type !== 'belongs_to') out.push(f.name + '.' + g.name);
    }
  }
  out.push('created_at', 'updated_at');
  return [...new Set(out)];
}

const numericFields = (model) => (model ? storedFields(model).filter((f) => ['integer', 'decimal', 'money'].includes(f.type)).map((f) => f.name) : []);

/// The endpoints a button or an action block can name: the page's model's
/// by name, another model's as `Model.name`.
function endpointsOf(model, all) {
  const out = [];
  for (const c of ofKind('controller')) {
    for (const e of c.entry.endpoints || []) {
      const name = c.entry.model === model ? e.name : c.entry.model + '.' + e.name;
      if ((all || c.entry.model === model) && !out.includes(name)) out.push(name);
    }
  }
  return out;
}

// ---------------------------------------------------------------- reads

function hiddenWhy(id) {
  const data = dataFor();
  const b = data && data.blocks && data.blocks[id];
  return b && b.hidden ? b.hidden : null;
}

/// What the block reads, as the dry run gives it.
function Reads(node) {
  const comp = component(node.type);
  if (!comp || !comp.server) return null;
  const P = pg();
  const data = dataFor();
  const b = data && data.blocks ? data.blocks[node.id] : null;
  let line;
  if (P.dataError) line = h('p', { class: 'refused' }, P.dataError);
  else if (!data) line = h('p', { class: 'muted' }, t('Reading…'));
  else if (!data.opens) line = h('p', {}, data.as ? t('The page does not open for {name}: {why}.', { name: String(data.as.name), why: String(data.why) }) : t('The page does not open for a guest: {why}.', { why: String(data.why) }));
  else if (!b) line = h('p', { class: 'muted' }, t('Not read.'));
  else if (b.hidden) line = h('p', {}, data.as ? t('Hidden from {name}: {why}.', { name: String(data.as.name), why: String(b.hidden) }) : t('Hidden from a guest: {why}.', { why: String(b.hidden) }));
  else if (b.error) line = h('p', { class: 'refused' }, b.error);
  else line = h('p', {}, readsLine(node.shown, b.data || {}));
  return h('div', { class: 'pg-reads' },
    h('h3', {}, t('What it reads')),
    line,
    b && b.data && h('details', { class: 'pg-raw' }, h('summary', {}, t('As the page receives it')), h('pre', { class: 'mono' }, JSON.stringify(b.data, null, 1))));
}

function readsLine(shown, d) {
  const over = d.range && d.range !== 'all' ? String(OVER[d.range] || d.range) : '';
  switch (shown.type) {
    case 'stat': {
      const value = pvNumber(d.value, shown.format);
      if (d.previous == null) return over ? t('{value}, {over}.', { value, over }) : t('{value}.', { value });
      const previous = pvNumber(d.previous, shown.format);
      const earlier = { '7d': t('the 7 days before'), '30d': t('the 30 days before'), '90d': t('the 90 days before'), '12m': t('the 12 months before'), mtd: t('the same days last month'), qtd: t('the same days last quarter'), ytd: t('the same days last year') }[d.range] || t('the range before');
      const then = d.range === 'today' ? t('{previous} yesterday', { previous }) : t('{previous} in {earlier}', { previous, earlier });
      return over ? t('{value}, {over}; {then}.', { value, over, then }) : t('{value}; {then}.', { value, then });
    }
    case 'progress': {
      const value = pvNumber(d.value, shown.format);
      const target = pvNumber(d.target, shown.format);
      return over ? t('{value} of {target}, {over}.', { value, target, over }) : t('{value} of {target}.', { value, target });
    }
    case 'chart': {
      const k = (d.keys || []).length;
      const keys = d.unit === 'hour' ? t.n(k, '{n} hour', '{n} hours') : d.unit === 'day' ? t.n(k, '{n} day', '{n} days') : d.unit === 'week' ? t.n(k, '{n} week', '{n} weeks') : d.unit === 'month' ? t.n(k, '{n} month', '{n} months') : d.unit ? k + ' ' + plural(d.unit) : t.n(k, '{n} group', '{n} groups');
      const series = t.n((d.series || []).length, '{n} series', '{n} series');
      return over ? t('{keys}, {series}, {over}.', { keys, series, over }) : t('{keys}, {series}.', { keys, series });
    }
    case 'table': {
      const rows = t.n((d.rows || []).length, '{n} row on page {page} of {last}', '{n} rows on page {page} of {last}', { page: d.page || 1, last: d.last_page || 1 });
      const total = d.total || 0;
      return d.views ? t('{rows}, {total} in all; views {views}.', { rows, total, views: t.join(Object.entries(d.views).map(([k, n]) => k + ' ' + n)) }) : t('{rows}, {total} in all.', { rows, total });
    }
    case 'kanban': return t('{value}.', { value: t.join((d.lanes || []).map((l) => l.value + ' ' + l.count)) });
    default: return t.n((d.rows || []).length, '{n} record.', '{n} records.');
  }
}


// ---------------------------------------------------------------- the stage

function StageBar(page, data) {
  const P = pg();
  const shown = shownFor();
  const users = (data && data.scenario && data.scenario.users) || [];
  const count = data && data.scenario && page.model ? data.scenario.records[page.model] || 0 : 0;
  const rec = Number(P.record || (data && data.record && data.record.id) || 1);
  const stepRecord = (by) => { P.record = Math.min(Math.max(1, rec + by), Math.max(1, count)); render(); };
  return h('div', { class: 'pg-bar' },
    page.view === 'record' && h('div', { class: 'pg-stepper', role: 'group', 'aria-label': t('Record') },
      h('button', { type: 'button', class: 'x', 'aria-label': t('The record before'), disabled: rec <= 1, onclick: () => stepRecord(-1) }, '‹'),
      h('span', { class: 'pv-num' }, title(page.model) + ' ' + rec, count ? h('span', { class: 'muted' }, ' ', t('of {count}', { count })) : ''),
      h('button', { type: 'button', class: 'x', 'aria-label': t('The record after'), disabled: count && rec >= count, onclick: () => stepRecord(1) }, '›')),
    users.length > 0 && h('label', { class: 'pg-as' }, h('span', { class: 'muted' }, t('As')),
      select(P.as || (data && data.as ? String(data.as.id) : 'guest'), [...users.map((u) => [String(u.id), u.name]), ['guest', t('Nobody signed in')]], (v) => { P.as = v; render(); })),
    h('span', { class: 'pg-grow' }),
    (P.loading.data || P.loading.shown) && h('span', { class: 'muted pg-busy' }, t('Reading…')),
    data && data.scenario && h('span', { class: 'muted pg-sample', title: t('The preview reads made-up records: about a hundred of each model, made over the past year, most of them lately. Nothing is read from the app’s database.') },
      t('Sample records')),
    h('label', { class: 'pg-nav-switch' }, Switch(P.chrome !== false, (v) => { P.chrome = v; sessionStorage.setItem('highlevel-page-chrome', v ? 'on' : 'off'); render(); }, t('Navigation')), h('span', { class: 'muted' }, t('Navigation'))),
    Choice(pageMode(), [['light', t('Light')], ['dark', t('Dark'), shellLook().dark ? null : t('The app has no dark mode: see Design.')]], (m) => { P.mode = m; sessionStorage.setItem('highlevel-design-mode', m); render(); }, t('Mode')));
}

/// The mode the preview is drawn in: light, when the app has no dark mode.
const pageMode = () => (shellLook().dark ? pg().mode : 'light');

function PagePreview(page, data) {
  const P = pg();
  const shown = shownFor();
  if (!shown) return h('div', { class: 'pg-frame-wrap' });
  const ctx = { data: data || { blocks: {} }, record: data && data.record, page, shown };
  const blocks = shown.blocks || [];
  const rest = blocks.filter((b) => b.type !== 'header');
  const narrow = rest.length > 0 && rest.every((b) => b.type === 'form' || b.type === 'callout');
  let body;
  if (P.dataError) body = h('div', { class: 'pv-closed' }, P.dataError);
  else if (data && !data.opens) body = h('div', { class: 'pv-closed' }, h('b', {}, data.as ? t('This page does not open for {name}.', { name: String(data.as.name) }) : t('This page does not open for nobody signed in.')), h('span', {}, data.why ? t('Because {why}.', { why: String(data.why) }) : ''));
  else {
    body = h('div', { class: 'pv-page' + (narrow ? ' narrow' : '') }, blocks.map((b) => Block(b, ctx)),
      rest.length === 0 && h('button', { type: 'button', class: 'pv-add', onclick: (e) => { e.stopPropagation(); openPanel('page-block', { page: P.name, place: { last: true } }); } }, t('+ Add a block')));
  }
  const mode = pageMode();
  // The breadcrumbs as the app has them: `Orders / A-1001`, `Orders / New order`.
  const titled = page.view === 'custom' || page.view === 'create';
  const crumbs = (page.crumbs || [page.title]).map((c, i, all) => fill(titled && i === all.length - 1 ? shown.title || c : c, ctx.record).trim() || c);
  const onlook = () => { P.mode = mode === 'dark' ? 'light' : 'dark'; sessionStorage.setItem('highlevel-design-mode', P.mode); render(); };
  // A page open to anyone has a layout of its own: no sidebar, no account.
  const framed = P.chrome === false ? body : opensForAnyone(page)
    ? PublicShell({ main: body, mode, current: P.name, user: !!(data && data.as), onlook, onpick: (name) => pickPage(name),
      links: (P.list || []).filter((p) => p.view === 'custom' && p.nav && opensForAnyone(p)) })
    : AppShell({ scope: 'page', main: body, mode, current: P.name, crumbs, onpick: (item) => pickPage(item.page), onlook });
  return h('div', { class: 'pg-frame-wrap' },
    h('div', { class: 'pg-frame dz-' + mode, style: previewVars(mode), 'data-mode': mode, onclick: (e) => { if (!e.target.closest('.pv-block')) pickBlock(null); } },
      h('div', { class: 'pv-url' }, h('i'), h('i'), h('i'), h('span', { class: 'mono' }, (data && data.url) || page.url), data && data.as && h('span', { class: 'pv-who' }, data.as.name)),
      framed));
}

// ---------------------------------------------------------------- blocks, drawn

function Block(b, ctx) {
  const P = pg();
  const entry = ctx.data.blocks ? ctx.data.blocks[b.id] : null;
  const comp = component(b.type);
  let inner;
  if (entry && entry.hidden) inner = h('div', { class: 'pv-ghost' }, h('b', {}, b.title || b.label || b.id), h('span', {}, t('Hidden: {why}.', { why: String(entry.hidden) })));
  else if (entry && entry.error) inner = h('div', { class: 'pv-ghost bad' }, h('b', {}, b.title || b.label || b.id), h('span', {}, entry.error));
  else if (comp && comp.server && !entry && !Object.keys(ctx.data.blocks || {}).length) inner = h('div', { class: 'pv-card pv-wait' }, b.title || b.label || '');
  else inner = (DRAW[b.type] || DRAW.unknown)(b, (entry && entry.data) || {}, ctx);
  return h('div', {
    class: 'pv-block is-' + b.type + (P.sel === b.id ? ' on' : ''),
    'data-block': b.id,
    style: b.span ? 'grid-column: span ' + b.span : null,
    onclick: (e) => { e.stopPropagation(); pickBlock(b.id); },
  }, inner);
}

const fill = (text, record) => String(text || '').replace(/\{([a-z0-9_.]+)\}/gi, (all, path) => {
  if (!record) return all;
  const v = dig(record, path);
  return v == null ? '' : String(v);
});

function dig(row, path) {
  let v = row;
  for (const part of String(path).split('.')) {
    if (v == null) return null;
    v = v[part];
  }
  return v;
}

function pvNumber(v, format) {
  if (v == null || v === '') return '—';
  const n = Number(v);
  if (!Number.isFinite(n)) return String(v);
  if (format === 'money') return n.toLocaleString('en', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  if (format === 'percent') return n.toLocaleString('en', { maximumFractionDigits: 1 }) + '%';
  return n.toLocaleString('en', { maximumFractionDigits: 2 });
}

function pvDate(v, kind) {
  const d = new Date(v);
  if (Number.isNaN(d.getTime())) return String(v);
  const day = d.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' });
  return kind === 'date' ? day : day + ', ' + d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', timeZone: 'UTC' });
}

/// A stored file as the page links it: a picture's thumbnail, or a file's name.
function PvFile(v, picture) {
  if (!v || typeof v !== 'object' || !v.name) return h('span', { class: 'pv-none' }, '—');
  return h('span', { class: 'pv-file', title: v.name }, picture ? h('i', { class: 'pv-thumb' }) : h('i', { class: 'pv-doc' }), !picture && h('span', { class: 'pv-file-name' }, v.name));
}

/// Tags as chips, the first few and how many more.
function PvTags(v, most) {
  const tags = Array.isArray(v) ? v : [];
  if (!tags.length) return h('span', { class: 'pv-none' }, '—');
  const shown = most ? tags.slice(0, most) : tags;
  return h('span', { class: 'pv-tags' }, shown.map((t) => h('span', { class: 'pv-tag' }, String(t))), tags.length > shown.length && h('span', { class: 'pv-muted' }, '+' + (tags.length - shown.length)));
}

/// Pairs inline: `color Oak · size Large`.
function PvPairs(v) {
  const pairs = v && typeof v === 'object' ? Object.entries(v) : [];
  if (!pairs.length) return h('span', { class: 'pv-none' }, '—');
  return h('span', {}, pairs.map(([k, x], i) => [i ? h('span', { class: 'pv-muted' }, ' · ') : '', h('span', { class: 'pv-muted' }, k + ' '), String(x ?? '')]));
}

/// Formatted text read as plain words, the way an excerpt shows it.
const pvPlain = (html) => String(html).replace(/<(br|hr|\/(p|h2|h3|li|blockquote|pre))\b[^>]*>/gi, ' ').replace(/<[^>]*>/g, '').replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#0?39;/g, "'").replace(/&nbsp;/g, ' ').replace(/\s+/g, ' ').trim();

/// A value that names a record the row points to, linked to that record's
/// page where the user the preview is drawn for may open it, as the page
/// links it. Clicked, the preview opens that page at that record.
function Linked(row, col, body) {
  const to = col && col.link && row && row._links ? row._links[col.link] : null;
  if (!to) return body;
  return h('a', { href: '#', class: 'pv-link', title: to, onclick: (e) => { e.preventDefault(); e.stopPropagation(); openRecord(to); } }, body);
}

/// The record page an address is of, opened at its record: `/customers/7`.
function openRecord(to) {
  for (const p of pg().list || []) {
    if (p.view !== 'record') continue;
    const [before, after = ''] = String(p.url).split('{record}');
    const id = to.startsWith(before) && to.endsWith(after) ? to.slice(before.length, to.length - after.length) : '';
    if (/^\d+$/.test(id)) return pickPage(p.name, Number(id));
  }
}

/// One value of a record, as the kit's cell for its kind draws it. `model`:
/// the block's, whose enums' values are drawn with their icons.
function Cell(row, col, model) {
  const v = dig(row, col.key);
  if (v == null || v === '' || (Array.isArray(v) && !v.length)) return h('span', { class: 'pv-none' }, '—');
  switch (col.as) {
    case 'image': return typeof v === 'object' ? PvFile(v, true) : h('span', { class: 'pv-thumb' });
    case 'file': return PvFile(v, false);
    case 'tags': return PvTags(v, 3);
    case 'pairs': return PvPairs(v);
    case 'since': return h('span', { class: 'pv-date', title: pvDate(v, 'datetime') }, pvSince(v));
    case 'money': return h('span', { class: 'pv-num' }, pvNumber(v, 'money'));
    case 'number': return h('span', { class: 'pv-num' }, pvNumber(v));
    case 'percent': return h('span', { class: 'pv-num' }, pvNumber(v) + '%');
    case 'badge': return Badge(String(v), col.values, valueSlot(model, col.key, v));
    case 'icon': return v ? '✓' : '–';
    case 'date': return h('span', { class: 'pv-date' }, pvDate(v, 'date'));
    default: break;
  }
  if (col.kind === 'richtext') {
    const words = pvPlain(v);
    return col.limit && words.length > col.limit ? words.slice(0, col.limit) + '…' : words || h('span', { class: 'pv-none' }, '—');
  }
  if (col.limit && typeof v === 'string' && v.length > col.limit) return v.slice(0, col.limit) + '…';
  switch (col.kind) {
    case 'image': return PvFile(v, true);
    case 'file': return PvFile(v, false);
    case 'tags': return PvTags(v, 3);
    case 'keyvalue': return PvPairs(v);
    case 'money': return h('span', { class: 'pv-num' }, pvNumber(v, 'money'));
    case 'integer': case 'decimal': return h('span', { class: 'pv-num' }, pvNumber(v));
    case 'boolean': return v ? 'Yes' : 'No';
    case 'date': case 'datetime': return h('span', { class: 'pv-date' }, pvDate(v, col.kind));
    case 'enum': return Badge(v, col.values, valueSlot(model, col.key, v));
    default: return String(v);
  }
}

/// How long ago a moment was, as the page shows it: `3 hours ago`.
function pvSince(v) {
  const at = Date.parse(v);
  if (Number.isNaN(at)) return String(v);
  const secs = Math.round((Date.now() - at) / 1000);
  const units = [['year', 31536000], ['month', 2592000], ['week', 604800], ['day', 86400], ['hour', 3600], ['minute', 60]];
  for (const [unit, size] of units) {
    const n = Math.floor(Math.abs(secs) / size);
    if (n >= 1) return secs >= 0 ? n + ' ' + unit + (n === 1 ? '' : 's') + ' ago' : 'in ' + n + ' ' + unit + (n === 1 ? '' : 's');
  }
  return 'just now';
}

/// A value of an enum, on its badge: its icon in the value's colour, where it has one.
function Badge(v, values, slot) {
  const at = (values || []).indexOf(v);
  const colour = 'var(--t-series-' + ((at < 0 ? 0 : at) % 6 + 1) + ')';
  const icon = slot && slotIcon(slot);
  return h('span', { class: 'pv-badge', 'data-slot': slot || null }, icon ? PageIcon(icon, 'pv-badge-ico', colour) : h('i', { style: 'background:' + colour }), title(String(v)));
}

/// The slot of a value of an enum, by the path a column reads it at:
/// `status` of an Order is `Order.status=paid`, `customer.tier` is the Customer's.
function valueSlot(model, path, value) {
  if (!model || !path || value == null || value === '') return null;
  const parts = String(path).split('.');
  let at = model;
  for (const name of parts.slice(0, -1)) {
    const f = fieldsOf(at).find((x) => x.name === name && x.model);
    if (!f) return null;
    at = f.model;
  }
  return at + '.' + parts[parts.length - 1] + '=' + value;
}

const Card = (head, ...body) => h('div', { class: 'pv-card' }, head && h('div', { class: 'pv-card-head' }, head), body);

/// A block's title, with its own icon before it when it has one, as the
/// pages draw it. With no title there is nothing, its icon neither: an icon
/// alone reads as nothing in particular.
function Titled(b, text) {
  if (!text) return null;
  return h('span', { class: 'pv-titled' }, PageIcon(b.icon, 'pv-title-ico'), text);
}

/** The menu of a block that offers ranges of its own, at the one it starts on. */
function OwnRange(b, d) {
  if (!b.ranges || !b.ranges.length) return null;
  const at = d.range || b.range;
  return h('span', { class: 'pv-muted', title: t('Its menu offers: {ranges}', { ranges: t.join(b.ranges.map((r) => RANGE_NAME[r] || r)) }) }, (RANGE_NAME[at] || at) + ' ▾');
}

function Delta(value, previous, range, up) {
  if (previous == null) return null;
  const earlier = EARLIER[range] || 'the range before';
  const none = (range === 'today' ? 'None ' : 'None in ') + earlier;
  if (!previous) return h('span', { class: 'pv-delta' }, value ? none : none + ' either');
  const change = (value - previous) / Math.abs(previous);
  const good = up === 'bad' ? change < 0 : change > 0;
  const pct = Math.abs(change * 100);
  return h('span', { class: 'pv-delta' },
    h('b', { class: change === 0 ? '' : good ? 'good' : 'bad' }, (change > 0 ? '↑ ' : change < 0 ? '↓ ' : '') + pct.toLocaleString('en', { maximumFractionDigits: pct < 10 ? 1 : 0 }) + '%'),
    ' from ' + earlier);
}

const SVG = 'http://www.w3.org/2000/svg';
function svg(tag, attrs, ...kids) {
  const el = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs || {})) if (v != null) el.setAttribute(k, v);
  for (const kid of kids.flat(Infinity)) if (kid != null && kid !== false) el.append(kid.nodeType ? kid : document.createTextNode(String(kid)));
  return el;
}

function Spark(values) {
  if (!values || values.length < 2) return null;
  const w = 120, hgt = 32, max = Math.max(...values, 1);
  const pts = values.map((v, i) => [(i / (values.length - 1)) * w, hgt - 2 - (v / max) * (hgt - 4)]);
  const line = pts.map(([x, y], i) => (i ? 'L' : 'M') + x.toFixed(1) + ' ' + y.toFixed(1)).join(' ');
  return svg('svg', { class: 'pv-spark', viewBox: `0 0 ${w} ${hgt}`, preserveAspectRatio: 'none', 'aria-hidden': 'true' },
    svg('path', { d: line + ` L${w} ${hgt} L0 ${hgt} Z`, fill: 'var(--t-series-1)', opacity: '0.12' }),
    svg('path', { d: line, fill: 'none', stroke: 'var(--t-series-1)', 'stroke-width': '1.5', 'vector-effect': 'non-scaling-stroke', 'stroke-linejoin': 'round' }));
}

function keyLabel(key, unit) {
  const d = new Date(key + (String(key).length === 10 ? 'T00:00:00Z' : ''));
  if (Number.isNaN(d.getTime())) return String(key);
  if (unit === 'month') return d.toLocaleDateString('en-GB', { month: 'short', year: '2-digit', timeZone: 'UTC' });
  return d.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', timeZone: 'UTC' });
}

function Chart(b, d) {
  const keys = d.keys || [];
  const series = d.series || [];
  if (!keys.length || !series.length) return h('div', { class: 'pv-empty' }, 'Nothing in this range.');
  const labels = d.labels || keys.map((k) => keyLabel(k, d.unit));
  const colour = (i) => 'var(--t-series-' + (i % 6 + 1) + ')';
  if (b.kind === 'share') {
    const values = series[0].values;
    const total = values.reduce((a, v) => a + v, 0) || 1;
    return h('div', { class: 'pv-share' },
      h('div', { class: 'pv-share-bar' }, values.map((v, i) => v > 0 && h('i', { style: `flex:${v};background:${colour(i)}`, title: labels[i] + ': ' + pvNumber(v, b.format) }))),
      h('ul', { class: 'pv-legend-rows' }, values.map((v, i) => h('li', {}, h('i', { style: 'background:' + colour(i) }), h('span', {}, title(String(labels[i]))), h('b', { class: 'pv-num' }, pvNumber(v, b.format)), h('span', { class: 'pv-num pv-muted' }, Math.round((v / total) * 100) + '%')))));
  }
  const W = 560, H = 150, left = 34, bottom = 18, top = 6;
  const stacked = keys.map((_, i) => series.reduce((a, s) => a + (s.values[i] || 0), 0));
  const max = Math.max(1, ...(b.kind === 'bar' ? stacked : series.flatMap((s) => s.values)));
  const nice = niceMax(max);
  const x = (i) => left + ((W - left) / keys.length) * i;
  const y = (v) => top + (H - top - bottom) * (1 - v / nice);
  const grid = [0, 0.5, 1].map((f) => svg('g', {},
    svg('line', { x1: left, x2: W, y1: y(nice * f), y2: y(nice * f), stroke: 'var(--t-border)', 'stroke-width': '1' }),
    svg('text', { x: left - 6, y: y(nice * f) + 3, 'text-anchor': 'end', class: 'pv-axis' }, pvNumber(nice * f, b.format === 'money' ? null : b.format))));
  const ticks = [0, Math.floor((keys.length - 1) / 2), keys.length - 1].filter((v, i, a) => a.indexOf(v) === i)
    .map((i) => svg('text', { x: x(i) + (W - left) / keys.length / 2, y: H - 4, 'text-anchor': i === 0 ? 'start' : i === keys.length - 1 ? 'end' : 'middle', class: 'pv-axis' }, labels[i]));
  let marks;
  if (b.kind === 'bar') {
    const slot = (W - left) / keys.length;
    const bw = Math.max(2, Math.min(18, slot - 3));
    // Stacked from the baseline up, with a 2px gap of surface between segments.
    marks = keys.map((_, i) => {
      let base = 0;
      let drawn = 0;
      return series.map((s, si) => {
        const v = s.values[i] || 0;
        if (!v) return null;
        const y0 = y(base) - (drawn ? 2 : 0), y1 = y(base + v);
        base += v;
        drawn += 1;
        return svg('rect', { x: x(i) + (slot - bw) / 2, y: y1, width: bw, height: Math.max(1, y0 - y1), rx: '1.5', fill: colour(si) },
          svg('title', {}, labels[i] + ' · ' + title(String(s.label || s.name)) + ': ' + pvNumber(v, b.format)));
      });
    });
  } else {
    const slot = (W - left) / keys.length;
    marks = series.map((s, si) => {
      const pts = s.values.map((v, i) => [x(i) + slot / 2, y(v || 0)]);
      const line = pts.map(([px, py], i) => (i ? 'L' : 'M') + px.toFixed(1) + ' ' + py.toFixed(1)).join(' ');
      return svg('g', {},
        b.kind === 'area' && svg('path', { d: line + ` L${pts[pts.length - 1][0]} ${y(0)} L${pts[0][0]} ${y(0)} Z`, fill: colour(si), opacity: '0.14' }),
        svg('path', { d: line, fill: 'none', stroke: colour(si), 'stroke-width': '2', 'stroke-linejoin': 'round', 'stroke-linecap': 'round' }));
    });
  }
  return h('div', {},
    series.length > 1 && h('div', { class: 'pv-legend' }, series.map((s, i) => h('span', {}, h('i', { style: 'background:' + colour(i) }), title(String(s.label || s.name))))),
    svg('svg', { class: 'pv-chart-svg', viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': b.title || 'Chart' }, grid, marks, ticks));
}

function niceMax(v) {
  const p = 10 ** Math.floor(Math.log10(v));
  for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}

const DRAW = {
  header(b, d, ctx) {
    const range = ctx.page.view === 'custom' && (ctx.data.range || ctx.shown.range);
    // Five ranges fit on a bar, as the app draws them; more are a menu.
    const offered = ctx.page.ranges && ctx.page.ranges.length ? ctx.page.ranges : PAGE_RANGES;
    const choose = (r) => { pg().range = r; render(); };
    const control = !range ? null : offered.length <= 5
      ? h('span', { class: 'pv-seg live', role: 'radiogroup', 'aria-label': 'Range' }, offered.map((r) => h('button', {
          type: 'button', role: 'radio', 'aria-checked': r === range ? 'true' : 'false', class: r === range ? 'on' : '',
          title: t('Read the page as it is {over}', { over: String(OVER[r] || r) }),
          onclick: (e) => { e.stopPropagation(); choose(r); },
        }, RANGE_LABEL[r])))
      : select(range, offered.map((r) => [r, RANGE_NAME[r] || r]), choose, { 'aria-label': 'Range', class: 'pv-select', onclick: (e) => e.stopPropagation() });
    // The page's icon heads it, as its header gives it: a model's pages carry the model's.
    return h('div', { class: 'pv-header' },
      h('div', {}, h('h4', {}, PageIcon(b.icon, 'pv-head-ico'), fill(b.title || ctx.shown.title, ctx.record)), b.description && h('p', { class: 'pv-muted' }, fill(b.description, ctx.record))),
      h('div', { class: 'pv-row' }, control, pvButtons(b.buttons || [])));
  },
  text: (b, d, ctx) => h('div', { class: 'pv-text' }, String(fill(b.body, ctx.record)).split(/\n\s*\n/).map((p) => h('p', {}, p))),
  // Its own icon, in its tone's colour, or its tone's.
  callout: (b) => h('div', { class: 'pv-callout tone-' + (b.tone || 'info') },
    b.icon ? PageIcon(b.icon, 'pv-callout-ico') : svg('svg', { viewBox: '0 0 16 16', width: 15, height: 15, 'aria-hidden': 'true' },
      svg('circle', { cx: 8, cy: 8, r: 6.25, fill: 'none', stroke: 'currentColor', 'stroke-width': '1.4' }),
      svg('path', { d: b.tone === 'success' ? 'M5.5 8.2 7.2 9.8 10.5 6.4' : b.tone === 'danger' ? 'M6 6l4 4M10 6l-4 4' : b.tone === 'warning' ? 'M8 5v3.5M8 10.8v.01' : 'M8 7.4v3.6M8 5.2v.01', fill: 'none', stroke: 'currentColor', 'stroke-width': '1.4', 'stroke-linecap': 'round' })),
    h('div', {}, h('b', {}, b.title), b.body && h('p', { class: 'pv-muted' }, b.body))),
  divider: () => h('hr', { class: 'pv-hr' }),
  custom: (b) => h('div', { class: 'pv-ghost' },
    h('b', {}, b.component),
    h('span', {}, t('Your own component. The app draws it; the console shows where it goes.')),
    h('span', { class: 'mono pv-props' }, 'resources/js/components/custom/' + b.component + '.tsx'),
    Object.keys(b.props || {}).length > 0 && h('span', { class: 'mono pv-props' }, JSON.stringify(b.props))),
  grid: (b, d, ctx) => h('div', { class: 'pv-grid', style: '--cols:' + (b.columns || 2) }, (b.blocks || []).map((x) => Block(x, ctx)),
    !(b.blocks || []).length && h('div', { class: 'pv-ghost' }, t('An empty grid: add blocks into it.'))),
  section: (b, d, ctx) => h('div', { class: 'pv-section' },
    h('div', {}, h('h5', {}, Titled(b, b.title)), b.description && h('p', { class: 'pv-muted' }, b.description)),
    (b.blocks || []).map((x) => Block(x, ctx)),
    !(b.blocks || []).length && h('div', { class: 'pv-ghost' }, t('An empty section: add blocks into it.'))),
  tabs(b, d, ctx) {
    const P = pg();
    const tabs = b.tabs || [];
    const at = Math.min(P.tabs[b.id] || 0, Math.max(0, tabs.length - 1));
    return h('div', { class: 'pv-tabs' },
      h('div', { class: 'pv-tablist' }, tabs.map((t, i) => h('button', { type: 'button', class: i === at ? 'on' : '', onclick: (e) => { e.stopPropagation(); P.tabs[b.id] = i; render(); } }, t.label))),
      tabs[at] && (tabs[at].blocks || []).map((x) => Block(x, ctx)),
      tabs[at] && !(tabs[at].blocks || []).length && h('div', { class: 'pv-ghost' }, t('Nothing on this tab yet.')));
  },
  stat: (b, d) => Card(null,
    h('div', { class: 'pv-stat' },
      h('div', { class: 'pv-row spread' }, h('span', { class: 'pv-muted' }, Titled(b, b.label)), OwnRange(b, d)),
      h('div', { class: 'pv-stat-row' }, h('b', { class: 'pv-big pv-num' }, pvNumber(d.value, b.format)), b.trend && Spark(d.trend)),
      Delta(d.value, d.previous, d.range, b.up))),
  progress(b, d) {
    const pct = d.target ? Math.min(100, (d.value / d.target) * 100) : 0;
    return Card(null, h('div', { class: 'pv-stat' },
      h('div', { class: 'pv-row spread' }, h('span', {}, Titled(b, b.label)), OwnRange(b, d) || h('span', { class: 'pv-num pv-muted' }, Math.round(pct) + '%')),
      h('div', { class: 'pv-track' }, h('i', { style: 'width:' + pct + '%' })),
      h('span', { class: 'pv-muted' }, h('b', { class: 'pv-num pv-ink' }, pvNumber(d.value, b.format)), ' of ', h('span', { class: 'pv-num' }, pvNumber(d.target, b.format)))));
  },
  chart: (b, d) => Card(h('span', { class: 'pv-row spread' }, Titled(b, b.title), OwnRange(b, d)), Chart(b, d)),
  table(b, d) {
    const cols = (b.columns || []).filter((c) => !c.hidden);
    const rows = d.rows || [];
    const right = (c) => (c.align === 'right' || (!c.align && ['money', 'integer', 'decimal'].includes(c.kind)) ? 'r' : c.align === 'center' ? 'c' : '');
    const views = b.views || [];
    const counts = d.views || {};
    const tools = (b.search && b.search.length) || (b.filters && b.filters.length) || (b.groups && b.groups.length) || cols.length;
    const group = d.group ? (b.groups || []).find((g) => g.name === d.group) : null;
    const summed = cols.some((c) => c.summary);
    const head = Titled(b, b.title);
    const lines = [];
    let last;
    for (const r of rows.slice(0, 8)) {
      if (group) {
        const key = String(dig(r, group.column) ?? '');
        if (key !== last) {
          last = key;
          const g = (d.groups || {})[key] || {};
          const named = group.key && group.key !== group.column ? dig(r, group.key) : key;
          lines.push(h('div', { class: 'pv-tr pv-group' }, h('span', {}, h('b', { class: 'pv-ink' }, named === '' || named == null ? 'None' : title(String(named))), h('span', { class: 'pv-muted pv-num' }, ' ' + (g.count ?? '')))));
        }
      }
      lines.push(h('div', { class: 'pv-tr' }, cols.map((c) => h('span', { class: right(c) }, Linked(r, c, Cell(r, c, b.model)), c.description && h('small', { class: 'pv-muted pv-sub' }, String(dig(r, c.description) ?? ''))))));
    }
    return Card(head,
      views.length > 0 && h('div', { class: 'pv-views' },
        [{ key: 'all', label: 'All' }, ...views].map((v) => h('span', { class: 'pv-view' + ((d.view || 'all') === v.key ? ' on' : '') }, v.label, counts[v.key] != null && h('span', { class: 'pv-num pv-muted' }, ' ' + counts[v.key])))),
      tools && h('div', { class: 'pv-tools' },
        b.search && b.search.length > 0 && h('span', { class: 'pv-input' }, 'Search…'),
        (b.filters || []).map((f) => h('span', { class: 'pv-btn outline dashed' }, '+ ' + (f.label || title(f.key || f.name || f)))),
        h('span', { class: 'pv-grow' }),
        // With the icons the kit draws them with: import and export the standard actions', View its own.
        b.import && h('span', { class: 'pv-btn outline', title: t.n(b.import.fields.length, 'Makes {model} records from the rows of a CSV file, matching its columns to {n} field', 'Makes {model} records from the rows of a CSV file, matching its columns to {n} fields', { model: String(b.model || 'records') }) }, PageIcon(actionIcon('import')), 'Import'),
        Array.isArray(b.export) && b.export.length > 0 && rows.length > 0 && h('span', { class: 'pv-btn outline', title: t.n(b.export.length, 'Downloads the rows as a CSV or an Excel file, with {n} column to pick from', 'Downloads the rows as a CSV or an Excel file, with {n} columns to pick from') }, PageIcon(actionIcon('export')), 'Export'),
        h('span', { class: 'pv-btn outline' }, PageIcon('SlidersHorizontal'), 'View')),
      h('div', { class: 'pv-table', style: '--cols:' + Math.max(1, cols.length) },
        h('div', { class: 'pv-tr pv-th' }, cols.map((c) => h('span', { class: right(c) }, c.label, c.sort && d.sort && d.sort.replace(/^-/, '') === c.key ? (d.sort.startsWith('-') ? ' ↓' : ' ↑') : ''))),
        lines,
        rows.length > 8 && h('div', { class: 'pv-tr pv-rest' }, h('span', { class: 'pv-muted' }, (rows.length - 8) + ' more on this page')),
        !rows.length && h('div', { class: 'pv-empty' }, b.empty || (d.search || d.view !== 'all' ? 'Nothing matches.' : 'No records yet.')),
        summed && rows.length > 0 && h('div', { class: 'pv-tr pv-sum' }, cols.map((c) => h('span', { class: right(c) }, c.summary ? h('span', { class: 'pv-num' }, pvNumber((d.summaries || {})[c.key], c.kind === 'money' ? 'money' : 'number'), h('small', { class: 'pv-muted' }, ' ' + (c.summary === 'avg' ? 'average' : c.summary))) : '')))),
      rows.length > 0 && h('div', { class: 'pv-foot' },
        h('span', { class: 'pv-muted pv-num' }, (d.from || 1) + '–' + (d.to || rows.length) + ' of ' + (d.total || rows.length)),
        b.poll && h('span', { class: 'pv-muted', title: t.n(b.poll, 'It reads its records again every {n} second', 'It reads its records again every {n} seconds') }, '· updates every ' + (b.poll >= 60 ? b.poll / 60 + ' min' : b.poll + 's')),
        h('span', { class: 'pv-grow' }),
        h('span', { class: 'pv-muted pv-num' }, (d.per_page || b.per_page || 25) + ' a page'),
        h('span', { class: 'pv-btn outline' }, '‹'), h('span', { class: 'pv-num pv-muted' }, (d.page || 1) + ' of ' + (d.last_page || 1)), h('span', { class: 'pv-btn outline' }, '›')));
  },
  list(b, d) {
    const rows = d.rows || [];
    return Card(Titled(b, b.title),
      rows.length ? h('ul', { class: 'pv-list' }, rows.map((r) => h('li', {},
        h('div', { class: 'pv-list-main' }, b.show && h('span', { class: 'pv-ink' }, Linked(r, b.show, String(dig(r, b.show.key) ?? '—'))), b.description && h('span', { class: 'pv-muted' }, Linked(r, b.description, String(dig(r, b.description.key) ?? '')))),
        b.meta && h('span', {}, Linked(r, b.meta, Cell(r, b.meta, b.model))),
        b.badge && Linked(r, b.badge, Cell(r, b.badge, b.model))))) : h('div', { class: 'pv-empty' }, 'Nothing yet.'));
  },
  timeline(b, d) {
    const rows = d.rows || [];
    return Card(Titled(b, b.title),
      rows.length ? h('ol', { class: 'pv-timeline' }, rows.map((r) => h('li', {},
        h('div', {}, b.show && h('span', { class: 'pv-ink' }, Linked(r, b.show, String(dig(r, b.show.key) ?? '—'))), b.description && h('span', { class: 'pv-muted' }, ' · ', Linked(r, b.description, String(dig(r, b.description.key) ?? '')))),
        b.date && h('span', { class: 'pv-muted pv-date' }, pvDate(dig(r, b.date.key), b.date.kind))))) : h('div', { class: 'pv-empty' }, 'Nothing yet.'));
  },
  kanban(b, d) {
    const lanes = d.lanes || [];
    const card = b.card || [];
    const group = b.group && typeof b.group === 'object' ? b.group.key : b.group;
    const icon = (l) => slotIcon(valueSlot(b.model, group, l.value));
    // Its title above the lanes, when it has one.
    return [b.title && h('div', { class: 'pv-kanban-head' }, Titled(b, b.title)),
      h('div', { class: 'pv-board', style: '--lanes:' + Math.max(1, lanes.length) }, lanes.map((l, li) => h('div', { class: 'pv-lane' },
      h('div', { class: 'pv-lane-head' }, icon(l) ? PageIcon(icon(l), 'pv-badge-ico', 'var(--t-series-' + (li % 6 + 1) + ')') : h('i', { style: 'background:var(--t-series-' + (li % 6 + 1) + ')' }),
        h('span', {}, title(String(l.value))), h('span', { class: 'pv-num pv-muted' }, l.count)),
      (l.rows || []).slice(0, 3).map((r) => h('div', { class: 'pv-kcard' }, card.map((c, ci) => h('span', { class: ci ? 'pv-muted' : 'pv-ink' }, Linked(r, c, Cell(r, c, b.model)))))),
      l.count > 3 && h('span', { class: 'pv-muted pv-more' }, (l.count - Math.min(3, (l.rows || []).length)) + ' more'))))];
  },
  details: (b, d, ctx) => Card(Titled(b, b.title),
    h('dl', { class: 'pv-dl' }, (b.columns || []).map((c) => [h('dt', {}, c.label), h('dd', {}, ctx.record ? Linked(ctx.record, c, Cell(ctx.record, c, b.model || ctx.page.model)) : '—')]))),
  form(b, d, ctx) {
    const values = b.mode === 'update' ? ctx.record : null;
    const fields = b.fields || [];
    const valueOf = (f) => (values ? dig(values, f.name.replace(/_id$/, '')) : f.default);
    // A field that follows another's value, as the form would start: shown or not.
    const shown = (f) => Object.entries(f.when || {}).every(([name, wanted]) => {
      const other = fields.find((x) => x.name === name);
      const v = other ? valueOf(other) : undefined;
      return wanted.some((w) => String(w) === String(v === true ? true : v === false ? false : v));
    });
    const visible = fields.filter(shown);
    const field = (f) => h('div', { class: 'pv-field' },
      h('span', { class: 'pv-label' }, f.label, f.required && h('span', { class: 'pv-muted' }, ' *')),
      Widget(f, valueOf(f), b.model || ctx.page.model),
      f.help && h('span', { class: 'pv-help pv-muted' }, f.help));
    const groups = (b.sections || []).length
      ? b.sections.map((s) => ({ s, list: s.fields.map((n) => visible.find((f) => f.name === n)).filter(Boolean) })).filter((g) => g.list.length)
      : [{ s: {}, list: visible }];
    return Card(Titled(b, b.title),
      h('div', { class: 'pv-form' }, groups.map(({ s, list }) => h('div', { class: 'pv-sect' },
        s.title && h('div', { class: 'pv-sect-head' }, h('b', {}, s.collapsed ? '▸ ' + s.title : s.title), s.description && h('span', { class: 'pv-muted' }, s.description)),
        !s.collapsed && list.map(field)))),
      h('div', { class: 'pv-foot' }, h('span', { class: 'pv-grow' }),
        b.mode === 'create' && b.another && h('span', { class: 'pv-btn outline' }, 'Create and add another'),
        h('span', { class: 'pv-btn primary' }, b.submit || (b.mode === 'update' ? 'Save' : 'Create'))));
  },
  // Its button wears its endpoint's icon, as the page gives it.
  action: (b) => Card(null, h('div', { class: 'pv-action' },
    h('div', {}, h('b', {}, Titled(b, b.title || title(String(b.endpoint || '').split('.').pop()))), b.description && h('p', { class: 'pv-muted' }, b.description)),
    h('span', { class: 'pv-btn outline' }, PageIcon(b.submit_icon), b.submit || title(String(b.endpoint || '').split('.').pop())))),
  unknown: (b) => h('div', { class: 'pv-ghost' }, b.type),
};

/// A field of a form, as its widget draws it. `model`: the form's, whose
/// enums' options are drawn with their icons.
function Widget(f, v, model) {
  const option = (x, said) => h('span', { class: 'pv-opt' }, PageIcon(slotIcon(valueSlot(model, f.name, x))), said);
  const shown = v == null || v === '' ? null : typeof v === 'object' ? v.name || v.label || JSON.stringify(v) : String(v);
  switch (f.widget) {
    case 'richtext':
      return h('span', { class: 'pv-input tall pv-rich' + (shown ? ' filled' : '') }, h('span', { class: 'pv-rich-tools' }, 'B  I  H  •  1.  “  ⌁'),
        h('span', {}, shown ? pvPlain(shown) : (f.placeholder && h('span', { class: 'pv-muted' }, f.placeholder)) || ''));
    case 'tags': {
      const chosen = Array.isArray(v) ? v.map(String) : [];
      if ((f.values || []).length) {
        return h('span', { class: 'pv-tags' }, f.values.map((x) => h('span', { class: 'pv-tag pick' + (chosen.includes(x) ? ' on' : '') }, (chosen.includes(x) ? '✓ ' : '') + x)),
          f.max && h('span', { class: 'pv-muted' }, chosen.length + ' of ' + f.max));
      }
      return h('span', { class: 'pv-input pv-tags' + (chosen.length ? ' filled' : '') }, chosen.map((x) => h('span', { class: 'pv-tag' }, x + ' ×')), h('span', { class: 'pv-muted' }, f.placeholder || 'Add a tag…'));
    }
    case 'keyvalue': {
      const pairs = v && typeof v === 'object' && !Array.isArray(v) ? Object.entries(v) : [];
      return h('span', { class: 'pv-pairs' }, (pairs.length ? pairs : [['', '']]).map(([k, x]) => [
        h('span', { class: 'pv-input' + (k ? ' filled' : '') }, k || 'Name'), h('span', { class: 'pv-input' + (x ? ' filled' : '') }, x || 'Value')]),
        h('span', { class: 'pv-muted pv-pair-add' }, '+ Add a pair'));
    }
    case 'file':
    case 'image': {
      const has = v && typeof v === 'object' && v.name;
      return h('span', { class: 'pv-drop' }, f.widget === 'image' ? h('i', { class: 'pv-thumb' + (has ? '' : ' empty') }) : h('i', { class: 'pv-doc' }),
        h('span', { class: has ? '' : 'pv-muted' }, has ? v.name : f.widget === 'image' ? 'No image' : 'No file'),
        h('span', { class: 'pv-btn outline' }, has ? 'Replace' : f.widget === 'image' ? 'Choose an image' : 'Choose a file'));
    }
    case 'toggle':
    case 'radio':
      return h('span', { class: 'pv-seg' }, (f.values || []).map((x) => h('span', { class: x === v ? 'on' : '' }, option(x, title(x)))));
    case 'switch':
    case 'checkbox':
      return h('span', { class: 'pv-switch' + (v ? ' on' : '') }, h('i'));
    case 'textarea':
      return h('span', { class: 'pv-input tall' + (shown ? ' filled' : '') }, shown || (f.placeholder && h('span', { class: 'pv-muted' }, f.placeholder)) || '');
    case 'combobox':
    case 'select':
      return h('span', { class: 'pv-input' + (shown ? ' filled' : '') }, shown && (f.values || []).includes(shown) ? option(shown, shown) : shown || 'Choose…', h('span', { class: 'pv-chev' }, '⌄'));
    case 'number':
      return h('span', { class: 'pv-input pv-num' + (shown != null ? ' filled' : '') }, f.prefix && h('span', { class: 'pv-muted' }, f.prefix + ' '),
        shown != null ? (f.kind === 'money' ? pvNumber(shown, 'money') : shown) : f.placeholder && h('span', { class: 'pv-muted' }, f.placeholder),
        f.suffix && h('span', { class: 'pv-muted' }, ' ' + f.suffix));
    default:
      return h('span', { class: 'pv-input' + (shown ? ' filled' : '') }, f.prefix && h('span', { class: 'pv-muted' }, f.prefix + ' '),
        shown || (f.placeholder && h('span', { class: 'pv-muted' }, f.placeholder)) || '',
        f.suffix && h('span', { class: 'pv-muted' }, ' ' + f.suffix));
  }
}

// ---------------------------------------------------------------- scroll and focus

function keepPages() {
  const el = document.activeElement;
  return {
    outline: (root.querySelector('.pg-outline') || {}).scrollTop || 0,
    inspect: (root.querySelector('.pg-inspect') || {}).scrollTop || 0,
    stage: (root.querySelector('.pg-stage') || {}).scrollTop || 0,
    focus: el && el.dataset ? el.dataset.focus : null,
    caret: el && typeof el.selectionStart === 'number' ? [el.selectionStart, el.selectionEnd] : null,
  };
}

function settlePages(kept) {
  if (!kept) return;
  const outline = root.querySelector('.pg-outline');
  const inspect = root.querySelector('.pg-inspect');
  const stage = root.querySelector('.pg-stage');
  if (outline) outline.scrollTop = kept.outline;
  if (inspect) inspect.scrollTop = kept.inspect;
  if (stage) stage.scrollTop = kept.stage;
  if (kept.focus) {
    const el = root.querySelector('[data-focus="' + CSS.escape(kept.focus) + '"]');
    if (el) {
      el.focus();
      if (kept.caret && typeof el.setSelectionRange === 'function') { try { el.setSelectionRange(kept.caret[0], kept.caret[1]); } catch (e) { /* not a text field */ } }
    }
  }
}

// ---------------------------------------------------------------- drawers

DRAWERS['page-new'] = (d) => {
  d.args = d.args || { name: '', nav: true };
  const a = d.args;
  const domains = [...new Set(models().map((m) => m.entry.domain).filter(Boolean))];
  const kebab = (n) => String(n).replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
  return {
    over: t('Pages'),
    title: t('Add a page'),
    body: [
      field(t('Name'), input(a.name, (v) => { a.name = v.trim(); }, { placeholder: 'SalesReport', 'data-focus': 'new:name' }), t('In StudlyCase. It names the page’s controller and its file.')),
      h('div', { class: 'row2' },
        field(t('Title'), input(a.title, (v) => { a.title = v || undefined; }, { placeholder: a.name ? words(a.name) : t('Sales report') })),
        field(t('Address'), input(a.path, (v) => { a.path = v || undefined; }, { placeholder: a.name ? kebab(a.name) : 'sales-report' }))),
      h('div', { class: 'field' }, h('span', { class: 'field-label' }, t('Icon')),
        IconField({ key: 'page-new:icon', current: a.icon, placeholder: 'LayoutGrid', redraw: redrawDrawer,
          onpick: (name) => { a.icon = name; redrawDrawer(); }, ondefault: () => { a.icon = undefined; redrawDrawer(); } }),
        h('span', { class: 'hint' }, t('Beside its title in the sidebar: lucide’s, or one of yours.'))),
      domains.length > 0 && field(t('Domain'), select(a.domain || '', [['', t('None')], ...domains.map((x) => [x, x])], (v) => { a.domain = v || undefined; })),
      h('div', { class: 'field' }, h('span', { class: 'field-label' }, t('Range')),
        Choice(a.range || '', [['', t('None')], ...PAGE_RANGES.map((r) => [r, RANGE_SAID[r]])], (r) => { a.range = r || undefined; redrawDrawer(); }, t('Range')),
        h('span', { class: 'hint' }, t('A date control above the blocks, starting here. Blocks with the range “page” follow it.'))),
      field(t('Who may open it'), input((a.allow || []).join(', '), (v) => { const was = opensForAnyone(a); a.allow = v.split(',').map((x) => x.trim()).filter(Boolean); if (was !== opensForAnyone(a)) redrawDrawer(); }, { placeholder: 'authenticated' }), t('As a policy writes it: authenticated, role:admin, or public for anyone. Several with commas.')),
      opensForAnyone(a) && h('p', { class: 'hint' }, t('A page open to anyone only shows: tables, charts and text, with no forms and no actions on rows.')),
      h('div', { class: 'pg-inline' }, Switch(a.nav !== false, (v) => { a.nav = v; redrawDrawer(); }, navWord(a)), h('span', {}, navWord(a))),
    ],
    foot: [
      button(t('Cancel'), closeDrawer),
      button(t('Add the page'), () => {
        if (!/^[A-Z][A-Za-z0-9]*$/.test(a.name || '')) return showError([{ text: t('Give it a name in StudlyCase, such as SalesReport.') }]);
        const args = { name: a.name };
        for (const k of ['title', 'path', 'icon', 'range', 'domain']) if (a[k]) args[k] = a[k];
        if (a.allow && a.allow.length) args.allow = a.allow;
        if (a.nav === false) args.no_nav = true;
        act(tool('add_page', args), () => { const P = pg(); P.name = a.name; P.sel = null; sessionStorage.setItem('highlevel-page', a.name); S.drawer = null; });
      }, 'primary'),
    ],
  };
};

DRAWERS['page-block'] = (d) => {
  const P = pg();
  const comps = P.comps || [];
  const page = (P.list || []).find((p) => p.name === d.page);
  d.draft = d.draft || {};
  d.text = d.text || {};
  d.bad = d.bad || {};
  if (!d.comp) {
    const groups = [['layout', t('Layout')], ['data', t('Data')], ['record', t('Records and input')], ['custom', t('Your own')]];
    return {
      over: d.page,
      title: t('Add a block'),
      body: groups.map(([g, label]) => {
        const list = comps.filter((c) => (g === 'record' ? !['layout', 'data', 'custom'].includes(c.group) : c.group === g))
          .filter((c) => !c.views.length || (page && c.views.includes(page.view)))
          // A page open to anyone only shows: what needs someone signed in is not offered.
          .filter((c) => !(page && opensForAnyone(page) && ['form', 'action'].includes(c.name)));
        return list.length > 0 && h('div', { class: 'sec' },
          h('h4', {}, label),
          h('div', { class: 'pg-palette' }, list.map((c) => h('button', {
            type: 'button', class: 'pg-tile',
            onclick: () => { d.comp = c.name; d.draft = starter(c, page); redrawDrawer(); },
          }, h('span', { class: 'pg-tile-head' }, Glyph(c.name), h('b', {}, title(c.name))), h('span', { class: 'pg-tile-about' }, About(t.sent(c.about)))))));
      }),
      foot: [button(t('Cancel'), closeDrawer)],
    };
  }
  const comp = comps.find((c) => c.name === d.comp);
  const model = d.draft.model || (page && page.view !== 'custom' ? page.model : null);
  const ctx = {
    key: 'new',
    type: d.comp,
    model,
    pageModel: page && page.view !== 'custom' ? page.model : null,
    at: (name) => (d.draft[name] !== undefined ? { set: true, value: d.draft[name] } : { set: false }),
    effective: (name) => effectiveOf(comp, null, name),
    set: (name, value, redraw) => { if (value === undefined) delete d.draft[name]; else d.draft[name] = value; if (redraw) redrawDrawer(); },
    redraw: redrawDrawer,
    reset: (name) => { delete d.draft[name]; delete d.text[name]; d.bad[name] = false; redrawDrawer(); },
    text: d.text,
    bad: d.bad,
    tabsOf: () => d.draft.tabs || [],
    save: false,
  };
  const all = nodes();
  const places = [['last', t('At the end of the page')]];
  for (const n of all) {
    if (n.type === 'grid' || n.type === 'section') places.push(['into:' + n.id, t('At the end of {block}', { block: n.id })]);
    if (n.type === 'tabs') for (const tab of n.shown.tabs || []) places.push(['tab:' + n.id + ':' + tab.label, t('On the tab {tab} of {block}', { tab: tab.label, block: n.id })]);
  }
  for (const n of all) places.push(['before:' + n.id, t('Before {block}', { block: n.id })]);
  const placeKey = d.place && d.place.before ? 'before:' + d.place.before : d.place && d.place.tab != null ? 'tab:' + d.place.into + ':' + d.place.tab : d.place && d.place.into ? 'into:' + d.place.into : 'last';
  return {
    over: d.page,
    title: t('Add {component}', { component: an(d.comp) }),
    body: [
      h('button', { type: 'button', class: 'btn small quiet pg-back', onclick: () => { d.comp = null; d.draft = {}; redrawDrawer(); } }, t('← Every component')),
      h('p', { class: 'para' }, About(t.sent(comp.about))),
      field(t('Place it'), select(placeKey, places, (v) => {
        if (v === 'last') d.place = { last: true };
        else if (v.startsWith('before:')) d.place = { before: v.slice(7) };
        else if (v.startsWith('into:')) d.place = { into: v.slice(5) };
        else { const [, into, ...label] = v.split(':'); d.place = { into, tab: label.join(':') }; }
      })),
      PropsForm(comp, ctx),
    ],
    foot: [
      button(t('Cancel'), closeDrawer),
      button(t('Add the block'), () => {
        const missing = comp.props.filter((p) => p.required && p.type !== 'blocks' && (d.draft[p.name] === undefined || d.draft[p.name] === ''));
        if (missing.length) return showError([{ text: t('Say its {props}.', { props: missing.map((p) => words(p.name)).reduce((one, other) => t('{one} and {other}', { one, other })) }) }]);
        if (Object.values(d.bad).some(Boolean)) return showError([{ text: t('A prop is not JSON yet.') }]);
        const args = { page: d.page, block: { type: d.comp, ...d.draft } };
        if (d.place && d.place.before) args.before = d.place.before;
        if (d.place && d.place.into) { args.into = d.place.into; if (d.place.tab != null) args.tab = d.place.tab; }
        const before = new Set(nodes().map((n) => n.id));
        act(tool('add_block', args), () => { P.pendingNew = before; S.drawer = null; });
      }, 'primary'),
    ],
  };
};

/// What a new block starts with, so that it draws something at once.
function starter(comp, page) {
  const out = {};
  const custom = !page || page.view === 'custom';
  const model = custom ? modelNames()[0] : page.model;
  const has = (name) => comp.props.some((p) => p.name === name);
  if (custom && has('model') && comp.group !== 'layout' && model) out.model = model;
  if (comp.name === 'chart') out.x = 'created_at';
  if (comp.name === 'kanban') { const e = model && storedFields(model).find((f) => f.type === 'enum'); if (e) out.group = e.name; }
  if (comp.name === 'tabs') out.tabs = [{ label: 'First', blocks: [] }, { label: 'Second', blocks: [] }];
  if (comp.name === 'progress') out.target = 100;
  if (comp.name === 'callout') out.tone = 'info';
  if (comp.name === 'custom') out.component = 'MyComponent';
  if ((comp.name === 'stat' || comp.name === 'chart') && page && page.range) out.range = 'page';
  return out;
}

/// After a block is added, choose it: it is the one the page did not have.
function chooseAdded() {
  const P = pg();
  if (!P.pendingNew || !shownFor() || P.loading.shown) return;
  const added = nodes().find((n) => !P.pendingNew.has(n.id));
  P.pendingNew = null;
  if (added) { P.sel = added.id; P.draft = {}; }
}
