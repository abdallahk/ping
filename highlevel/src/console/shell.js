// highlevel console: the app's shell, as the starter kit draws it around a page.
//
// The navigation is the kit's sidebar down the side, or its header across
// the top, with the app's own pages in it as `apply` writes them: a group
// for each domain, with the domain's icon beside its heading, or every page
// a link of its own, and at the foot of the sidebar (last in the header)
// what `nav.bottom` moves there. The bar above each page has the
// breadcrumbs, and at its right the bell, the light/dark button and the
// account menu, as in the header.

const SHELL_NAV = { layout: 'sidebar', variant: 'inset', collapsible: 'icon', groups: true, bottom: [] };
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

/// lucide-react's icons, as the app has them installed, and the app's own:
/// the names once, and the lines of each icon as it is first drawn.
function lucide() {
  if (!S.lucide) {
    S.lucide = { names: undefined, own: [], icons: {}, owned: {}, ownRev: null, wanted: new Set() };
    api('GET', '/api/lucide').then((r) => {
      S.lucide.names = (r && r.names) || null;
      S.lucide.own = (r && r.own) || [];
      render();
      if (!typing()) redrawDrawer();
    }, () => { S.lucide.names = null; });
  }
  // An icon of the app's own may have been brought in again since it was drawn.
  if (S.lucide.ownRev !== S.rev) { S.lucide.ownRev = S.rev; S.lucide.owned = {}; }
  return S.lucide;
}

/// The names of the app's own icons, in highlevel/icons/.
function ownIcons() {
  const icons = S.state && S.state.icons;
  return icons ? icons.own || [] : lucide().own;
}

/// An icon's lines, or the parts of one of the app's own, or null until
/// they arrive. Where it is drawn already, it is drawn in place then.
function lucideLines(name) {
  const l = lucide();
  const held = ownIcons().includes(name) ? l.owned : l.icons;
  if (name in held) return held[name];
  if (!l.wanted.size) {
    setTimeout(() => {
      const names = [...l.wanted].slice(0, 200);
      l.wanted.clear();
      const mine = ownIcons();
      for (const n of names) {
        const at = mine.includes(n) ? l.owned : l.icons;
        at[n] = at[n] || null;
      }
      api('GET', '/api/lucide?names=' + names.join(',')).then((r) => {
        Object.assign(l.icons, (r && r.icons) || {});
        Object.assign(l.owned, (r && r.own) || {});
        for (const el of document.querySelectorAll('svg[data-icon]:not([data-drawn])')) {
          if (names.includes(el.dataset.icon)) drawIcon(el, el.dataset.icon);
        }
      }, () => {});
    }, 0);
  }
  l.wanted.add(name);
  return null;
}

/// An icon as lucide-react draws it, in lines of the text's colour; or one
/// of the app's own, as the pages draw it.
function LucideIcon(name, cls) {
  const el = svg('svg', { class: 'lu' + (cls ? ' ' + cls : ''), viewBox: '0 0 24 24', 'aria-hidden': 'true', 'data-icon': name });
  drawIcon(el, name);
  return el;
}

const LUCIDE_LOOK = { fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' };

function drawIcon(el, name) {
  const got = lucideLines(name);
  if (ownIcons().includes(name)) {
    if (!got) return;
    el.setAttribute('viewBox', got.viewBox || '0 0 24 24');
    for (const [key, value] of Object.entries(got.paint || {})) el.setAttribute(key, value);
    el.innerHTML = got.body || '';
    el.dataset.drawn = '1';
    return;
  }
  for (const [key, value] of Object.entries(LUCIDE_LOOK)) el.setAttribute(key, value);
  if (got) {
    el.innerHTML = got;
    el.dataset.drawn = '1';
  } else if (SHELL_ICONS[name] && !el.firstChild) {
    el.appendChild(svg('path', { d: SHELL_ICONS[name] }));
  }
}

// ---------------------------------------------------------------- the pages' icons

/// The icon the pages draw for a slot, as `ui show` resolves it: the one
/// ui.json sets, or the default from the words of its name; null for none.
/// A slot is keyed as in ui.json: `Order`, `Order.pay`, `Order.status=paid`,
/// `domain:Sales`, `notification:OrderPaid`. The previews draw every icon
/// they share with the generated pages through these two, so that what they
/// draw follows the pages in one place.
function slotIcon(key) {
  const icons = S.state && S.state.ui && S.state.ui.icons;
  const icon = icons && icons[key];
  return icon ? icon.name : null;
}

/// The icon of a standard action, alike on every model: `create` is Plus.
function actionIcon(action) {
  const standard = S.state && S.state.icons && S.state.icons.standard;
  return (standard && standard[action]) || null;
}

/// An icon where the pages draw one, in the text's colour or the one
/// given, or nothing for none.
function PageIcon(name, cls, colour) {
  if (!name) return null;
  const el = LucideIcon(name, 'pv-ico' + (cls ? ' ' + cls : ''));
  if (colour) el.style.color = colour;
  return el;
}

// ---------------------------------------------------------------- choosing an icon

/// Icons offered before a search: ones a thing on the pages is often marked with.
const SLOT_ICONS = ['Receipt', 'CreditCard', 'Wallet', 'Banknote', 'Coins', 'Truck', 'Package', 'Box', 'ShoppingCart', 'ShoppingBag', 'Store', 'Tag',
  'Users', 'User', 'UserCheck', 'Building2', 'Mail', 'Send', 'Bell', 'MessageSquare', 'Phone', 'Calendar', 'Clock', 'Hourglass',
  'Check', 'CircleCheck', 'CircleX', 'Ban', 'CirclePause', 'CirclePlay', 'RotateCcw', 'Archive', 'FileText', 'FilePen', 'Flag', 'Star',
  'Lock', 'LockOpen', 'Eye', 'Copy', 'Share2', 'Printer', 'Link', 'MapPin', 'Globe', 'ChartLine', 'TrendingUp', 'Zap'];

/// The pickers: which one is open, what each searches for, an icon of the
/// app's own on its way in, and what was refused.
function ip() {
  if (!S.ip) S.ip = { open: null, query: {}, adding: null, refused: null, focus: false };
  return S.ip;
}

function openPicker(key, redraw) {
  const P = ip();
  P.open = P.open === key ? null : key;
  P.adding = null;
  P.refused = null;
  P.focus = P.open === key;
  (redraw || render)();
}

function closePicker(redraw) {
  const P = ip();
  P.open = null;
  P.adding = null;
  P.refused = null;
  if (redraw) redraw();
}

/// Run a command that changes an icon. A refusal is shown in the picker,
/// with the icon or the name it may have meant to be taken at a click.
function iconAct(o, promise, done) {
  const P = ip();
  P.refused = null;
  return act(promise, (r) => {
    if (done) done(r);
    const d = r.data || {};
    const said = d.set ? t('Set {icon}.', { icon: d.set }) : d.added ? t('Added {icon}.', { icon: d.added }) : null;
    if (said) toast(said);
  }, (r) => {
    const list = problems(r);
    const words = list.map((p) => p.text + ' ' + (p.help || '')).join(' ');
    const near = /did you mean `([A-Za-z0-9]+)`/i.exec(words);
    const other = /such as `([A-Za-z0-9]+)`/.exec(words);
    P.refused = { key: o.key, list, near: near ? near[1] : null, other: other ? other[1] : null };
    (o.redraw || render)();
    showRefused();
  });
}

/// A name typed and Enter pressed: the icon of that name, in any case, or
/// the name as typed, for the command to refuse with the nearest there is.
function pickTyped(o, text) {
  const typed = String(text || '').trim();
  if (!typed) return;
  const all = [...ownIcons(), ...(lucide().names || [])];
  const plain = typed.toLowerCase().replace(/[\s_-]+/g, '');
  o.onpick(all.find((n) => n === typed) || all.find((n) => n.toLowerCase() === plain) || typed);
}

/// An icon's name from its file's: `ledger-mark.svg` is LedgerMark.
const iconName = (file) => String(file).replace(/\.[^.]*$/, '').split(/[^A-Za-z0-9]+/).filter(Boolean).map((w) => w[0].toUpperCase() + w.slice(1)).join('');

function chooseOwnFile(o, input) {
  const file = input.files && input.files[0];
  if (!file) return;
  const reader = new FileReader();
  reader.onload = () => {
    const P = ip();
    P.adding = { key: o.key, file: file.name, data: reader.result, name: iconName(file.name) };
    P.refused = null;
    P.open = o.close ? o.key : P.open;
    (o.redraw || render)();
  };
  reader.readAsDataURL(file);
}

function addOwnIcon(o) {
  const P = ip();
  const a = P.adding;
  if (!a || !a.data) return;
  if (!a.name) return showOwnRefusal(o, t('Give the icon a name, in PascalCase, such as Ledger.'));
  iconAct(o, tool('ui_icon', { add: a.name, data: a.data }), () => { P.adding = null; P.query[o.key] = a.name; });
}

function showOwnRefusal(o, text) {
  ip().refused = { key: o.key, list: [{ text }] };
  (o.redraw || render)();
  showRefused();
}

/// A refusal comes in under the picker: scrolled to, should it be out of sight.
function showRefused() {
  requestAnimationFrame(() => { const el = document.querySelector('.ip-refused'); if (el) el.scrollIntoView({ block: 'nearest' }); });
}

/// The picker: a search over lucide's icons and the app's own, a choice of
/// one, an SVG of your own brought in, and the default given back. `o`:
/// `key` (which picker), `current` (the icon now), `onpick(name)`,
/// `ondefault()` and `isDefault` (when there is a default to give back, or,
/// with `noDefault`, none to take the icon away),
/// `suggest` (icons offered before a search), `close` (it closes),
/// `redraw` (how the place it is in is drawn again: render, or redrawDrawer).
function IconPicker(o) {
  const P = ip();
  const l = lucide();
  const redraw = o.redraw || render;
  if (l.names === undefined) return h('div', { class: 'ip' }, h('p', { class: 'muted' }, t('Reading the icons…')));
  const count = (l.names || []).length + ownIcons().length;
  const search = h('input', {
    type: 'search', class: 'dz-icon-search ip-search', value: P.query[o.key] || '', spellcheck: 'false', autocomplete: 'off',
    placeholder: l.names ? t('Search {count} icons, or type a name', { count: count.toLocaleString(I18N.locale) }) : t('Type a name, as lucide.dev gives it'), 'aria-label': t('Search the icons'),
    oninput: (e) => {
      P.query[o.key] = e.target.value;
      const res = e.target.closest('.ip').querySelector('.ip-results');
      if (res) res.replaceWith(IconResults(o));
    },
    onkeydown: (e) => {
      if (e.key === 'Enter') { e.preventDefault(); pickTyped(o, e.target.value); }
      if (e.key === 'Escape' && o.close) { e.preventDefault(); e.stopPropagation(); closePicker(redraw); }
    },
  });
  if (P.focus && P.open === o.key) { P.focus = false; setTimeout(() => search.focus(), 0); }
  const refused = P.refused && P.refused.key === o.key ? P.refused : null;
  const adding = P.adding && P.adding.key === o.key ? P.adding : null;
  return h('div', { class: 'ip', 'data-picker': o.key },
    search,
    IconResults(o),
    adding && h('div', { class: 'ip-adding' },
      h('span', { class: 'ip-well' }, h('img', { src: adding.data, alt: '' })),
      h('label', { class: 'ip-adding-name' }, h('span', { class: 'hint' }, t('Its name, from {file}', { file: adding.file })),
        h('input', { type: 'text', class: 'mono ip-name', value: adding.name, spellcheck: 'false', autocomplete: 'off', 'aria-label': t('The icon’s name'),
          oninput: (e) => { adding.name = e.target.value.trim(); },
          onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); addOwnIcon(o); } } })),
      button(t('Add'), () => addOwnIcon(o), 'primary small'),
      button(t('Cancel'), () => { P.adding = null; P.refused = null; redraw(); }, 'small')),
    refused && h('div', { class: 'refused ip-refused' },
      h('p', {}, t('Not done, and nothing was changed:')), Problems(refused.list),
      refused.near && !adding && h('button', { type: 'button', class: 'btn small ip-near', onclick: () => o.onpick(refused.near) }, LucideIcon(refused.near), t('Use {icon}', { icon: refused.near })),
      refused.other && adding && h('button', { type: 'button', class: 'btn small ip-near', onclick: () => { adding.name = refused.other; P.refused = null; redraw(); } }, t('Name it {name}', { name: refused.other }))),
    (o.ondefault || o.close) && h('div', { class: 'ip-foot' },
      o.ondefault && button(o.noDefault ? t('No icon') : t('Use the default'), o.ondefault, 'small', { disabled: !!o.isDefault, title: o.isDefault ? (o.noDefault ? t('It has none now.') : t('It has its default now.')) : null }),
      h('span', { class: 'ip-grow' }),
      o.close && button(t('Close'), () => closePicker(redraw), 'small')));
}

function IconResults(o) {
  const P = ip();
  const l = lucide();
  const names = l.names || [];
  const q = (P.query[o.key] || '').trim().toLowerCase().replace(/[\s_-]+/g, '');
  const match = (n) => n.toLowerCase().includes(q);
  const mine = ownIcons();
  const own = q ? mine.filter(match) : mine;
  let found = q ? names.filter(match) : (o.suggest || SLOT_ICONS).filter((n) => names.includes(n));
  if (!q && o.current && !found.includes(o.current) && !mine.includes(o.current)) found = [o.current, ...found];
  // The name as typed first, then those it starts, the shorter first.
  const rank = (n) => { const x = n.toLowerCase(); return x === q ? 0 : x.startsWith(q) ? 1 : 2; };
  if (q) found = [...found].sort((a, b) => rank(a) - rank(b) || a.length - b.length || (a < b ? -1 : 1));
  const shown = found.slice(0, 72);
  const grid = (list, label) => h('div', { class: 'dz-icon-grid', role: 'listbox', 'aria-label': label }, list.map((n) => h('button', {
    type: 'button', class: 'dz-icon-pick' + (n === o.current ? ' on' : ''), title: n, 'aria-label': n, role: 'option', 'data-icon-name': n,
    'aria-selected': n === o.current ? 'true' : 'false', onclick: () => o.onpick(n),
  }, LucideIcon(n))));
  const add = o.add !== false && h('label', { class: 'btn small ip-add', title: t('An SVG file: kept in highlevel/icons/, drawn in the colour of the text around it') },
    t('Add an icon…'), h('input', { type: 'file', class: 'ip-file', accept: '.svg,image/svg+xml', onchange: (e) => chooseOwnFile(o, e.target) }));
  return h('div', { class: 'ip-results' },
    (mine.length > 0 || add) && h('div', { class: 'ip-sec' },
      h('div', { class: 'ip-head' }, h('span', {}, t('Your own')), add),
      own.length ? grid(own, t('Your own icons')) : h('p', { class: 'hint' }, mine.length ? t('None of yours is called that.') : t('None yet: an SVG of yours can be one.'))),
    h('div', { class: 'ip-sec' },
      h('div', { class: 'ip-head' }, h('span', {}, q ? 'lucide' : t('lucide, a few to start from'))),
      shown.length > 0 && grid(shown, t('lucide’s icons')),
      h('p', { class: 'hint' }, !found.length
        ? (own.length ? t('lucide has none called that.') : t('No icon has that name. Press Enter to use it as typed: if it is not an icon, the refusal names the nearest.'))
        : found.length > shown.length ? t('{shown} of {total}: narrow the search for the rest.', { shown: shown.length, total: found.length.toLocaleString(I18N.locale) }) : o.current ? t('Chosen: {icon}.', { icon: o.current }) : '')));
}

/// An icon to choose, as a field: the one chosen and its name, and the
/// picker under it while it is open. `placeholder`: what is drawn with none.
function IconField(o) {
  const P = ip();
  const open = P.open === o.key;
  const redraw = o.redraw || render;
  const shown = o.current || o.placeholder;
  return h('div', { class: 'ip-field' + (open ? ' open' : ''), 'data-field': o.key },
    h('button', { type: 'button', class: 'ip-current', id: o.id || null, 'aria-expanded': open ? 'true' : 'false', onclick: () => openPicker(o.key, redraw) },
      h('span', { class: 'ip-well' + (o.current ? '' : ' quiet') }, shown ? LucideIcon(shown) : null),
      h('span', { class: 'mono' + (o.current ? '' : ' muted') }, o.current || (o.placeholder ? t('{icon}, the default', { icon: o.placeholder }) : t('None'))),
      h('span', { class: 'ip-grow' }),
      h('span', { class: 'ip-open' }, open ? t('Close') : t('Choose…'))),
    open && IconPicker({
      ...o, close: true,
      onpick: (n) => { closePicker(); o.onpick(n); },
      ondefault: o.ondefault && (() => { closePicker(); o.ondefault(); }),
      isDefault: !o.current, noDefault: !o.placeholder,
    }));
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
  return Object.fromEntries(Object.entries(value || {}).filter(([k, v]) => k in defaults && JSON.stringify(v) !== JSON.stringify(defaults[k])));
}

/// The links of the navigation, as `apply` writes them.
function shellMenu() {
  const ui = S.state.ui;
  if (ui && Array.isArray(ui.menu)) return ui.menu;
  // Before the pages are on: each model, under the app's name.
  return models().map((m) => ({ group: m.entry.domain ? title(m.entry.domain) : appEntry().name || 'App', domain: m.entry.domain || null, key: m.entry.name, title: title(plural(lower(m.entry.name))), icon: 'Table2', page: m.entry.name + '.list', url: '' }));
}

/// Where each link is: what `nav.bottom` names at the foot, in its order (a
/// domain's links whole, a model's or a page's alone), the rest at the top.
function shellPlaced(nav) {
  const items = shellMenu();
  const bottom = [];
  for (const key of nav.bottom || []) {
    const domain = key.startsWith('domain:') ? key.slice(7) : null;
    for (const item of items) {
      const hit = domain ? item.domain === domain : item.key === key;
      if (hit && !bottom.some((b) => b.item === item)) bottom.push({ item, whole: !!domain });
    }
  }
  return { top: items.filter((i) => !bottom.some((b) => b.item === i)), bottom };
}

/// The links in their groups: a domain's under its heading, with the
/// domain's icon beside it, when the navigation is grouped by domain. At
/// the foot, a domain moved there whole keeps its heading for the header's
/// menu, and the rest are links of their own, in the order named.
function shellGroups(nav) {
  const { top, bottom } = shellPlaced(nav);
  const grouped = (list, merge) => {
    const groups = [];
    for (const { item, whole } of list) {
      const label = nav.groups && whole ? item.group : '';
      let g = merge ? groups.find((x) => x.label === label) : groups[groups.length - 1];
      if (!g || g.label !== label) groups.push((g = { label, icon: (label && item.group_icon) || null, items: [] }));
      g.items.push(item);
    }
    return groups;
  };
  return { top: grouped(top.map((item) => ({ item, whole: true })), true), bottom: grouped(bottom, false) };
}

/// The bell is drawn when a notification is kept in the app, as it is there.
const shellBell = () => ofKind('notification').some((n) => (n.entry.via || []).includes('database'));

// ---------------------------------------------------------------- icons

/// Icons drawn for the preview, after the lucide names the pages use, until
/// lucide's own lines for them arrive.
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
  Bell: 'M10.3 21a1.94 1.94 0 0 0 3.4 0M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9',
  PanelLeft: 'M4 4.5h16v15H4zM9.5 4.5v15',
  Menu: 'M4 7h16M4 12h16M4 17h16',
  Search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4',
};

/// An icon of the shell, as lucide draws it: these lines until it arrives.
function ShellIcon(name, cls) {
  return LucideIcon(name, 'sh-ico' + (cls ? ' ' + cls : ''));
}

// ---------------------------------------------------------------- the shell

/// A page inside the app's shell. `opts`: `main` (the page), `current` (the
/// page shown, as `page show` names it), `crumbs` (the breadcrumbs above it,
/// as the app has them) or `crumb` (one), `mode`, `scope` (which preview, so
/// that two keep their menus apart), `onpick(item)` (a link pressed),
/// `onlook()` (the light/dark button pressed).
function AppShell(opts) {
  const nav = shellNav();
  const look = shellLook();
  const { top: groups, bottom: foot } = shellGroups(nav);
  const current = opts.current || '';
  const model = current.split('.')[0];
  const isOn = (item) => item.page === current || (current.includes('.') && item.page === model + '.list');
  const scope = opts.scope || 'page';
  const pick = (item) => (e) => {
    e.preventDefault();
    S.shellOpen = null;
    if (opts.onpick) { e.stopPropagation(); opts.onpick(item); } else render();
  };
  // The bell, the light/dark button and the account menu, as the top bar
  // and the header have them.
  const dark = look.dark && opts.mode === 'dark';
  const switchTo = dark ? 'Switch to light mode' : 'Switch to dark mode';
  const onlook = (e) => { if (opts.onlook) { e.stopPropagation(); opts.onlook(); } };
  const buttons = h('div', { class: 'sh-buttons' },
    shellBell() && h('span', { class: 'sh-iconbtn sh-bell', title: 'Notifications' }, ShellIcon('Bell')),
    look.toggle && look.dark && h('button', { type: 'button', class: 'sh-iconbtn sh-toggle', 'aria-label': switchTo, title: switchTo, onclick: onlook }, ShellIcon(dark ? 'Moon' : 'Sun')),
    h('span', { class: 'sh-account', title: 'Ada Lovelace' }, h('i', { class: 'sh-avatar round' }, 'AL')));
  const trail = opts.crumbs || [opts.crumb || ''];
  const crumbs = h('div', { class: 'sh-crumbs' },
    trail.map((c, i) => [i > 0 && h('span', { class: 'sh-sep' }, '/'), h('span', { class: 'sh-crumb' + (i === trail.length - 1 ? ' now' : '') }, c)]));
  // The sidebar closes as the trigger says: to its icons, or out of sight.
  S.shellShut = S.shellShut || {};
  const shut = nav.layout === 'sidebar' && nav.collapsible !== 'none' && !!S.shellShut[scope];
  const trigger = nav.layout === 'sidebar' && nav.collapsible !== 'none' && h('button', {
    type: 'button', class: 'sh-trigger', 'aria-label': shut ? t('Open the sidebar') : t('Close the sidebar'),
    title: shut ? t('Open the sidebar') : nav.collapsible === 'icon' ? t('Close the sidebar to its icons') : t('Close the sidebar'),
    onclick: (e) => { e.stopPropagation(); S.shellShut[scope] = !shut; render(); },
  }, ShellIcon('PanelLeft'));

  if (nav.layout === 'header') {
    const open = S.shellOpen && S.shellOpen.startsWith(scope + ':') ? S.shellOpen.slice(scope.length + 1) : null;
    // A tab's words give way before anything overlaps: the header's buttons keep their room.
    const words = (text) => h('span', { class: 'sh-words' }, text);
    const tab = (item) => h('a', { href: '#', class: 'sh-tab' + (isOn(item) ? ' on' : ''), title: item.title, onclick: pick(item) }, ShellIcon(item.icon), words(item.title));
    return h('div', { class: 'sh sh-top' },
      h('header', { class: 'sh-head' },
        ShellBrand(),
        h('nav', { class: 'sh-tabs' },
          h('a', { href: '#', class: 'sh-tab', onclick: (e) => e.preventDefault() }, ShellIcon('LayoutGrid'), words('Dashboard')),
          // What sits at the foot of the sidebar comes last here.
          [...groups, ...foot].map((g) => (g.label && g.items.length > 1
            ? h('span', { class: 'sh-menu' + (open === g.label ? ' open' : '') },
              h('button', { type: 'button', class: 'sh-tab' + (g.items.some(isOn) ? ' on' : ''), 'aria-expanded': open === g.label ? 'true' : 'false',
                onclick: (e) => { e.stopPropagation(); S.shellOpen = open === g.label ? null : scope + ':' + g.label; render(); } }, g.icon && ShellIcon(g.icon), words(g.label), ShellIcon('ChevronDown', 'sh-chev')),
              open === g.label && h('div', { class: 'sh-drop' }, g.items.map((item) => h('a', { href: '#', class: 'sh-drop-link' + (isOn(item) ? ' on' : ''), onclick: pick(item) }, ShellIcon(item.icon), item.title))))
            : g.items.map(tab)))),
        h('span', { class: 'sh-grow' }),
        h('span', { class: 'sh-iconbtn' }, ShellIcon('Search')),
        buttons),
      // The kit's header draws the breadcrumbs under it when there are two or more.
      trail.length > 1 && h('div', { class: 'sh-trail' }, crumbs),
      h('div', { class: 'sh-main' }, opts.main));
  }

  const link = (item, small) => h('a', { href: '#', class: 'sh-link' + (small ? ' small' : '') + (isOn(item) ? ' on' : ''), title: shut ? item.title : item.url || null, onclick: pick(item) }, ShellIcon(item.icon), h('span', {}, item.title));
  const below = foot.flatMap((g) => g.items);
  return h('div', { class: 'sh sh-side v-' + nav.variant + (shut ? ' shut-' + nav.collapsible : '') },
    h('aside', { class: 'sh-bar' },
      ShellBrand(),
      h('div', { class: 'sh-group' }, h('span', { class: 'sh-label' }, 'Platform'), h('a', { href: '#', class: 'sh-link', onclick: (e) => e.preventDefault() }, ShellIcon('LayoutGrid'), h('span', {}, 'Dashboard'))),
      groups.map((g) => h('div', { class: 'sh-group' }, g.label && h('span', { class: 'sh-label' }, g.icon && ShellIcon(g.icon), g.label), g.items.map((item) => link(item)))),
      below.length > 0 && h('div', { class: 'sh-group sh-bottom' }, below.map((item) => link(item, true)))),
    h('div', { class: 'sh-main' },
      h('div', { class: 'sh-topbar' }, trigger, trigger && h('i', { class: 'sh-rule' }), crumbs, buttons),
      opts.main));
}

/// The layout of a page open to anyone, as the app draws it: the app's mark
/// and name, the open pages its header links to, the light/dark button, and
/// the way in: Log in for a visitor, the dashboard for a user signed in.
function PublicShell(opts) {
  const look = shellLook();
  const dark = look.dark && opts.mode === 'dark';
  const switchTo = dark ? 'Switch to light mode' : 'Switch to dark mode';
  const onlook = (e) => { if (opts.onlook) { e.stopPropagation(); opts.onlook(); } };
  const pick = (name) => (e) => { e.preventDefault(); if (opts.onpick) { e.stopPropagation(); opts.onpick(name); } };
  return h('div', { class: 'sh sh-top sh-open' },
    h('header', { class: 'sh-head' },
      ShellBrand(),
      h('nav', { class: 'sh-tabs' },
        (opts.links || []).map((l) => h('a', { href: '#', class: 'sh-open-link' + (l.name === opts.current ? ' on' : ''), title: l.url || null, onclick: pick(l.name) }, l.title))),
      h('span', { class: 'sh-grow' }),
      h('div', { class: 'sh-buttons' },
        look.toggle && look.dark && h('button', { type: 'button', class: 'sh-iconbtn sh-toggle', 'aria-label': switchTo, title: switchTo, onclick: onlook }, ShellIcon(dark ? 'Moon' : 'Sun')),
        h('span', { class: 'pv-btn sh-way ' + (opts.user ? 'outline' : 'primary') }, opts.user ? 'Dashboard' : 'Log in'))),
    h('div', { class: 'sh-main' }, opts.main));
}

// A menu left open closes at the next press elsewhere.
document.addEventListener('click', (e) => {
  if (S && S.shellOpen && !e.target.closest('.sh-menu')) { S.shellOpen = null; render(); }
});
