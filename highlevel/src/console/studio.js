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
function Icon(name, cls) {
  const el = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  el.setAttribute('class', 'lu' + (cls ? ' ' + cls : ''));
  el.setAttribute('viewBox', '0 0 24 24');
  el.setAttribute('aria-hidden', 'true');
  for (const [key, value] of Object.entries({ fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })) el.setAttribute(key, value);
  el.innerHTML = (typeof UI_ICONS !== 'undefined' && UI_ICONS[name]) || '';
  return el;
}

// ---------------------------------------------------------------- light and dark

const THEMES = [['system', 'System', 'Monitor'], ['light', 'Light', 'Sun'], ['dark', 'Dark', 'Moon']];
const theme = () => localStorage.getItem('highlevel-theme') || 'system';
function applyTheme() { document.documentElement.dataset.theme = theme(); }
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
    ? h('button', { class: 'pill bad', title: stuck[0].text, onclick: review }, bad ? (bad === 1 ? '1 problem' : bad + ' problems') : 'The plan cannot be made', said)
    : blocked
      ? h('button', { class: 'pill bad blocked', title: blocked.reason, onclick: review }, blocked.last ? 'Not applied' : 'Apply blocked', h('span', { class: 'said' }, blocked.reason))
      : unmigrated
        ? h('button', { class: 'pill bad unmigrated', title: unmigrated.reason, onclick: review }, 'Not migrated', h('span', { class: 'said' }, unmigrated.reason))
        : noApp
          ? h('button', { class: 'pill noapp', title: 'This folder is not ' + (LANGS[appLang()] || LANGS.php).an + ' app yet. Home makes it; Review writes the code here all the same.', onclick: () => navigate('home') }, 'No app yet')
          : h('span', { class: 'pill ok' }, 'No problems');
  const running = live
    ? h('a', { class: 'pill live', href: st.app, target: '_blank', rel: 'noreferrer' }, h('i', { class: 'dot' }), 'Running at ' + st.app.replace(/^https?:\/\//, ''))
    : !noApp && h('span', { class: 'pill quiet', title: 'Run `highlevel dev` in the project to run the app beside the console and apply changes as you make them.' }, 'Not running');
  const apply = stuck.length
    ? h('button', { class: 'btn bad', onclick: review }, 'Cannot apply')
    : blocked
      ? h('button', { class: 'btn bad', onclick: review }, 'Blocked ', h('b', { class: 'count' }, pending))
      : unmigrated
        ? h('button', { class: 'btn bad', onclick: review }, 'Migration failed')
        // Under `dev`, applying lasts until the database has followed.
        // With no app yet, making it is the way on: the code can still be reviewed and written.
        : h('button', { class: 'btn ' + (pending && !applying && !noApp ? 'primary' : ''), onclick: review },
          !pending ? (applying ? 'Applying' : 'Applied') : applying ? 'Applying ' : live ? 'Apply ' : 'Review and apply ', pending ? h('b', { class: 'count' }, pending) : '');
  return [pill, running, apply];
}

/// The project, and in a work directory, a way to the others.
function ProjectSwitcher() {
  const name = projectTitle(appEntry().name || S.state.folder || S.folder);
  const lang = LANGS[appLang()] || LANGS.php;
  const workspace = S.hub && S.hub.mode === 'workspace';
  const label = [h('span', { class: 'proj-lang lang-' + appLang(), title: lang.framework }, Mark(appLang()), lang.name), h('span', { class: 'proj-name' }, name)];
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
    h('div', { class: 'menu-head' }, 'Projects', S.hub && h('span', { class: 'muted', title: S.hub.root }, S.hub.folder)),
    list === null ? h('div', { class: 'menu-note' }, 'Reading…')
      : list.map((p) => h('a', { class: 'menu-item' + (p.folder === S.folder ? ' on' : ''), role: 'menuitem', href: '/#/p/' + encodeURIComponent(p.folder) },
        h('span', { class: 'proj-lang lang-' + p.lang }, Mark(p.lang), (LANGS[p.lang] || LANGS.php).name), h('span', { class: 'grow' }, projectTitle(p.name || p.folder)),
        p.making && h('span', { class: 'muted' }, 'making…'), p.folder === S.folder && Icon('Check'))),
    h('div', { class: 'menu-sep' }),
    h('a', { class: 'menu-item', role: 'menuitem', href: '/#/' }, Icon('LayoutGrid'), 'All projects'),
    h('a', { class: 'menu-item', role: 'menuitem', href: '/#/new' }, Icon('Plus'), 'New project…'));
}

function Crumbs() {
  const sec = currentSection();
  return h('nav', { class: 'crumbs', 'aria-label': 'Where you are' },
    h('a', { href: hashFor(sec.id) }, sec.label),
    S.route.item && [h('span', { class: 'sep' }, '/'), h('span', { class: 'here' }, (sec.crumb && sec.crumb(S.route.item, S.route.tab)) || S.route.item)]);
}

function StudioTop() {
  const a = S.agent;
  return h('header', { class: 'top' },
    h('div', { class: 'top-start' },
      h('a', { class: 'mark-link', href: S.hub && S.hub.mode === 'workspace' ? '/#/' : hashFor('home'), title: S.hub && S.hub.mode === 'workspace' ? 'All projects' : 'Home', 'aria-label': 'Highlevel' }, h('span', { class: 'mark' })),
      h('span', { class: 'slash' }, '/'),
      ProjectSwitcher(),
      h('span', { class: 'slash' }, '/'),
      Crumbs()),
    h('button', { class: 'search-box', onclick: () => openPalette(), 'aria-label': 'Search, or ask the agent (⌘K)' },
      Icon('Search'), h('span', {}, 'Search, or ask the agent…'), h('kbd', {}, isMac() ? '⌘K' : 'Ctrl K')),
    h('div', { class: 'top-end' },
      GitHubStar(true),
      h('div', { class: 'top-mid' }, StatusArea().slice(0, 2)),
      StatusArea()[2],
      h('button', { class: 'btn agent-btn' + (dockOpen() ? ' on' : ''), title: 'The agent (' + (isMac() ? '⌘J' : 'Ctrl J') + ')', onclick: toggleDock },
        h('i', { class: 'spark' + (a.running ? ' working' : '') }), 'Agent')));
}

const isMac = () => /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

// ---------------------------------------------------------------- the bar of sections

function StudioNav() {
  const on = currentSection().id;
  const item = (s) => {
    const n = s.count ? s.count() : null;
    return h('a', { class: 'nav-item' + (s.id === on ? ' on' : ''), href: hashFor(s.id), title: s.label + (s.keys ? '  (g ' + s.keys + ')' : ''), 'aria-current': s.id === on ? 'page' : null, 'data-section': s.id },
      Icon(s.icon), h('span', { class: 'nav-label' }, s.label), n ? h('span', { class: 'nav-n' }, n) : '');
  };
  const groups = [];
  for (const s of SECTIONS.filter((x) => !x.bottom && (!x.shown || x.shown()))) {
    if (!groups.length || groups[groups.length - 1].group !== (s.group || '')) groups.push({ group: s.group || '', items: [] });
    groups[groups.length - 1].items.push(s);
  }
  return h('nav', { class: 'nav', 'aria-label': 'Sections' },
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
  root.replaceChildren(
    StudioTop(),
    StudioNav(),
    h('div', { class: 'work sec-' + sec.id }, rail, sec.main(), drawer),
    dock);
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
  for (const s of SECTIONS) add('Go to', s.label, () => navigate(s.id), { icon: s.icon, keys: s.keys && 'g ' + s.keys });
  for (const m of models()) add('Models', m.entry.name, () => navigate('models', m.entry.name), { icon: 'Database', sub: fieldsOf(m.entry.name).length + ' fields' + (m.entry.domain ? ' · ' + m.entry.domain : '') });
  for (const j of jobs()) add('Jobs', j.entry.name, () => { navigate('storyboard'); openPanel('job', { job: j.entry.name }); }, { icon: 'Clock', sub: (j.entry.steps || []).length + ' steps' });
  for (const a of actions()) add('Actions', a.entry.name, () => { navigate('storyboard'); openPanel('action', { action: a.entry.name }); }, { icon: 'Zap', sub: (a.entry.steps || []).length + ' steps' });
  for (const n of notifications()) add('Notifications', n.entry.name, () => { navigate('storyboard'); openPanel('notification', { notification: n.entry.name }); }, { icon: 'Bell' });
  for (const r of routes()) add('Endpoints', r.method + ' ' + r.path, () => navigate('api', r.method + ' ' + r.path), { icon: 'Webhook', sub: r.model + ' · ' + r.operation });
  for (const f of functions().filter((x) => x.kind !== 'standard')) add('Functions', f.name, () => { navigate('functions'); openPanel('fn', { name: f.name }); }, { icon: 'SquareFunction', sub: f.kind });
  const cmd = (label, run, icon, keys) => add('Commands', label, run, { icon, keys });
  cmd('Add a model', () => openPanel('new-entity'), 'Plus');
  cmd('Add a job', () => openPanel('new-job'), 'Plus');
  cmd('Add an action', () => openPanel('new-action'), 'Plus');
  cmd('Add a notification', () => openPanel('new-notification'), 'Plus');
  cmd('Review and apply', () => openPanel('review'), 'Play');
  cmd(dockOpen() ? 'Close the agent' : 'Open the agent', toggleDock, 'Sparkles', isMac() ? '⌘J' : 'Ctrl J');
  cmd('New conversation with the agent', () => { openDock(true); newConversation(); }, 'Plus');
  cmd('Set up models with the wizard', () => startWizard(), 'Blocks');
  for (const c of COMMANDS) if (!c.when || c.when()) cmd(c.label, c.run, c.icon, c.keys);
  for (const [key, label, icon] of THEMES) if (key !== theme()) cmd('Theme: ' + label, () => setTheme(key), icon);
  if (S.state.app) cmd('Open the running app', () => window.open(S.state.app, '_blank'), 'ExternalLink');
  if (S.hub && S.hub.mode === 'workspace') {
    cmd('All projects', () => location.assign('/#/'), 'LayoutGrid');
    cmd('New project', () => location.assign('/#/new'), 'FolderPlus');
  }
  const words = q.trim().toLowerCase();
  const scored = words ? items.map((x) => ({ ...x, score: matchScore(words, (x.label + ' ' + (x.sub || '') + ' ' + x.group).toLowerCase()) })).filter((x) => x.score > 0).sort((a, b) => b.score - a.score) : items.filter((x) => x.group === 'Go to' || x.group === 'Commands');
  const out = scored.slice(0, 60);
  if (words) out.unshift({ group: 'Agent', label: 'Ask the agent: “' + q.trim() + '”', run: () => askAgent(q.trim()), icon: 'Sparkles', ask: true });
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
  if (!items.length) list.push(h('div', { class: 'pal-empty' }, 'Nothing matches.'));
  const listEl = h('div', { class: 'pal-list', role: 'listbox' }, list);
  if (!shade) {
    const box = h('input', { type: 'text', value: p.q, placeholder: 'Search the project, run a command, or ask the agent…', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'Search',
      oninput: (e) => { p.q = e.target.value; p.at = -1; drawPalette(); },
      onkeydown: (e) => {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); p.at = (p.at + (e.key === 'ArrowDown' ? 1 : p.items.length - 1)) % Math.max(1, p.items.length); drawPalette(); }
        else if (e.key === 'Enter') { e.preventDefault(); runPalette(p.at); }
        else if (e.key === 'Escape') { e.preventDefault(); closePalette(); }
      } });
    shade = h('div', { class: 'palette-shade', onmousedown: (e) => { if (e.target === shade) closePalette(); } },
      h('div', { class: 'palette', role: 'dialog', 'aria-label': 'Search and commands' },
        h('div', { class: 'pal-input' }, Icon('Search'), box, h('kbd', {}, 'esc')),
        listEl,
        h('div', { class: 'pal-foot' }, h('span', {}, h('kbd', {}, '↑↓'), ' to move'), h('span', {}, h('kbd', {}, '↵'), ' to open'), h('span', {}, 'Type words to ask the agent'))));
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
    h('div', { class: 'home-inner' },
      h('header', { class: 'home-head' },
        h('div', {},
          h('h1', {}, name),
          h('p', { class: 'home-meta' },
            h('span', { class: 'proj-lang lang-' + appLang() }, Mark(appLang()), lang.name), lang.framework, h('span', { class: 'dot-sep' }), 'Database: ' + ({ sqlite: 'SQLite', mysql: 'MySQL', pgsql: 'PostgreSQL', mariadb: 'MariaDB', sqlsrv: 'SQL Server' }[conn] || conn),
            h('span', { class: 'dot-sep' }), h('span', { class: 'muted', title: st.root }, st.root))),
        h('div', { class: 'home-actions' },
          st.app && h('a', { class: 'btn', href: st.app, target: '_blank', rel: 'noreferrer' }, Icon('ExternalLink'), 'Open the app'))),
      AskHero(),
      !madeHere() && MakeCard(),
      h('div', { class: 'home-grid' },
        h('div', { class: 'home-col' }, Overview(), Health()),
        h('div', { class: 'home-col' }, Checklist(), Activity()))));
}

/// The agent, as the first thing on the home page.
function AskHero() {
  // Building without an agent, as chosen: the home says what does the same by hand.
  if (localStorage.getItem('highlevel-agent') === 'no') {
    return h('section', { class: 'ask-hero quiet' },
      h('div', { class: 'ask-hero-title' }, Icon('Layers'), h('div', {}, h('h2', {}, models().length ? 'What changes next?' : 'Start with the data'),
        h('p', {}, 'You chose to build without an agent. Each section on the left does its part by hand: Models first, then who may do what, then the pages.'))),
      h('div', { class: 'actions' },
        button([Icon('Database'), models().length ? 'Open Models' : 'Add the first model'], () => navigate('models'), 'primary'),
        button([Icon('Sparkles'), 'Add an agent'], () => { localStorage.removeItem('highlevel-agent'); openDock(true); render(); }, 'ghost')));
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
    h('div', { class: 'ask-hero-title' }, h('i', { class: 'spark big' }), h('div', {}, h('h2', {}, models().length ? 'What changes next?' : 'What is this app?'),
      h('p', {}, 'The agent uses the same checked operations as this console. Each run is a change set you can review, apply or undo.'))),
    h('div', { class: 'ask-hero-box' + (ready ? '' : ' off') },
      h('textarea', { class: 'hero-input', rows: '2', disabled: !ready, value: S.home.input,
        placeholder: !ready ? 'Connect ' + harness().name + ' in the agent panel to start' : models().length ? 'Members can cancel a booking up to 24 hours before.' : 'A booking system for a climbing gym. Members book sessions, staff approve them.',
        oninput: (e) => { S.home.input = e.target.value; },
        onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(); } } }),
      ready ? h('button', { class: 'send', 'aria-label': 'Ask the agent', onclick: send }, Icon('ArrowUp')) : button('Connect', () => openDock(true), 'primary')),
    ready && h('div', { class: 'ideas row' }, agentIdeas().map((idea) => h('button', { class: 'idea', onclick: () => askAgent(idea) }, Icon('Sparkles'), h('span', {}, idea)))));
}

function MakeCard() {
  return h('section', { class: 'card make-card' },
    h('header', { class: 'card-head' }, Icon('Rocket'), h('h3', {}, S.state.unfinished ? 'Finish making the app' : 'Make the app'), S.state.unfinished ? tag('Not finished', 'delete') : tag('Not made yet')),
    MakeApp(appLang(), !!S.state.ui));
}

/// The steps of `highlevel new` as it runs, from the commands it prints.
const MAKE_STEPS = [
  [/composer create-project/, 'The Laravel starter kit'],
  [/laravel new/, 'The Laravel starter kit'],
  [/shadcn add/, 'Highlevel’s components for the kit'],
  [/composer install/, 'PHP packages'],
  [/npm install|pnpm install/, 'JavaScript packages'],
  [/^copy /, 'The Laravel starter kit'],
  [/composer run-script/, 'The kit’s own setup'],
  [/cp \.env\.example/, 'The app’s settings'],
  [/highlevel init/, 'The entries'],
  [/highlevel add api|highlevel add ui/, 'The API and the pages'],
  [/install:api|HasApiTokens/, 'Sign-in for the API'],
  [/^set .* in \.env/, 'The database’s settings'],
  [/highlevel apply/, 'The code, from the entries'],
  [/go mod tidy/, 'Go modules'],
  [/key:generate/, 'The app’s key'],
  [/migrate/, 'The database'],
  [/npm run build/, 'The pages'],
  [/highlevel:user|--admin|first admin/i, 'The first admin'],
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
  }), !done && !steps.length && h('li', { class: 'now' }, h('i', {}, Icon('LoaderCircle', 'spin')), 'Starting'));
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
  const copy = (text) => { navigator.clipboard && navigator.clipboard.writeText(text).then(() => toast('Copied.'), () => {}); };
  return h('div', { class: 'made-notes' },
    sign && h('section', { class: 'made-card sign-in' },
      h('header', {}, Icon('KeyRound'), h('h3', {}, /first admin/.test(sign.who) ? 'Sign in as the first admin' : 'Sign in to the app')),
      h('dl', {},
        sign.at && [h('dt', {}, 'At'), h('dd', {}, h('code', {}, sign.at))],
        sign.email && [h('dt', {}, 'Email'), h('dd', {}, h('code', {}, sign.email))],
        password && [h('dt', {}, 'Password'), h('dd', {}, h('code', { class: 'secret' }, once ? password[1] : sign.password),
          once && h('button', { class: 'icon-btn', title: 'Copy the password', 'aria-label': 'Copy the password', onclick: () => copy(password[1]) }, Icon('Copy')))]),
      once && h('p', { class: 'muted' }, 'Shown this once: copy it now. ', About(password[2].replace(/^shown this once: /, '').replace(/^./, (c) => c.toUpperCase())) , '.')),
    done.commands.map((c) => h('section', { class: 'made-card' },
      h('header', {}, Icon('KeyRound'), h('h3', {}, 'Your first login')),
      h('p', {}, c.text.replace(/:$/, '.')), h('pre', { class: 'code' }, c.command), c.then && h('p', { class: 'muted' }, c.then))),
    done.still.length > 0 && h('section', { class: 'made-card' },
      h('header', {}, Icon('ListChecks'), h('h3', {}, 'Still to do')),
      h('ul', {}, done.still.map((line) => h('li', {}, About(line)))),
      h('p', { class: 'muted' }, About('`highlevel doctor` checks these again.'))),
    h('section', { class: 'made-card' },
      h('header', {}, Icon('Play'), h('h3', {}, 'Run it')),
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
          h('h1', {}, done ? (ok ? name + ' is ready' : m.stopping ? 'Stopped before it finished' : 'The app was not finished') : 'Setting up ' + name),
          h('p', { class: 'muted' }, done
            ? (ok ? 'The ' + (LANGS[appLang()] || LANGS.php).framework + ' app is made around the entries.'
              : lacks ? 'A program it needs is missing; its last lines say which. ' + (setup ? 'Install it with Setup, then make the app again.' : 'Install it, then make the app again.')
                : makeTrouble() ? makeTrouble().title + '. ' + makingAgain()
                  : 'Its last lines say why. ' + makingAgain())
            : ['Running ', code(m.command || 'highlevel new'), ' in the project’s folder. It takes a few minutes. ', h('span', { class: 'make-took' }, makeTook())])),
        h('div', { class: 'making-actions' },
          !done && button(m.stopping ? 'Stop now' : 'Stop', stopMake, 'danger'),
          setup && button([Icon('Download'), 'Install it with Setup'], () => location.assign(setup), 'primary'),
          done && !ok && button('Make it again', startMake, setup ? '' : 'primary'),
          done && button(ok ? [Icon('ArrowRight'), 'Open the project'] : 'Open the project', finish, ok ? 'primary' : ''))),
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
    ['Models', models().length, 'Database', () => navigate('models')],
    ['Endpoints', routes().length, 'Webhook', () => navigate('api')],
    ['Jobs', jobs().length, 'Clock', () => navigate('storyboard')],
    ['Actions', actions().length, 'Zap', () => navigate('storyboard')],
    ['Notifications', notifications().length, 'Bell', () => navigate('storyboard')],
    ['Pages', (ui.pages || []).length, 'AppWindow', () => navigate('pages')],
  ];
  return h('section', { class: 'card' },
    h('header', { class: 'card-head' }, h('h3', {}, 'The app')),
    h('div', { class: 'tiles' }, tiles.map(([label, n, icon, go]) => h('button', { class: 'tile', onclick: go }, Icon(icon), h('strong', {}, n), h('span', {}, label)))));
}

function Health() {
  const problems = blockers();
  const pending = pendingCount();
  const plan = (S.state.status && S.state.status.pending) || {};
  const schema = (plan.schema || []).slice(0, 4);
  const rows = [];
  if (problems.length) {
    rows.push(h('div', { class: 'health-row bad' }, Icon('CircleAlert'), h('div', { class: 'grow' },
      h('strong', {}, problems.length === 1 ? '1 problem' : problems.length + ' problems'),
      h('ul', {}, problems.slice(0, 3).map((p) => h('li', {}, p.text, p.at && h('span', { class: 'at' }, p.at))))),
    button([Icon('Sparkles'), 'Fix with the agent'], () => askAgent('Fix ' + (problems.length === 1 ? 'this problem' : 'these problems') + ' the check finds: ' + problems.map((p) => p.text).join(' ')))));
  } else {
    rows.push(h('div', { class: 'health-row ok' }, Icon('CircleCheck'), h('div', { class: 'grow' }, h('strong', {}, 'The entries are valid'), h('span', { class: 'muted' }, 'Every check passes.'))));
  }
  if (pending) {
    rows.push(h('div', { class: 'health-row warn' }, Icon('Layers'), h('div', { class: 'grow' },
      h('strong', {}, pending === 1 ? '1 change to apply' : pending + ' changes to apply'),
      schema.length ? h('ul', {}, schema.map((x) => h('li', { class: x.destructive ? 'destructive' : '' }, x.text))) : h('span', { class: 'muted' }, 'Code the entries ask for, not written yet.')),
    button('Review', () => openPanel('review'), 'primary')));
  } else if (madeHere()) {
    rows.push(h('div', { class: 'health-row ok' }, Icon('CircleCheck'), h('div', { class: 'grow' }, h('strong', {}, 'The code is up to date'), h('span', { class: 'muted' }, 'Everything the entries ask for is applied.'))));
  }
  rows.push(S.state.app
    ? h('div', { class: 'health-row ok' }, Icon('Activity'), h('div', { class: 'grow' }, h('strong', {}, 'Running'), h('span', { class: 'muted' }, S.state.app)), h('a', { class: 'btn', href: S.state.app, target: '_blank', rel: 'noreferrer' }, 'Open'))
    : h('div', { class: 'health-row quiet' }, Icon('Square'), h('div', { class: 'grow' }, h('strong', {}, madeHere() ? 'Not running' : 'No app yet'),
      h('span', { class: 'muted' }, madeHere() ? RunAdvice(true) : 'Make the app to run it.'))));
  return h('section', { class: 'card' }, h('header', { class: 'card-head' }, h('h3', {}, 'Health')), rows);
}

function Checklist() {
  const ms = models();
  const guarded = ms.length && ms.every((m) => policyOf(m.entry.name));
  const steps = [
    [ms.length > 0, 'Describe the data', 'Models and their fields', () => (ms.length ? navigate('models') : askAgent('Help me describe the data this app keeps: suggest the models and their fields.'))],
    [!!guarded, 'Decide who may do what', 'A policy for each model', () => navigate('models')],
    [madeHere(), 'Make the app', 'The ' + (LANGS[appLang()] || LANGS.php).framework + ' app around the entries', () => navigate('home')],
    [madeHere() && !pendingCount() && !blockers().length, 'Apply the entries', 'Write the code they ask for', () => openPanel('review')],
    [!!S.state.app, 'Run it', 'Run `highlevel dev` in the project’s folder', null],
  ];
  const done = steps.filter((s) => s[0]).length;
  return h('section', { class: 'card' },
    h('header', { class: 'card-head' }, h('h3', {}, 'Getting started'), h('span', { class: 'muted' }, done + ' of ' + steps.length)),
    h('div', { class: 'progress' }, h('i', { style: 'width:' + Math.round((done / steps.length) * 100) + '%' })),
    h('ol', { class: 'checklist' }, steps.map(([ok, label, sub, go]) => h('li', { class: ok ? 'ok' : '' },
      h('i', {}, ok ? Icon('Check') : ''), h('div', { class: 'grow' }, h('strong', {}, label), h('span', {}, sub)),
      !ok && go && h('button', { class: 'linkbtn', onclick: go }, 'Start')))));
}

function Activity() {
  const turns = agentTurns().filter((t) => t.user).slice(-4).reverse();
  return h('section', { class: 'card' },
    h('header', { class: 'card-head' }, h('h3', {}, 'With the agent'), turns.length > 0 && h('button', { class: 'linkbtn', onclick: () => openDock(true) }, 'Open')),
    turns.length
      ? h('ul', { class: 'activity' }, turns.map((t) => h('li', {},
        h('i', { class: 'spark' + (!t.done && S.agent.running ? ' working' : '') }),
        h('div', { class: 'grow' }, h('span', { class: 'asked' }, t.user.text),
          h('span', { class: 'muted' }, !t.done ? 'Working…' : t.changes ? (t.undone ? 'Undone' : 'Changed ' + t.changes.files.length + (t.changes.files.length === 1 ? ' file' : ' files')) : t.done.ok ? 'Answered' : 'Stopped')))))
      : para(h('span', { class: 'muted' }, 'Nothing asked yet. What you ask, and what the agent changed for it, is listed here.')));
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
    h('div', { class: 'page-inner' },
      h('h1', { class: 'page-title' }, 'Settings'),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, 'Project')),
        row('Name', app.name || '—', button('Edit', () => openPanel('app'))),
        row('Language', lang.name + ' · ' + lang.framework),
        row('Database', DB_NAMES[(app.connections || {}).default || 'sqlite'] || (app.connections || {}).default),
        row('Folder', h('code', {}, st.root)),
        row('Highlevel', st.version + (app.highlevel ? ' · the project asks for ' + app.highlevel : ''))),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, 'Agent')),
        Object.entries(HARNESSES).map(([key, info]) => {
          const st = agents && agents[key];
          const on = key === harnessKey();
          return row(info.name, !st ? 'Checking…' : !st.installed ? 'Not installed' : st.version + (st.signed_in ? ', signed in' + (st.method ? ' ' + st.method : '') : ', not signed in'),
            on ? h('span', { class: 'tag on' }, 'In use') : button('Use it', () => { localStorage.setItem('highlevel-agent', key); render(); agentStatus(); }));
        }),
        h('p', { class: 'muted card-note' }, 'The agent runs on this computer with Highlevel’s operations as its tools. A conversation is with one agent: changing it starts the next one anew.')),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, 'Console')),
        row('Appearance', h('div', { class: 'seg-control' }, THEMES.map(([key, label, icon]) => h('button', { class: key === theme() ? 'on' : '', onclick: () => setTheme(key) }, Icon(icon), label)))),
        row('Sounds', h('div', { class: 'seg-control' }, [[true, 'On', 'Volume2'], [false, 'Off', 'VolumeX']].map(([on, label, icon]) => h('button', { class: on === Sound.enabled() ? 'on' : '', onclick: () => { Sound.set(on); render(); } }, Icon(icon), label))), h('span', { class: 'muted' }, 'A click as you press, a chime when something long is done'))),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, 'Tools on this computer'), button('Check again', () => { S.settings.tools = null; render(); })),
        !S.settings.tools ? para(h('span', { class: 'muted' }, 'Checking…')) : ToolList(S.settings.tools, null)),
      h('section', { class: 'card' },
        h('header', { class: 'card-head' }, h('h3', {}, 'Models, step by step')),
        row('Wizard', 'Name the models, their fields and who may do what, in a few steps', button('Start', () => startWizard())))));
}

/// The tools, each with its version or what is wrong; `only` keeps those of some stacks.
function ToolList(setup, only) {
  const wanted = only ? new Set(setup.stacks.filter((s) => only.includes(s.key)).flatMap((s) => s.needs)) : null;
  return h('ul', { class: 'tools-list' }, setup.tools.filter((t) => !wanted || wanted.has(t.key)).map((t) => h('li', { class: t.ok ? 'ok' : 'missing' },
    h('i', { class: 'tool-state' }, t.ok ? Icon('Check') : Icon('X')),
    h('div', { class: 'grow' }, h('strong', {}, t.name), h('span', { class: 'muted' }, t.about), !t.ok && t.problem && h('p', { class: 'tool-problem' }, About(t.problem))),
    h('span', { class: 'tool-version' }, t.ok || t.version ? t.version : 'Not installed'))));
}

// ---------------------------------------------------------------- the sections

addSection({ id: 'home', label: 'Home', icon: 'House', order: 0, keys: 'h', main: Home });
addSection({ id: 'storyboard', label: 'Storyboard', icon: 'PanelsTopLeft', order: 20, group: 'build', keys: 's', view: 'board', rail: () => Rail(), main: () => Stage() });
addSection({ id: 'entry', label: 'Entry points', icon: 'Waypoints', order: 30, group: 'build', keys: 'e', view: 'entry', rail: () => EntryRail(), main: () => Stage(), settle: () => filterEntries(), count: () => entryCount() || null });
addSection({ id: 'pages', label: 'Pages', icon: 'AppWindow', order: 50, group: 'look', keys: 'p', view: 'pages', rail: () => PagesRail(), main: () => Pages(), keep: () => keepPages(), settle: (kept) => settlePages(kept) });
addSection({ id: 'design', label: 'Design', icon: 'Palette', order: 60, group: 'look', keys: 'd', view: 'design', rail: () => DesignRail(), main: () => Design() });
addSection({ id: 'functions', label: 'Functions', icon: 'SquareFunction', order: 35, group: 'build', keys: 'f', view: 'library', rail: () => LibraryRail(), main: () => Library(), settle: () => filterLibrary(), count: () => functions().filter((f) => f.kind === 'native').length || null });
addSection({ id: 'settings', label: 'Settings', icon: 'Settings', order: 100, bottom: true, keys: ',', main: SettingsPage });
