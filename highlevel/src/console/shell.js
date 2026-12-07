// highlevel console: the app's shell, as the starter kit draws it around a page.
//
// The navigation is the kit's sidebar down the side, or its header across
// the top, with the app's own pages in it as `apply` writes them: a group
// for each domain, or every page a link of its own. The switch between light
// and dark sits at the foot of the sidebar, or among the header's buttons.

const SHELL_NAV = { layout: 'sidebar', variant: 'inset', collapsible: 'icon', groups: true };
const SHELL_LOOK = { default: 'system', dark: true, toggle: true };
const SHELL_BRAND = { tile: true, favicon: true };

/// The navigation and light and dark: the Design view's draft, which
/// follows the entry until it is changed.
function shellNav() {
  const d = S.design && S.design.draft;
  return { ...SHELL_NAV, ...((d && d.nav) || (S.state.ui && S.state.ui.nav) || {}) };
}

function shellLook() {
  const d = S.design && S.design.draft;
  return { ...SHELL_LOOK, ...((d && d.appearance) || (S.state.ui && S.state.ui.appearance) || {}) };
}

function shellBrand() {
  const d = S.design && S.design.draft;
  return { ...SHELL_BRAND, ...((d && d.brand) || (S.state.ui && S.state.ui.brand) || {}) };
}

/// The brand as the entry keeps it: the mark, the name when it is set (an
/// empty one too), and the tile and the favicon when they are off.
function brandWritten(brand) {
  const b = brand || {};
  const out = {};
  if (typeof b.name === 'string') out.name = b.name;
  for (const key of ['letters', 'icon', 'image', 'image_dark']) if (b[key]) out[key] = b[key];
  if (b.tile === false) out.tile = false;
  if (b.favicon === false) out.favicon = false;
  return out;
}

/// What the mark is drawn from: letters, an icon, an image, or the kit's.
function markOf(brand) {
  if (brand.letters) return 'letters';
  if (brand.icon) return 'icon';
  if (brand.image) return 'image';
  return 'kit';
}

// ---------------------------------------------------------------- lucide

/// lucide-react's icons, as the app has them installed: the names once, and
/// the lines of each icon as it is first drawn.
function lucide() {
  if (!S.lucide) {
    S.lucide = { names: undefined, icons: {}, wanted: new Set() };
    api('GET', '/api/lucide').then((r) => { S.lucide.names = (r && r.names) || null; render(); }, () => { S.lucide.names = null; });
  }
  return S.lucide;
}

/// An icon's lines, or null until they arrive.
function lucideLines(name) {
  const l = lucide();
  if (name in l.icons) return l.icons[name];
  if (!l.wanted.size) {
    setTimeout(() => {
      const names = [...l.wanted].slice(0, 200);
      l.wanted.clear();
      for (const n of names) l.icons[n] = l.icons[n] || null;
      api('GET', '/api/lucide?names=' + names.join(',')).then((r) => { Object.assign(l.icons, (r && r.icons) || {}); render(); }, () => {});
    }, 0);
  }
  l.wanted.add(name);
  return null;
}

/// A lucide icon in lines, as lucide-react draws it.
function LucideIcon(name, cls) {
  const lines = lucideLines(name);
  const el = svg('svg', { class: 'lu' + (cls ? ' ' + cls : ''), viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' });
  if (lines) el.innerHTML = lines;
  else if (SHELL_ICONS[name]) el.appendChild(svg('path', { d: SHELL_ICONS[name] }));
  return el;
}

// ---------------------------------------------------------------- the brand's images

/// An image of the brand's as a data: URL: one chosen and not yet saved,
/// or one in highlevel/brand/, read once.
function brandImage(name) {
  const d = S.design && S.design.draft;
  const pending = d && d.images && (name === 'mark.svg' ? d.images.light : name === 'mark-dark.svg' ? d.images.dark : null);
  if (pending) return pending;
  if (!name) return null;
  // Read again when the entries are, since a command may have replaced it.
  if (!S.brandImages || S.brandImages.state !== S.state) S.brandImages = { state: S.state, urls: {} };
  const urls = S.brandImages.urls;
  if (!(name in urls)) {
    urls[name] = null;
    api('GET', '/api/brand/' + encodeURIComponent(name)).then((r) => {
      if (r && r.svg) { urls[name] = 'data:image/svg+xml;base64,' + btoa(unescape(encodeURIComponent(r.svg))); render(); }
    }, () => {});
  }
  return urls[name];
}

/// The mark, as the kit's places draw their logo: on its tile, or alone.
function BrandMark(brand, cls) {
  const mark = markOf(brand);
  const tile = brand.tile !== false;
  const c = 'sh-logo ' + (tile ? 'tile' : 'bare') + ' m-' + mark + (cls ? ' ' + cls : '');
  if (mark === 'letters') return h('i', { class: c }, h('span', {}, brand.letters));
  if (mark === 'icon') return h('i', { class: c }, LucideIcon(brand.icon));
  if (mark === 'image') {
    const light = brandImage(brand.image);
    const dark = brand.image_dark ? brandImage(brand.image_dark) : null;
    return h('i', { class: c },
      light && h('img', { class: 'for-light', src: light, alt: '' }),
      light && h('img', { class: 'for-dark', src: dark || light, alt: '' }));
  }
  // The kit's own: the Laravel mark, as a few lines.
  return h('i', { class: c }, svg('svg', { viewBox: '0 0 24 24', 'aria-hidden': 'true' },
    svg('path', { d: 'M5 6.5 9.5 4l4.5 2.5v5L19 9l-4.5 2.5v5L10 19 5 16.5z', fill: 'none', stroke: 'currentColor', 'stroke-width': '1.6', 'stroke-linejoin': 'round' })));
}

/// The mark and the name beside it, where the kit draws its logo.
function ShellBrand(cls) {
  const brand = shellBrand();
  const name = typeof brand.name === 'string' ? brand.name : appEntry().name || 'App';
  return h('div', { class: 'sh-brand' + (cls ? ' ' + cls : '') }, BrandMark(brand), name && h('b', {}, name));
}

/// Only what differs from the kit, as the entry keeps it.
function shellWritten(value, defaults) {
  return Object.fromEntries(Object.entries(value || {}).filter(([k, v]) => k in defaults && v !== defaults[k]));
}

/// The links of the navigation, as `apply` writes them.
function shellMenu() {
  const ui = S.state.ui;
  if (ui && Array.isArray(ui.menu)) return ui.menu;
  // Before the pages are on: each model, under the app's name.
  return models().map((m) => ({ group: m.entry.domain ? title(m.entry.domain) : appEntry().name || 'App', title: title(plural(lower(m.entry.name))), icon: 'Table2', page: m.entry.name + '.list', url: '' }));
}

function shellGroups(nav) {
  const groups = [];
  for (const item of shellMenu()) {
    const label = nav.groups ? item.group : '';
    let g = groups.find((x) => x.label === label);
    if (!g) groups.push((g = { label, items: [] }));
    g.items.push(item);
  }
  return groups;
}

// ---------------------------------------------------------------- icons

/// Icons drawn for the preview, after the lucide names the pages use. A
/// name without one is drawn as a plain square.
const SHELL_ICONS = {
  LayoutGrid: 'M4 4h6v6H4zM14 4h6v6h-6zM14 14h6v6h-6zM4 14h6v6H4z',
  LayoutDashboard: 'M4 4h6v8H4zM14 4h6v4h-6zM14 12h6v8h-6zM4 16h6v4H4z',
  Users: 'M9.5 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM3 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6M16 4.3a3.5 3.5 0 0 1 0 6.4M18 14.4c1.8.7 3 2.6 3 5.6',
  Receipt: 'M6 3h12v18l-2.5-1.5L13 21l-2-1.5L8.5 21 6 19.5zM9.5 8h5M9.5 12h5M9.5 16h3',
  Package: 'M4 7.5 12 4l8 3.5v9L12 20l-8-3.5zM4 7.5l8 3.5 8-3.5M12 11v9',
  ChartLine: 'M4 4v16h16M8 15l3.5-4 3 2.5L19 8',
  Table2: 'M4 5h16v14H4zM4 10h16M4 15h16M10 5v14',
  Sun: 'M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4',
  Moon: 'M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z',
  Monitor: 'M3.5 4.5h17v11h-17zM8.5 20h7M12 15.5V20',
  ChevronDown: 'M7 10l5 5 5-5',
  PanelLeft: 'M4 4.5h16v15H4zM9.5 4.5v15',
  Menu: 'M4 7h16M4 12h16M4 17h16',
  Search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4',
};

function ShellIcon(name, cls) {
  const d = SHELL_ICONS[name] || 'M5 5h14v14H5z';
  return svg('svg', { class: 'sh-ico' + (cls ? ' ' + cls : ''), viewBox: '0 0 24 24', 'aria-hidden': 'true' },
    svg('path', { d, fill: 'none', stroke: 'currentColor', 'stroke-width': '1.8', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }));
}

// ---------------------------------------------------------------- the shell

const LOOK_LABEL = { light: 'Light', dark: 'Dark', system: 'System' };

/// A page inside the app's shell. `opts`: `main` (the page), `current` (the
/// page shown, as `page show` names it), `crumb` (its title), `mode`,
/// `scope` (which preview, so that two keep their menus apart),
/// `onpick(item)` (a link pressed), `onlook()` (the switch pressed).
function AppShell(opts) {
  const nav = shellNav();
  const look = shellLook();
  const groups = shellGroups(nav);
  const current = opts.current || '';
  const model = current.split('.')[0];
  const isOn = (item) => item.page === current || (current.includes('.') && item.page === model + '.list');
  const scope = opts.scope || 'page';
  const pick = (item) => (e) => {
    e.preventDefault();
    S.shellOpen = null;
    if (opts.onpick) { e.stopPropagation(); opts.onpick(item); } else render();
  };
  const toggle = look.toggle && look.dark;
  const lookNow = look.dark ? (opts.mode === 'dark' ? 'Dark' : 'Light') : 'Light';
  const onlook = (e) => { if (opts.onlook) { e.stopPropagation(); opts.onlook(); } };
  // The sidebar closes as the trigger says: to its icons, or out of sight.
  S.shellShut = S.shellShut || {};
  const shut = nav.layout === 'sidebar' && nav.collapsible !== 'none' && !!S.shellShut[scope];
  const trigger = nav.layout === 'sidebar' && nav.collapsible !== 'none' && h('button', {
    type: 'button', class: 'sh-trigger', 'aria-label': shut ? 'Open the sidebar' : 'Close the sidebar',
    title: shut ? 'Open the sidebar' : nav.collapsible === 'icon' ? 'Close the sidebar to its icons' : 'Close the sidebar',
    onclick: (e) => { e.stopPropagation(); S.shellShut[scope] = !shut; render(); },
  }, ShellIcon('PanelLeft'));
  const crumbs = h('div', { class: 'sh-crumbs' }, trigger,
    h('span', { class: 'sh-crumb' }, 'Dashboard'), h('span', { class: 'sh-sep' }, '/'), h('span', { class: 'sh-crumb now' }, opts.crumb || ''));

  if (nav.layout === 'header') {
    const open = S.shellOpen && S.shellOpen.startsWith(scope + ':') ? S.shellOpen.slice(scope.length + 1) : null;
    const tab = (item) => h('a', { href: '#', class: 'sh-tab' + (isOn(item) ? ' on' : ''), onclick: pick(item) }, ShellIcon(item.icon), item.title);
    return h('div', { class: 'sh sh-top' },
      h('header', { class: 'sh-head' },
        ShellBrand(),
        h('nav', { class: 'sh-tabs' },
          h('a', { href: '#', class: 'sh-tab', onclick: (e) => e.preventDefault() }, ShellIcon('LayoutGrid'), 'Dashboard'),
          groups.map((g) => (g.label && g.items.length > 1
            ? h('span', { class: 'sh-menu' + (open === g.label ? ' open' : '') },
              h('button', { type: 'button', class: 'sh-tab' + (g.items.some(isOn) ? ' on' : ''), 'aria-expanded': open === g.label ? 'true' : 'false',
                onclick: (e) => { e.stopPropagation(); S.shellOpen = open === g.label ? null : scope + ':' + g.label; render(); } }, g.label, ShellIcon('ChevronDown', 'sh-chev')),
              open === g.label && h('div', { class: 'sh-drop' }, g.items.map((item) => h('a', { href: '#', class: 'sh-drop-link' + (isOn(item) ? ' on' : ''), onclick: pick(item) }, ShellIcon(item.icon), item.title))))
            : g.items.map(tab)))),
        h('span', { class: 'sh-grow' }),
        h('span', { class: 'sh-iconbtn' }, ShellIcon('Search')),
        toggle && h('button', { type: 'button', class: 'sh-iconbtn', title: 'Appearance: ' + lookNow, onclick: onlook }, ShellIcon(opts.mode === 'dark' ? 'Moon' : 'Sun')),
        h('i', { class: 'sh-avatar round' }, 'AL')),
      crumbs,
      h('div', { class: 'sh-main' }, opts.main));
  }

  const link = (item) => h('a', { href: '#', class: 'sh-link' + (isOn(item) ? ' on' : ''), title: shut ? item.title : item.url || null, onclick: pick(item) }, ShellIcon(item.icon), h('span', {}, item.title));
  return h('div', { class: 'sh sh-side v-' + nav.variant + (shut ? ' shut-' + nav.collapsible : '') },
    h('aside', { class: 'sh-bar' },
      ShellBrand(),
      h('div', { class: 'sh-group' }, h('span', { class: 'sh-label' }, 'Platform'), h('a', { href: '#', class: 'sh-link', onclick: (e) => e.preventDefault() }, ShellIcon('LayoutGrid'), h('span', {}, 'Dashboard'))),
      groups.map((g) => h('div', { class: 'sh-group' }, g.label && h('span', { class: 'sh-label' }, g.label), g.items.map(link))),
      h('div', { class: 'sh-foot' },
        toggle && h('button', { type: 'button', class: 'sh-link', title: shut ? 'Appearance' : null, onclick: onlook }, ShellIcon(opts.mode === 'dark' ? 'Moon' : 'Sun'), h('span', {}, 'Appearance'), h('span', { class: 'sh-val' }, look.default === 'system' ? 'System' : lookNow)),
        h('div', { class: 'sh-user' }, h('i', { class: 'sh-avatar' }, 'AL'), h('span', {}, 'Ada Lovelace')))),
    h('div', { class: 'sh-main' }, crumbs, opts.main));
}

// A menu left open closes at the next press elsewhere.
document.addEventListener('click', (e) => {
  if (S && S.shellOpen && !e.target.closest('.sh-menu')) { S.shellOpen = null; render(); }
});
