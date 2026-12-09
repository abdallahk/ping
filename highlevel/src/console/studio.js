// The Highlevel console's studio: the frame a project is worked on in.
//
// A bar of sections down the side, the section in the middle, the agent
// docked at the right, and ⌘K for everything. Sections are registered with
// `addSection()` and commands for ⌘K with `addCommand()`, so that what extends
// the console adds its own the same way.
// Where the page is lives in its address (#/models/Order), so the browser's
// back and forward work, and a link opens the console where it points.
'use strict';

// ---------------------------------------------------------------- icons

/// One of the console's own icons, drawn from lucide's.
/// Icons that point the way the text reads, so a page written from right to
/// left turns them round: on, back, undo, a panel's side, signing in.
const MIRRORED = new Set(['ArrowRight', 'ArrowLeft', 'ChevronRight', 'ChevronLeft', 'Undo2', 'Redo2', 'PanelLeft', 'PanelRightClose', 'LogIn', 'LogOut']);

function Icon(name, cls) {
  const el = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  el.setAttribute('class', 'lu' + (MIRRORED.has(name) ? ' mirror' : '') + (cls ? ' ' + cls : ''));
  el.setAttribute('viewBox', '0 0 24 24');
  el.setAttribute('aria-hidden', 'true');
  for (const [key, value] of Object.entries({ fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })) el.setAttribute(key, value);
  el.innerHTML = (typeof UI_ICONS !== 'undefined' && UI_ICONS[name]) || '';
  return el;
}

// ---------------------------------------------------------------- light and dark

const THEMES = [['system', t('System'), 'Monitor'], ['light', t('Light'), 'Sun'], ['dark', t('Dark'), 'Moon']];
const theme = () => localStorage.getItem('highlevel-theme') || 'system';
function applyTheme() { document.documentElement.dataset.theme = theme(); }
/// The console's language, each named in itself so anyone finds their own.
/// Choosing one keeps it for this computer and draws the page again in it.
function LanguagePicker(cls) {
  const here = LOCALES.find(([code]) => code === I18N.lang) || LOCALES[0];
  return h('label', { class: 'lang-pick ' + (cls || ''), title: t('Language') },
    Icon('Languages'),
    h('span', { class: 'lang-name', lang: here[0] }, here[1]),
    h('select', { 'aria-label': t('Language'), onchange: (e) => chooseLanguage(e.target.value) },
      LOCALES.map(([code, name]) => h('option', { value: code, lang: code, selected: code === I18N.lang }, name))),
    Icon('ChevronDown', 'lang-chev'));
}

function setTheme(next) {
  localStorage.setItem('highlevel-theme', next);
  applyTheme();
  render();
}
applyTheme();

// ---------------------------------------------------------------- sections

/// The sections, in the order the bar shows them. Each has an id, a label,
/// an icon, its `main()` and, if it has one, its `rail()`; `view` names the
/// art board or shelf of the older views it draws.
const SECTIONS = [];

function addSection(def) {
  const at = SECTIONS.findIndex((s) => s.id === def.id);
  if (at >= 0) SECTIONS[at] = { ...SECTIONS[at], ...def };
  else SECTIONS.push(def);
  SECTIONS.sort((a, b) => (a.order || 0) - (b.order || 0));
}

/// A command for ⌘K beyond the console's own: `{ label, run, icon, keys, when }`,
/// shown while `when()`, if given, says so. The same label again replaces it.
const COMMANDS = [];

function addCommand(def) {
  const at = COMMANDS.findIndex((c) => c.label === def.label);
  if (at >= 0) COMMANDS[at] = def;
  else COMMANDS.push(def);
}

const sectionOf = (id) => SECTIONS.find((s) => s.id === id);
const currentSection = () => sectionOf(S.route.section) || SECTIONS[0];

// ---------------------------------------------------------------- where the page is

S.route = { section: 'home', item: null, tab: null };

/// The part of the address before the section: the project's, in a work directory.
const routeBase = () => (S.folder ? '#/p/' + encodeURIComponent(S.folder) : '#');

function routeFrom(hash) {
  let rest = hash.replace(/^#\/?/, '');
  if (S.folder) rest = rest.replace(/^p\/[^/]+\/?/, '');
  const [sec, item, tab] = rest.split('/').map((p) => decodeURIComponent(p || ''));
  return { section: sectionOf(sec) ? sec : 'home', item: item || null, tab: tab || null };
}

function hashFor(sec, item, tab) {
  return routeBase() + '/' + [sec, item, tab].filter((p) => p != null && p !== '').map(encodeURIComponent).join('/');
}

/// Go to a section, and in it to an item and a tab.
function navigate(sec, item, tab) {
  const next = hashFor(sec, item, tab);
  if (location.hash === next) { onRoute(); return; }
  location.hash = next;
}

function onRoute() {
  const was = S.route;
  S.route = routeFrom(location.hash);
  const sec = currentSection();
  if (was.section !== S.route.section) {
    keepScroll();
    // A form about something in another section closes; the agent's diffs and Review stay.
    if (S.drawer && !['review', 'agent-diff'].includes(S.drawer.type)) S.drawer = null;
    S.dock.without = null;
  }
  S.view = sec.view || sec.id;
  S.viewWas = S.view;
  sessionStorage.setItem('highlevel-view', S.view);
  if (!S.state || S.wizard) return;
  render();
  redrawDrawer();
}
window.addEventListener('hashchange', () => {
  // Another project is another island: its page is loaded on its own.
  const m = location.hash.match(/^#\/p\/([^/]+)/);
  const folder = m ? decodeURIComponent(m[1]) : null;
  if (S.hub && S.hub.mode === 'workspace' && folder !== S.folder) { location.reload(); return; }
  onRoute();
});

/// The older views change `S.view` themselves; the address follows.
function switchView(view) {
  const sec = SECTIONS.find((s) => (s.view || s.id) === view);
  if (sec) navigate(sec.id);
}

function followView() {
  if (S.view === S.viewWas) return;
  const sec = SECTIONS.find((s) => s.view === S.view);
  S.viewWas = S.view;
  if (!sec || sec.id === S.route.section) return;
  S.route = { section: sec.id, item: null, tab: null };
  history.replaceState(null, '', hashFor(sec.id));
}

// ---------------------------------------------------------------- the top bar

function StatusArea() {
  const st = S.state;
  const bad = diagnostics().length;
  const stuck = blockers();
  const pending = pendingCount();
  const live = !!st.app;
  const blocked = blockedNow();
  const applying = live && !stuck.length && !!(st.dev && st.dev.applying);
  // Applied, but the database did not follow: never "Applied" and "No problems".
  const unmigrated = !stuck.length && !blocked ? migrationFailed() : null;
  const noApp = !madeHere();
  const said = stuck.length ? h('span', { class: 'said' }, stuck[0].text) : '';
  const review = () => openPanel('review');
  const pill = stuck.length
    ? h('button', { class: 'pill bad', title: stuck[0].text, onclick: review }, bad ? t.n(bad, '{n} problem', '{n} problems') : t('The plan cannot be made'), said)
    : blocked
      ? h('button', { class: 'pill bad blocked', title: blocked.reason, onclick: review }, blocked.last ? t('Not applied') : t('Apply blocked'), h('span', { class: 'said' }, blocked.reason))
      : unmigrated
        ? h('button', { class: 'pill bad unmigrated', title: unmigrated.reason, onclick: review }, t('Not migrated'), h('span', { class: 'said' }, unmigrated.reason))
        : noApp
          ? h('button', { class: 'pill noapp', title: t('This folder is not {a_framework} app yet. Home makes it; Review writes the code here all the same.', { a_framework: (LANGS[appLang()] || LANGS.php).an }), onclick: () => navigate('home') }, t('No app yet'))
          : h('span', { class: 'pill ok' }, t('No problems'));
  const running = live
    ? h('a', { class: 'pill live', href: st.app, target: '_blank', rel: 'noreferrer' }, h('i', { class: 'dot' }), t('Running at {address}', { address: st.app.replace(/^https?:\/\//, '') }))
    : !noApp && h('span', { class: 'pill quiet', title: t('Run `highlevel dev` in the project to run the app beside the console and apply changes as you make them.') }, t('Not running'));
  const apply = stuck.length
    ? h('button', { class: 'btn bad', onclick: review }, t('Cannot apply'))
    : blocked
      ? h('button', { class: 'btn bad', onclick: review }, t('Blocked {count}', { count: h('b', { class: 'count' }, pending) }))
      : unmigrated
        ? h('button', { class: 'btn bad', onclick: review }, t('Migration failed'))
        // Under `dev`, applying lasts until the database has followed.
        // With no app yet, making it is the way on: the code can still be reviewed and written.
        : h('button', { class: 'btn ' + (pending && !applying && !noApp ? 'primary' : ''), onclick: review },
          !pending ? (applying ? t('Applying') : t('Applied')) : applying ? t('Applying {count}', { count: h('b', { class: 'count' }, pending) }) : live ? t('Apply {count}', { count: h('b', { class: 'count' }, pending) }) : t('Review and apply {count}', { count: h('b', { class: 'count' }, pending) }));
  return [pill, running, apply];
}

/// The project, and in a work directory, a way to the others.
function ProjectSwitcher() {
  const name = projectTitle(appEntry().name || S.state.folder || S.folder);
  const lang = LANGS[appLang()] || LANGS.php;
  const workspace = S.hub && S.hub.mode === 'workspace';
  const label = [h('span', { class: 'proj-mark lang-' + appLang(), title: lang.name + ' · ' + lang.framework }, Mark(appLang())), h('span', { class: 'proj-name' }, name)];
  if (!workspace) return h('div', { class: 'project-switch fixed', title: S.state.root }, label);
  return h('div', { class: 'project-switch-wrap' },
    h('button', { class: 'project-switch', 'aria-haspopup': 'menu', 'aria-expanded': String(!!S.switcher), onclick: toggleSwitcher }, label, Icon('ChevronsUpDown')),
    S.switcher && ProjectMenu());
}

function toggleSwitcher(e) {
  if (e) e.stopPropagation();
  S.switcher = S.switcher ? null : { projects: null };
  if (S.switcher) {
    hubApi('GET', '/api/hub').then((hub) => {
      if (!S.switcher) return;
      S.switcher.projects = hub.projects || [];
      render();
    });
  }
  render();
}

document.addEventListener('click', (e) => {
  if (S.switcher && !e.target.closest('.project-switch-wrap')) { S.switcher = null; render(); }
});

function ProjectMenu() {
  const list = S.switcher.projects;
  return h('div', { class: 'menu project-menu', role: 'menu' },
    h('div', { class: 'menu-head' }, t('Projects'), S.hub && h('span', { class: 'muted', title: S.hub.root }, S.hub.folder)),
    list === null ? h('div', { class: 'menu-note' }, t('Reading…'))
      : list.map((p) => h('a', { class: 'menu-item' + (p.folder === S.folder ? ' on' : ''), role: 'menuitem', href: '/#/p/' + encodeURIComponent(p.folder) },
        h('span', { class: 'proj-lang lang-' + p.lang }, Mark(p.lang), (LANGS[p.lang] || LANGS.php).name), h('span', { class: 'grow' }, projectTitle(p.name || p.folder)),
        p.making && h('span', { class: 'muted' }, t('making…')), p.folder === S.folder && Icon('Check'))),
    h('div', { class: 'menu-sep' }),
    h('a', { class: 'menu-item', role: 'menuitem', href: '/#/' }, Icon('LayoutGrid'), t('All projects')),
    h('a', { class: 'menu-item', role: 'menuitem', href: '/#/new' }, Icon('Plus'), t('New project…')));
}

function Crumbs() {
  const sec = currentSection();
  return h('nav', { class: 'crumbs', 'aria-label': t('Where you are') },
    h('a', { href: hashFor(sec.id) }, sec.label),
    S.route.item && [h('span', { class: 'sep' }, '/'), h('span', { class: 'here' }, (sec.crumb && sec.crumb(S.route.item, S.route.tab)) || S.route.item)]);
}

function StudioTop() {
  const a = S.agent;
  return h('header', { class: 'top' },
    h('div', { class: 'top-start' },
      h('a', { class: 'mark-link', href: S.hub && S.hub.mode === 'workspace' ? '/#/' : hashFor('home'), title: S.hub && S.hub.mode === 'workspace' ? t('All projects') : t('Home'), 'aria-label': 'Highlevel' }, h('span', { class: 'mark' })),
      h('span', { class: 'slash' }, '/'),
      ProjectSwitcher(),
      h('span', { class: 'slash' }, '/'),
      Crumbs()),
    h('button', { class: 'search-box', onclick: () => openPalette(), 'aria-label': t('Search, or ask the agent (⌘K)') },
      Icon('Search'), h('span', {}, t('Search, or ask the agent…')), h('kbd', {}, isMac() ? '⌘K' : 'Ctrl K')),
    h('div', { class: 'top-end' },
      GitHubStar(true),
      h('div', { class: 'top-mid' }, StatusArea().slice(0, 2)),
      StatusArea()[2],
      h('button', { class: 'btn agent-btn' + (dockOpen() ? ' on' : ''), title: t('The agent ({keys})', { keys: isMac() ? '⌘J' : 'Ctrl J' }), onclick: toggleDock },
        h('i', { class: 'spark' + (a.running ? ' working' : '') }), t('Agent'))));
}

const isMac = () => /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

// ---------------------------------------------------------------- the bar of sections

function StudioNav() {
  const on = currentSection().id;
  const item = (s) => {
    const n = s.count ? s.count() : null;
    return h('a', { class: 'nav-item' + (s.id === on ? ' on' : ''), href: hashFor(s.id), title: s.label + (s.keys ? '  (g ' + s.keys + ')' : ''), 'aria-current': s.id === on ? 'page' : null, 'data-section': s.id },
      Icon(s.icon), h('span', { class: 'nav-label' }, s.label), h('span', { class: 'nav-end' }, n ? h('span', { class: 'nav-n' }, n) : '', s.keys && h('kbd', { class: 'nav-keys', 'aria-hidden': 'true' }, 'g ' + s.keys)));
  };
  const groups = [];
  for (const s of SECTIONS.filter((x) => !x.bottom && (!x.shown || x.shown()))) {
    if (!groups.length || groups[groups.length - 1].group !== (s.group || '')) groups.push({ group: s.group || '', items: [] });
    groups[groups.length - 1].items.push(s);
  }
  return h('nav', { class: 'nav', 'aria-label': t('Sections') },
    groups.map((g, i) => [i ? h('div', { class: 'nav-sep' }) : '', g.items.map(item)]),
    h('div', { class: 'nav-grow' }),
    SoundToggle('nav-item'),
    SECTIONS.filter((x) => x.bottom).map(item));
}

// ---------------------------------------------------------------- drawing

/// The scrolling parts of each section, where they were left.
S.scrolls = {};
const SCROLLERS = ['.studio-page', '.library', '.design', '.rail'];

function keepScrolls() {
  for (const sel of SCROLLERS) {
    const el = root.querySelector(sel);
    if (el) S.scrolls[S.route.section + sel] = el.scrollTop;
  }
}

function restoreScrolls() {
  for (const sel of SCROLLERS) {
    const el = root.querySelector(sel);
    const at = S.scrolls[S.route.section + sel];
    if (el && at) el.scrollTop = at;
  }
}

function renderStudio() {
  followView();
  keepScroll();
  keepScrolls();
  const sec = currentSection();
  const filtering = document.activeElement && document.activeElement.matches('.rail-filter, .filter-input');
  const focusedFilter = filtering ? document.activeElement.className : null;
  const kept = sec.keep ? sec.keep() : null;
  const drawer = root.querySelector('.drawer') || h('aside', { class: 'drawer', hidden: true });
  const dock = root.querySelector('.dock') || Dock();
  const rail = sec.rail ? sec.rail() : null;
  root.className = 'studio' + (S.drawer ? ' with-drawer' : '') + (dockOpen() ? ' dock-open' : '') + (rail ? '' : ' no-rail');
  root.style.setProperty('--dock-w', S.dock.width + 'px');
  // A section settles in as it is opened; drawn again as things change, it stays still.
  const here = sec.id + '/' + (S.route.item || '');
  const arriving = S.arrived !== here;
  S.arrived = here;
  root.replaceChildren(
    StudioTop(),
    StudioNav(),
    h('div', { class: 'work sec-' + sec.id + (arriving ? ' enter' : '') }, rail, sec.main(), drawer),
    dock);
  if (arriving) root.querySelector('.nav').classList.add('moved');
  if (!dockOpen()) dock.hidden = true; else dock.hidden = false;
  restoreScrolls();
  if (sec.settle) sec.settle(kept);
  if (focusedFilter) {
    const box = root.querySelector('.' + focusedFilter.split(' ')[0]);
    if (box) { box.focus(); box.setSelectionRange(box.value.length, box.value.length); }
  }
  settleStage();
  if (S.palette) drawPalette();
}

// ---------------------------------------------------------------- ⌘K

/// Everything the palette can do, for what is typed: the agent first when
/// words are typed, then places, things and commands that match.
function paletteItems(q) {
  const items = [];
  const add = (group, label, run, more) => items.push({ group, label, run, ...(more || {}) });
  for (const s of SECTIONS) add(t('Go to'), s.label, () => navigate(s.id), { icon: s.icon, keys: s.keys && 'g ' + s.keys });
  for (const m of models()) add(t('Models'), m.entry.name, () => navigate('models', m.entry.name), { icon: 'Database', sub: t.n(fieldsOf(m.entry.name).length, '{n} field', '{n} fields') + (m.entry.domain ? ' · ' + m.entry.domain : '') });
  for (const j of jobs()) add(t('Jobs'), j.entry.name, () => { navigate('storyboard'); openPanel('job', { job: j.entry.name }); }, { icon: 'Clock', sub: t.n((j.entry.steps || []).length, '{n} step', '{n} steps') });
  for (const a of actions()) add(t('Actions'), a.entry.name, () => { navigate('storyboard'); openPanel('action', { action: a.entry.name }); }, { icon: 'Zap', sub: t.n((a.entry.steps || []).length, '{n} step', '{n} steps') });
  for (const n of notifications()) add(t('Notifications'), n.entry.name, () => { navigate('storyboard'); openPanel('notification', { notification: n.entry.name }); }, { icon: 'Bell' });
  for (const r of routes()) add(t('Endpoints'), r.method + ' ' + r.path, () => navigate('api', r.method + ' ' + r.path), { icon: 'Webhook', sub: r.model + ' · ' + r.operation });
  for (const f of functions().filter((x) => x.kind !== 'standard')) add(t('Functions'), f.name, () => { navigate('functions'); openPanel('fn', { name: f.name }); }, { icon: 'SquareFunction', sub: f.kind });
  const cmd = (label, run, icon, keys) => add(t('Commands'), label, run, { icon, keys });
  cmd(t('Add a model'), () => openPanel('new-entity'), 'Plus');
  cmd(t('Add a job'), () => openPanel('new-job'), 'Plus');
  cmd(t('Add an action'), () => openPanel('new-action'), 'Plus');
  cmd(t('Add a notification'), () => openPanel('new-notification'), 'Plus');
  cmd(t('Review and apply'), () => openPanel('review'), 'Play');
  cmd(dockOpen() ? t('Close the agent') : t('Open the agent'), toggleDock, 'Sparkles', isMac() ? '⌘J' : 'Ctrl J');
  cmd(t('New conversation with the agent'), () => { openDock(true); newConversation(); }, 'Plus');
  cmd(t('Set up models with the wizard'), () => startWizard(), 'Blocks');
  for (const c of COMMANDS) if (!c.when || c.when()) cmd(c.label, c.run, c.icon, c.keys);
  for (const [key, label, icon] of THEMES) if (key !== theme()) cmd(t('Theme: {name}', { name: label }), () => setTheme(key), icon);
  if (S.state.app) cmd(t('Open the running app'), () => window.open(S.state.app, '_blank'), 'ExternalLink');
  if (S.hub && S.hub.mode === 'workspace') {
    cmd(t('All projects'), () => location.assign('/#/'), 'LayoutGrid');
    cmd(t('New project'), () => location.assign('/#/new'), 'FolderPlus');
  }
  const words = q.trim().toLowerCase();
  const scored = words ? items.map((x) => ({ ...x, score: matchScore(words, (x.label + ' ' + (x.sub || '') + ' ' + x.group).toLowerCase()) })).filter((x) => x.score > 0).sort((a, b) => b.score - a.score) : items.filter((x) => x.group === t('Go to') || x.group === t('Commands'));
  const out = scored.slice(0, 60);
  if (words) out.unshift({ group: t('Agent'), label: t('Ask the agent: “{question}”', { question: q.trim() }), run: () => askAgent(q.trim()), icon: 'Sparkles', ask: true });
  // A name typed as it is goes to it; words that match nothing well go to the agent.
  out.strong = words && scored.length && scored[0].score >= 80 ? 1 : 0;
  return out;
}

/// How well typed words match a label: whole words first, then a run of letters in order.
function matchScore(q, text) {
  if (text.startsWith(q)) return 100;
  if (text.includes(' ' + q) || text.includes('/' + q)) return 80;
  if (text.includes(q)) return 60;
  const parts = q.split(/\s+/).filter(Boolean);
  if (parts.length > 1 && parts.every((p) => text.includes(p))) return 50;
  let at = 0;
  for (const c of q) { at = text.indexOf(c, at); if (at < 0) return 0; at++; }
  return 20;
}

function openPalette(prefill) {
  S.palette = { q: prefill || '', at: 0 };
  drawPalette();
  const box = document.querySelector('.palette input');
  if (box) { box.focus(); box.setSelectionRange(box.value.length, box.value.length); }
}

function closePalette() {
  S.palette = null;
  const el = document.querySelector('.palette-shade');
  if (el) el.remove();
}

function drawPalette() {
  const p = S.palette;
  let shade = document.querySelector('.palette-shade');
  const items = paletteItems(p.q);
  p.items = items;
  if (p.at < 0) p.at = items.strong || 0;
  p.at = Math.min(p.at, Math.max(0, items.length - 1));
  const list = [];
  let group = null;
  items.forEach((x, i) => {
    if (x.group !== group) { group = x.group; list.push(h('div', { class: 'pal-group' }, group)); }
    list.push(h('button', { class: 'pal-item' + (i === p.at ? ' on' : '') + (x.ask ? ' ask' : ''), 'data-at': i, role: 'option', 'aria-selected': String(i === p.at),
      onmousemove: () => { if (p.at !== i) { p.at = i; drawPalette(); } },
      onclick: () => runPalette(i) },
    Icon(x.icon || 'ArrowRight'), h('span', { class: 'pal-label' }, x.label), x.sub && h('span', { class: 'pal-sub' }, x.sub), x.keys && h('kbd', {}, x.keys)));
  });
  if (!items.length) list.push(h('div', { class: 'pal-empty' }, t('Nothing matches.')));
  const listEl = h('div', { class: 'pal-list', role: 'listbox' }, list);
  if (!shade) {
    const box = h('input', { type: 'text', value: p.q, placeholder: t('Search the project, run a command, or ask the agent…'), spellcheck: 'false', autocomplete: 'off', 'aria-label': t('Search'),
      oninput: (e) => { p.q = e.target.value; p.at = -1; drawPalette(); },
      onkeydown: (e) => {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); p.at = (p.at + (e.key === 'ArrowDown' ? 1 : p.items.length - 1)) % Math.max(1, p.items.length); drawPalette(); }
        else if (e.key === 'Enter') { e.preventDefault(); runPalette(p.at); }
        else if (e.key === 'Escape') { e.preventDefault(); closePalette(); }
      } });
    shade = h('div', { class: 'palette-shade', onmousedown: (e) => { if (e.target === shade) closePalette(); } },
      h('div', { class: 'palette', role: 'dialog', 'aria-label': t('Search and commands') },
        h('div', { class: 'pal-input' }, Icon('Search'), box, h('kbd', {}, 'esc')),
        listEl,
        h('div', { class: 'pal-foot' }, h('span', {}, t('{keys} to move', { keys: h('kbd', {}, '↑↓') })), h('span', {}, t('{key} to open', { key: h('kbd', {}, '↵') })), h('span', {}, t('Type words to ask the agent')))));
    document.body.append(shade);
  } else {
    shade.querySelector('.pal-list').replaceWith(listEl);
  }
  const on = listEl.querySelector('.pal-item.on');
  if (on) on.scrollIntoView({ block: 'nearest' });
}

function runPalette(i) {
  const x = S.palette && S.palette.items[i];
  if (!x) return;
  closePalette();
  x.run();
}

// ---------------------------------------------------------------- keys

S.keyPrefix = null;
document.addEventListener('keydown', (e) => {
  if (S.wizard || S.asking || !S.state) return;
  const mod = e.metaKey || e.ctrlKey;
  if (mod && e.key.toLowerCase() === 'k') { e.preventDefault(); if (S.palette) closePalette(); else openPalette(); return; }
  if (mod && e.key.toLowerCase() === 'j') { e.preventDefault(); toggleDock(); return; }
  const el = document.activeElement;
  const typingHere = el && (/^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) || el.isContentEditable);
  if (typingHere || mod || e.altKey || S.palette) return;
  if (e.key === '/') { e.preventDefault(); openDock(true); return; }
  if (S.keyPrefix === 'g') {
    S.keyPrefix = null;
    const sec = SECTIONS.find((s) => s.keys === e.key);
    if (sec) { e.preventDefault(); navigate(sec.id); }
    return;
  }
  if (e.key === 'g') { S.keyPrefix = 'g'; setTimeout(() => { S.keyPrefix = null; }, 1200); }
});

// ---------------------------------------------------------------- home

S.home = { input: '' };

function Home() {
  const st = S.state;
  const m = S.make;
  // A project being made shows that first, and nothing else: it is minutes of output.
  if (m.running || (m.ok !== null && sessionStorage.getItem('highlevel-making') === (S.folder || ''))) return MakingPage();
  const name = projectTitle(appEntry().name || st.folder);
  const lang = LANGS[appLang()] || LANGS.php;
  const conn = (appEntry().connections || {}).default || 'sqlite';
  return h('main', { class: 'studio-page home' },
    h('div', { class: 'home-band', 'aria-hidden': 'true' }, Contours({ w: 1440, h: 360, seed: 7, lines: 12, level: 6, scale: 460 })),
    h('div', { class: 'home-inner' },
      h('header', { class: 'home-head' },
        h('div', {},
          h('h1', {}, name),
          h('p', { class: 'home-meta' },
            h('span', { class: 'proj-mark lang-' + appLang(), title: lang.name }, Mark(appLang())), lang.framework, h('span', { class: 'dot-sep' }), t('Database: {name}', { name: { sqlite: 'SQLite', mysql: 'MySQL', pgsql: 'PostgreSQL', mariadb: 'MariaDB', sqlsrv: 'SQL Server' }[conn] || conn }),
            h('span', { class: 'dot-sep' }), h('span', { class: 'muted mono', title: st.root }, st.root))),
        h('div', { class: 'home-actions' },
          st.app && h('a', { class: 'btn', href: st.app, target: '_blank', rel: 'noreferrer' }, Icon('ExternalLink'), t('Open the app')))),
      AskHero(),
      !madeHere() && MakeCard(),
      Overview(),
      h('div', { class: 'home-grid' },
        h('div', { class: 'home-col' }, Checklist()),
        h('div', { class: 'home-col' }, Health(), Activity()))));
}

/// The agent, as the first thing on the home page.
function AskHero() {
  // Building without an agent, as chosen: the home says what does the same by hand.
  if (localStorage.getItem('highlevel-agent') === 'no') {
    return h('section', { class: 'ask-hero quiet' },
      h('div', { class: 'ask-hero-title' }, Icon('Layers'), h('div', {}, h('h2', {}, models().length ? t('What changes next?') : t('Start with the data')),
        h('p', {}, t('You chose to build without an agent. Each section on the left does its part by hand: Models first, then who may do what, then the pages.')))),
      h('div', { class: 'actions' },
        button([Icon('Database'), models().length ? t('Open Models') : t('Add the first model')], () => navigate('models'), 'primary'),
        button([Icon('Sparkles'), t('Add an agent')], () => { localStorage.removeItem('highlevel-agent'); openDock(true); render(); }, 'ghost')));
  }
  const ready = agentReady();
  const send = () => {
    const text = S.home.input.trim();
    if (!text) return;
    S.home.input = '';
    askAgent(text);
    render();
  };
  return h('section', { class: 'ask-hero' },
    h('h2', { class: 'ask-hero-head' }, models().length ? t('What changes next?') : t('What is this app?')),
    h('div', { class: 'ask-hero-box' + (ready ? '' : ' off') },
      h('textarea', { class: 'hero-input', rows: '2', disabled: !ready, value: S.home.input,
        placeholder: !ready ? t('Connect {agent} in the agent panel to start', { agent: harness().name }) : models().length ? t('Members can cancel a booking up to 24 hours before.') : t('A booking system for a climbing gym. Members book sessions, staff approve them.'),
        oninput: (e) => { S.home.input = e.target.value; },
        onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(); } } }),
      ready ? h('button', { class: 'send', 'aria-label': t('Ask the agent'), onclick: send }, Icon('ArrowUp')) : button(t('Connect'), () => openDock(true), 'primary')),
    ready && !dockOpen() && h('div', { class: 'ideas row' }, agentIdeas().map(Idea)));
}

/// Something to ask the agent, as a quiet line of words that points on when the pointer is over it.
function Idea(idea) {
  return h('button', { class: 'idea', onclick: () => askAgent(idea) }, h('span', {}, idea), Icon('ArrowRight', 'idea-go'));
}

function MakeCard() {
  return h('section', { class: 'card make-card' },
    h('header', { class: 'card-head' }, h('h3', {}, S.state.unfinished ? t('Finish making the app') : t('Make the app'))),
    MakeApp(appLang(), !!S.state.ui));
}

/// The steps of `highlevel new` as it runs, from the commands it prints.
const MAKE_STEPS = [
  [/composer create-project/, t('The Laravel starter kit')],
  [/laravel new/, t('The Laravel starter kit')],
  [/shadcn add/, t('Highlevel’s components for the kit')],
  [/composer install/, t('PHP packages')],
  [/npm install|pnpm install/, t('JavaScript packages')],
  [/^copy /, t('The Laravel starter kit')],
  [/composer run-script/, t('The kit’s own setup')],
  [/cp \.env\.example/, t('The app’s settings')],
  [/highlevel init/, t('The entries')],
  [/highlevel add api|highlevel add ui/, t('The API and the pages')],
  [/install:api|HasApiTokens/, t('Sign-in for the API')],
  [/^set .* in \.env/, t('The database’s settings')],
  [/highlevel apply/, t('The code, from the entries')],
  [/go mod tidy/, t('Go modules')],
  [/key:generate/, t('The app’s key')],
  [/migrate/, t('The database')],
  [/npm run build/, t('The pages')],
  [/highlevel:user|--admin|first admin/i, t('The first admin')],
];

function makeSteps() {
  const out = [];
  for (const line of S.make.lines) {
    if (!/^==> /.test(line)) continue;
    const step = line.replace(/^==> /, '');
    const found = MAKE_STEPS.find(([re]) => re.test(step));
    const label = found ? found[1] : step;
    if (!out.length || out[out.length - 1].label !== label) out.push({ label, line });
  }
  return out;
}

/// The steps `highlevel new` has come to: those done, the one it is on, and the one that failed.
function MakeSteps() {
  const m = S.make;
  const steps = makeSteps();
  const done = !m.running;
  const ok = done && m.ok === true;
  return h('ol', { class: 'make-steps' }, steps.map((s, i) => {
    const current = i === steps.length - 1 && !done;
    const failed = i === steps.length - 1 && done && !ok;
    return h('li', { class: current ? 'now' : failed ? 'bad' : 'ok' }, h('i', {}, current ? Icon('LoaderCircle', 'spin') : failed ? Icon('X') : Icon('Check')), s.label);
  }), !done && !steps.length && h('li', { class: 'now' }, h('i', {}, Icon('LoaderCircle', 'spin')), t('Starting')));
}

/// What `highlevel new` said once the app was made: how to sign in, with
/// the password it shows once; a command still to run for the first admin;
/// and what is still to do.
function makeDone() {
  const lines = S.make.lines;
  const at = lines.findIndex((l) => /^Made /.test(l));
  if (at < 0) return null;
  const rest = lines.slice(at + 1);
  const out = { still: [], sign: null, commands: [] };
  for (let i = 0; i < rest.length; i++) {
    const line = rest[i];
    if (/^Still to do/.test(line)) {
      while (i + 1 < rest.length && /^ {2}- /.test(rest[i + 1])) out.still.push(rest[++i].slice(4));
      continue;
    }
    const who = /^To sign in(?: as (.+))?:$/.exec(line);
    if (who) {
      out.sign = { who: who[1] || '' };
      while (i + 1 < rest.length && /^ {2}(at|email|password) +/.test(rest[i + 1])) {
        const [, key, value] = /^ {2}(\w+) +(.*)$/.exec(rest[++i]);
        out.sign[key] = value;
      }
      continue;
    }
    // "… run in the app's folder:" and the command on the line after it.
    if (/:$/.test(line) && /^ {2}\S/.test(rest[i + 1] || '') && !/^To see the app/.test(line)) {
      out.commands.push({ text: line, command: rest[++i].trim(), then: /^It shows the password/.test(rest[i + 1] || '') ? rest[++i] : '' });
    }
  }
  return out;
}

/// Once the app is made: how to sign in, what is still to do, how to run it.
function MadeNotes() {
  const done = makeDone();
  if (!done) return null;
  const sign = done.sign;
  const password = sign && sign.password ? /^(\S+)(?:\s+\((.*)\))?$/.exec(sign.password) : null;
  const once = password && password[2] && /shown this once/.test(password[2]);
  const copy = (text) => { navigator.clipboard && navigator.clipboard.writeText(text).then(() => toast(t('Copied.')), () => {}); };
  return h('div', { class: 'made-notes' },
    sign && h('section', { class: 'made-card sign-in' },
      h('header', {}, Icon('KeyRound'), h('h3', {}, /first admin/.test(sign.who) ? t('Sign in as the first admin') : t('Sign in to the app'))),
      h('dl', {},
        sign.at && [h('dt', {}, t('At')), h('dd', {}, h('code', {}, sign.at))],
        sign.email && [h('dt', {}, t('Email')), h('dd', {}, h('code', {}, sign.email))],
        password && [h('dt', {}, t('Password')), h('dd', {}, h('code', { class: 'secret' }, once ? password[1] : sign.password),
          once && h('button', { class: 'icon-btn', title: t('Copy the password'), 'aria-label': t('Copy the password'), onclick: () => copy(password[1]) }, Icon('Copy')))]),
      once && h('p', { class: 'muted' }, t('Shown this once: copy it now. {more}.', { more: About(password[2].replace(/^shown this once: /, '').replace(/^./, (c) => c.toUpperCase())) }))),
    done.commands.map((c) => h('section', { class: 'made-card' },
      h('header', {}, Icon('KeyRound'), h('h3', {}, t('Your first login'))),
      h('p', {}, c.text.replace(/:$/, '.')), h('pre', { class: 'code' }, c.command), c.then && h('p', { class: 'muted' }, c.then))),
    done.still.length > 0 && h('section', { class: 'made-card' },
      h('header', {}, Icon('ListChecks'), h('h3', {}, t('Still to do'))),
      h('ul', {}, done.still.map((line) => h('li', {}, About(line)))),
      h('p', { class: 'muted' }, About(t('`highlevel doctor` checks these again.')))),
    h('section', { class: 'made-card' },
      h('header', {}, Icon('Play'), h('h3', {}, t('Run it'))),
      RunAdvice()));
}

/// `highlevel new` running for this project: its steps, and its output as it comes.
function MakingPage() {
  const m = S.make;
  const name = projectTitle(appEntry().name || S.state.folder);
  const done = !m.running;
  const ok = done && m.ok === true;
  const finish = () => { sessionStorage.removeItem('highlevel-making'); render(); afterMade(); };
  // Stopped for want of a program: Setup installs it, and making it again before then stops the same way.
  const lacks = makeLacks() !== null;
  const setup = makeLacks();
  const log = h('pre', { class: 'make-log terminal', 'aria-live': 'polite' }, MakeLines());
  requestAnimationFrame(() => { log.scrollTop = log.scrollHeight; });
  return h('main', { class: 'studio-page making' },
    h('div', { class: 'making-inner' },
      h('header', { class: 'making-head' },
        done ? (ok ? h('span', { class: 'big-state ok' }, Icon('CircleCheck')) : h('span', { class: 'big-state bad' }, Icon('CircleAlert'))) : h('span', { class: 'big-state now' }, Icon('LoaderCircle', 'spin')),
        h('div', {},
          h('h1', {}, done ? (ok ? t('{name} is ready', { name }) : m.stopping ? t('Stopped before it finished') : t('The app was not finished')) : t('Setting up {name}', { name })),
          h('p', { class: 'muted' }, done
            ? (ok ? t('The {framework} app is made around the entries.', { framework: (LANGS[appLang()] || LANGS.php).framework })
              : lacks ? t('A program it needs is missing; its last lines say which.') + ' ' + (setup ? t('Install it with Setup, then make the app again.') : t('Install it, then make the app again.'))
                : makeTrouble() ? t('{problem}. {next}', { problem: makeTrouble().title, next: makingAgain() })
                  : t('Its last lines say why.') + ' ' + makingAgain())
            : [t('Running {command} in the project’s folder. It takes a few minutes.', { command: code(m.command || 'highlevel new') }), ' ', h('span', { class: 'make-took' }, makeTook())])),
        h('div', { class: 'making-actions' },
          !done && button(m.stopping ? t('Stop now') : t('Stop'), stopMake, 'danger'),
          setup && button([Icon('Download'), t('Install it with Setup')], () => location.assign(setup), 'primary'),
          done && !ok && button(t('Make it again'), startMake, setup ? '' : 'primary'),
          done && button(ok ? [Icon('ArrowRight'), t('Open the project')] : t('Open the project'), finish, ok ? 'primary' : ''))),
      ok && MadeNotes(),
      MakeSteps(),
      done && !ok && !m.stopping && MakeTrouble(),
      h('div', { class: 'terminal-frame' }, h('div', { class: 'terminal-bar' }, h('i'), h('i'), h('i'), h('span', {}, 'highlevel new')), log)));
}

/// Once the app is made: what the person asked of the agent when making the project, it now does.
function afterMade() {
  const asked = sessionStorage.getItem('highlevel-describe:' + S.folder);
  if (!asked) return;
  sessionStorage.removeItem('highlevel-describe:' + S.folder);
  if (agentReady()) askAgent(asked);
  else { S.home.input = asked; openDock(true); render(); }
}

function Overview() {
  const ui = S.state.ui || {};
  const tiles = [
    [t('Models'), models().length, 'Database', () => navigate('models')],
    [t('Endpoints'), routes().length, 'Webhook', () => navigate('api')],
    [t('Jobs'), jobs().length, 'Clock', () => navigate('storyboard')],
    [t('Actions'), actions().length, 'Zap', () => navigate('storyboard')],
    [t('Notifications'), notifications().length, 'Bell', () => navigate('storyboard')],
    [t('Pages'), (ui.pages || []).length, 'AppWindow', () => navigate('pages')],
  ];
  const sketch = SchemaSketch(schemaNames().map((name) => ({ name, kit: !named('model', name), to: fieldsOf(name).filter((f) => f.type === 'belongs_to').map((f) => f.model) })));
  return h('section', { class: 'card app-card' + (sketch ? ' with-sketch' : '') },
    h('header', { class: 'card-head' }, h('h3', {}, t('The app'))),
    h('div', { class: 'app-body' },
      sketch && h('button', { class: 'schema-sketch', title: t('Schema'), 'aria-label': t('Schema'), onclick: () => navigate('models') }, sketch),
      h('div', { class: 'tiles' }, tiles.map(([label, n, icon, go]) => h('button', { class: 'tile' + (n ? '' : ' none'), onclick: go },
        h('span', { class: 'tile-label' }, Icon(icon), label), h('strong', {}, n))))));
}

/// An app's models, drawn small: a box for each, a line for each "belongs to",
/// in columns by how far down a chain of them each is, as the Schema screen
/// puts them. `nodes` are `{ name, to, kit }`; nothing is drawn for none.
function SchemaSketch(nodes, small) {
  if (!nodes || !nodes.length) return null;
  const W = small ? 76 : 116, H = small ? 20 : 30, GX = small ? 22 : 40, GY = small ? 7 : 12, MOST = small ? 4 : 5;
  const by = Object.fromEntries(nodes.map((n) => [n.name, n]));
  const depth = {};
  const of = (name, seen) => {
    if (depth[name] !== undefined) return depth[name];
    if (seen.has(name)) return 0;
    seen.add(name);
    const ups = (by[name].to || []).filter((m) => m !== name && by[m]).map((m) => of(m, seen) + 1);
    return (depth[name] = ups.length ? Math.max(...ups) : 0);
  };
  for (const n of nodes) of(n.name, new Set());
  // Each depth a column, cut into short columns so that the drawing stays low.
  const columns = [];
  for (const d of [...new Set(Object.values(depth))].sort((x, y) => x - y)) {
    const here = nodes.filter((n) => depth[n.name] === d).map((n) => n.name);
    for (let i = 0; i < here.length; i += MOST) columns.push(here.slice(i, i + MOST));
  }
  const tall = Math.max(...columns.map((c) => c.length));
  const at = {};
  columns.forEach((col, c) => col.forEach((n, i) => { at[n] = [c * (W + GX) + 1, ((tall - col.length) / 2 + i) * (H + GY) + 1]; }));
  const width = columns.length * (W + GX) - GX + 2;
  const height = tall * (H + GY) - GY + 2;
  const ns = 'http://www.w3.org/2000/svg';
  const el = (tag, attrs, text) => { const e = document.createElementNS(ns, tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v); if (text) e.textContent = text; return e; };
  const svg = el('svg', { class: 'sketch' + (small ? ' small' : ''), viewBox: `0 0 ${width} ${height}`, width, height, 'aria-hidden': 'true' });
  const seen = new Set();
  for (const n of nodes) {
    for (const to of n.to || []) {
      if (!at[to] || seen.has(n.name + '>' + to)) continue;
      seen.add(n.name + '>' + to);
      const [x1, y1] = at[n.name];
      const [x2, y2] = at[to];
      const a = y1 + H / 2;
      const b = y2 + H / 2;
      let d;
      if (to === n.name) d = `M${x1 + W},${a - H / 5} c${GX / 2},0 ${GX / 2},${(2 * H) / 5} 0,${(2 * H) / 5}`;
      else if (x2 + W <= x1) { const bend = (x1 - x2 - W) / 2; d = `M${x1},${a} C${x1 - bend},${a} ${x2 + W + bend},${b} ${x2 + W},${b}`; }
      else if (x2 >= x1 + W) { const bend = (x2 - x1 - W) / 2; d = `M${x1 + W},${a} C${x1 + W + bend},${a} ${x2 - bend},${b} ${x2},${b}`; }
      else d = `M${x1},${a} C${x1 - GX / 2},${a} ${x2 - GX / 2},${b} ${x2},${b}`;
      svg.append(el('path', { class: 'sketch-edge', d }));
    }
  }
  const most = small ? 10 : 15;
  for (const n of nodes) {
    const [x, y] = at[n.name];
    const g = el('g', { class: 'sketch-box' + (n.kit ? ' kit' : '') });
    g.append(el('rect', { x, y, width: W, height: H, rx: small ? 5 : 7 }));
    g.append(el('text', { x: x + (small ? 7 : 12), y: y + H / 2 + (small ? 3.5 : 4) }, n.name.length > most ? n.name.slice(0, most - 1) + '…' : n.name));
    svg.append(g);
  }
  return svg;
}

function Health() {
  const problems = blockers();
  const pending = pendingCount();
  const plan = (S.state.status && S.state.status.pending) || {};
  const schema = (plan.schema || []).slice(0, 4);
  const rows = [];
  if (problems.length) {
    rows.push(h('div', { class: 'health-row bad' }, Icon('CircleAlert'), h('div', { class: 'grow' },
      h('strong', {}, t.n(problems.length, '{n} problem', '{n} problems')),
      h('ul', {}, problems.slice(0, 3).map((p) => h('li', {}, p.text, p.at && h('span', { class: 'at' }, p.at))))),
    button([Icon('Sparkles'), t('Fix with the agent')], () => askAgent(t.n(problems.length, 'Fix this problem the check finds: {problems}', 'Fix these problems the check finds: {problems}', { problems: problems.map((p) => p.text).join(' ') })))));
  } else {
    rows.push(h('div', { class: 'health-row ok' }, Icon('CircleCheck'), h('div', { class: 'grow' }, h('strong', {}, t('The entries are valid')), h('span', { class: 'muted' }, t('Every check passes.')))));
  }
  if (pending) {
    rows.push(h('div', { class: 'health-row warn' }, Icon('Layers'), h('div', { class: 'grow' },
      h('strong', {}, t.n(pending, '{n} change to apply', '{n} changes to apply')),
      schema.length ? h('ul', {}, schema.map((x) => h('li', { class: x.destructive ? 'destructive' : '' }, x.text))) : h('span', { class: 'muted' }, t('Code the entries ask for, not written yet.'))),
    button(t('Review'), () => openPanel('review'), 'primary')));
  } else if (madeHere()) {
    rows.push(h('div', { class: 'health-row ok' }, Icon('CircleCheck'), h('div', { class: 'grow' }, h('strong', {}, t('The code is up to date')), h('span', { class: 'muted' }, t('Everything the entries ask for is applied.')))));
  }
  rows.push(S.state.app
    ? h('div', { class: 'health-row ok' }, Icon('Activity'), h('div', { class: 'grow' }, h('strong', {}, t('Running')), h('span', { class: 'muted' }, S.state.app)), h('a', { class: 'btn', href: S.state.app, target: '_blank', rel: 'noreferrer' }, t('Open')))
    : h('div', { class: 'health-row quiet' }, Icon('Square'), h('div', { class: 'grow' }, h('strong', {}, madeHere() ? t('Not running') : t('No app yet')),
      h('span', { class: 'muted' }, madeHere() ? RunAdvice(true) : t('Make the app to run it.')))));
  return h('section', { class: 'card' }, h('header', { class: 'card-head' }, h('h3', {}, t('Health'))), rows);
}

function Checklist() {
  const ms = models();
  const guarded = ms.length && ms.every((m) => policyOf(m.entry.name));
  const steps = [
    [ms.length > 0, t('Describe the data'), t('Models and their fields'), () => (ms.length ? navigate('models') : askAgent(t('Help me describe the data this app keeps: suggest the models and their fields.')))],
    [!!guarded, t('Decide who may do what'), t('A policy for each model'), () => navigate('models')],
    // Made from the card above it, while there is one.
    [madeHere(), t('Make the app'), t('The {framework} app around the entries', { framework: (LANGS[appLang()] || LANGS.php).framework }), null],
    [madeHere() && !pendingCount() && !blockers().length, t('Apply the entries'), t('Write the code they ask for'), () => openPanel('review')],
    [!!S.state.app, t('Run it'), t('Run `highlevel dev` in the project’s folder'), null],
  ];
  const done = steps.filter((s) => s[0]).length;
  const next = steps.findIndex((s) => !s[0]);
  return h('section', { class: 'card' },
    h('header', { class: 'card-head' }, h('h3', {}, t('Getting started')), h('span', { class: 'muted' }, t('{done} of {total}', { done, total: steps.length }))),
    h('div', { class: 'progress' }, h('i', { style: 'width:' + Math.round((done / steps.length) * 100) + '%' })),
    h('ol', { class: 'checklist' }, steps.map(([ok, label, sub, go], i) => h('li', { class: ok ? 'ok' : i === next ? 'next' : '', style: '--i:' + i },
      h('i', {}, ok ? Icon('Check') : ''), h('span', { class: 'grow', title: sub }, label),
      !ok && go && h('button', { class: 'linkbtn', onclick: go }, t('Start'))))));
}

function Activity() {
  const turns = agentTurns().filter((t) => t.user).slice(-4).reverse();
  return h('section', { class: 'card' },
    h('header', { class: 'card-head' }, h('h3', {}, t('With the agent')), turns.length > 0 && h('button', { class: 'linkbtn', onclick: () => openDock(true) }, t('Open'))),
    turns.length
      ? h('ul', { class: 'activity' }, turns.map((turn) => h('li', {},
        h('i', { class: 'spark' + (!turn.done && S.agent.running ? ' working' : '') }),
        h('div', { class: 'grow' }, h('span', { class: 'asked' }, turn.user.text),
          h('span', { class: 'muted' }, !turn.done ? t('Working…') : turn.changes ? (turn.undone ? t('Undone') : t.n(turn.changes.files.length, 'Changed {n} file', 'Changed {n} files')) : turn.done.ok ? t('Answered') : t('Stopped'))))))
      : para(h('span', { class: 'muted' }, t('Nothing asked yet. What you ask, and what the agent changed for it, is listed here.'))));
}

// ---------------------------------------------------------------- settings

S.settings = { tools: null };

function SettingsPage() {
  const st = S.state;
  const app = appEntry();
  const lang = LANGS[appLang()] || LANGS.php;
  const agents = S.agent.status && S.agent.status.agents;
  if (S.settings.tools === null) {
    S.settings.tools = false;
    hubApi('GET', '/api/setup').then((r) => { S.settings.tools = r; if (S.route.section === 'settings') render(); });
  }
  const row = (label, value, action) => h('div', { class: 'set-row' }, h('span', { class: 'set-label' }, label), h('span', { class: 'set-value' }, value), action || '');
  return h('main', { class: 'studio-page settings' },
    h('header', { class: 'page-head slim' }, h('div', { class: 'page-head-main' }, h('h1', {}, t('Settings')))),
    h('div', { class: 'page-inner' },
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, t('Project'))),
        row(t('Name'), app.name || '—', button(t('Edit'), () => openPanel('app'))),
        row(t('Language'), lang.name + ' · ' + lang.framework),
        row(t('Database'), DB_NAMES[(app.connections || {}).default || 'sqlite'] || (app.connections || {}).default),
        row(t('Folder'), h('code', {}, st.root)),
        row('Highlevel', st.version + (app.highlevel ? ' · ' + t('the project asks for {version}', { version: app.highlevel }) : ''))),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, t('Agent'))),
        Object.entries(HARNESSES).map(([key, info]) => {
          const st = agents && agents[key];
          const on = key === harnessKey();
          return row(info.name, !st ? t('Checking…') : !st.installed ? t('Not installed') : st.signed_in ? (st.method ? t('{version}, signed in {method}', { version: st.version, method: t.sent(st.method) }) : t('{version}, signed in', { version: st.version })) : t('{version}, not signed in', { version: st.version }),
            on ? h('span', { class: 'tag on' }, t('In use')) : button(t('Use it'), () => { localStorage.setItem('highlevel-agent', key); render(); agentStatus(); }));
        }),
        h('p', { class: 'muted card-note' }, t('The agent runs on this computer with Highlevel’s operations as its tools. A conversation is with one agent: changing it starts the next one anew.'))),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, t('Console'))),
        row(t('Language'), LanguagePicker('roomy')),
        row(t('Appearance'), h('div', { class: 'seg-control' }, THEMES.map(([key, label, icon]) => h('button', { class: key === theme() ? 'on' : '', onclick: () => setTheme(key) }, Icon(icon), label)))),
        row(t('Sounds'), h('div', { class: 'seg-control' }, [[true, t('On'), 'Volume2'], [false, t('Off'), 'VolumeX']].map(([on, label, icon]) => h('button', { class: on === Sound.enabled() ? 'on' : '', onclick: () => { Sound.set(on); render(); } }, Icon(icon), label))), h('span', { class: 'muted' }, t('A click as you press, a chime when something long is done')))),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, t('Tools on this computer')), button(t('Check again'), () => { S.settings.tools = null; render(); })),
        !S.settings.tools ? para(h('span', { class: 'muted' }, t('Checking…'))) : ToolList(S.settings.tools, null)),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, t('Models, step by step'))),
        row(t('Wizard'), t('Name the models, their fields and who may do what, in a few steps'), button(t('Start'), () => startWizard())))));
}

/// The tools, each with its version or what is wrong; `only` keeps those of some stacks.
function ToolList(setup, only) {
  const wanted = only ? new Set(setup.stacks.filter((s) => only.includes(s.key)).flatMap((s) => s.needs)) : null;
  return h('ul', { class: 'tools-list' }, setup.tools.filter((x) => !wanted || wanted.has(x.key)).map((x) => h('li', { class: x.ok ? 'ok' : 'missing' },
    h('i', { class: 'tool-state' }, x.ok ? Icon('Check') : Icon('X')),
    h('div', { class: 'grow' }, h('strong', {}, t.sent(x.name)), h('span', { class: 'muted' }, t.sent(x.about)), !x.ok && x.problem && h('p', { class: 'tool-problem' }, About(t.sent(x.problem)))),
    h('span', { class: 'tool-version' }, x.ok || x.version ? x.version : t('Not installed')))));
}

// ---------------------------------------------------------------- the sections

addSection({ id: 'home', label: t('Home'), icon: 'House', order: 0, keys: 'h', main: Home });
addSection({ id: 'storyboard', label: t('Storyboard'), icon: 'PanelsTopLeft', order: 20, group: 'build', keys: 's', view: 'board', rail: () => Rail(), main: () => Stage() });
addSection({ id: 'entry', label: t('Entry points'), icon: 'Waypoints', order: 30, group: 'build', keys: 'e', view: 'entry', rail: () => EntryRail(), main: () => Stage(), settle: () => filterEntries(), count: () => entryCount() || null });
addSection({ id: 'pages', label: t('Pages'), icon: 'AppWindow', order: 50, group: 'look', keys: 'p', view: 'pages', rail: () => PagesRail(), main: () => Pages(), keep: () => keepPages(), settle: (kept) => settlePages(kept) });
addSection({ id: 'design', label: t('Design'), icon: 'Palette', order: 60, group: 'look', keys: 'd', view: 'design', rail: () => DesignRail(), main: () => Design() });
addSection({ id: 'functions', label: t('Functions'), icon: 'SquareFunction', order: 35, group: 'build', keys: 'f', view: 'library', rail: () => LibraryRail(), main: () => Library(), settle: () => filterLibrary(), count: () => functions().filter((f) => f.kind === 'native').length || null });
addSection({ id: 'settings', label: t('Settings'), icon: 'Settings', order: 100, bottom: true, keys: ',', main: SettingsPage });
