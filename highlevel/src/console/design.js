// The Highlevel console: the design of the app's own pages. The pages are
// drawn on top of the shadcn Laravel starter kit; their look is the kit's
// design tokens, with the app's laid over them. Tokens are edited here as a
// draft, seen at once in light and dark, and saved to highlevel/ui.json.
// A theme made for shadcn comes in as it is (a registry item, its cssVars, or
// the CSS that tweakcn and ui.shadcn.com/themes give) and goes out as one.
'use strict';

VIEWS.push(['design', t('Design')]);
if (sessionStorage.getItem('highlevel-view') === 'design') S.view = 'design';

const MODES = ['theme', 'light', 'dark'];

/// The tokens as the screens use them, in groups a person thinks in.
const TOKEN_GROUPS = [
  { key: 'brand', label: t('Brand colour'), about: t('The colour of buttons, links and what is chosen, and the text on it.'), names: ['primary', 'primary-foreground', 'ring'] },
  { key: 'surfaces', label: t('Surfaces'), about: t('The page, and the cards and menus on it.'), names: ['background', 'foreground', 'card', 'card-foreground', 'popover', 'popover-foreground'] },
  { key: 'quiet', label: t('Quiet colours'), about: t('Secondary buttons, hovered rows, hints and labels.'), names: ['secondary', 'secondary-foreground', 'muted', 'muted-foreground', 'accent', 'accent-foreground'] },
  { key: 'lines', label: t('Lines and danger'), about: t('Borders, the edges of inputs, and what deletes.'), names: ['border', 'input', 'destructive', 'destructive-foreground'] },
  { key: 'sidebar', label: t('Sidebar'), about: t('The navigation beside every page.'), names: ['sidebar', 'sidebar-foreground', 'sidebar-primary', 'sidebar-primary-foreground', 'sidebar-accent', 'sidebar-accent-foreground', 'sidebar-border', 'sidebar-ring'] },
  { key: 'charts', label: t('Charts'), about: t('The series of a chart, in order.'), names: ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5'] },
];

/// Tailwind's palette, at the shades shadcn's own themes use: the darker in
/// light mode, the lighter in dark mode.
const PRESETS = [
  { name: t('Neutral'), light: null, dark: null },
  { name: t('Blue'), light: 'oklch(0.546 0.245 262.881)', dark: 'oklch(0.707 0.165 254.624)' },
  { name: t('Green'), light: 'oklch(0.627 0.194 149.214)', dark: 'oklch(0.792 0.209 151.711)' },
  { name: t('Rose'), light: 'oklch(0.586 0.253 17.585)', dark: 'oklch(0.712 0.194 13.428)' },
  { name: t('Orange'), light: 'oklch(0.646 0.222 41.116)', dark: 'oklch(0.75 0.183 55.934)' },
  { name: t('Violet'), light: 'oklch(0.541 0.281 293.009)', dark: 'oklch(0.702 0.183 293.541)' },
];
const BRAND_TOKENS = ['primary', 'ring', 'sidebar-primary'];
/// Icons offered before a search: ones a mark is often made of.
const MARK_ICONS = ['Sparkles', 'ShoppingBag', 'Store', 'Rocket', 'Zap', 'Leaf', 'Flame', 'Gem', 'Crown', 'Star', 'Heart', 'Globe',
  'Box', 'Package', 'Layers', 'Hexagon', 'Triangle', 'Feather', 'Mountain', 'Sun', 'Cloud', 'Coffee', 'BookOpen', 'GraduationCap',
  'Briefcase', 'Building2', 'Plane', 'Music', 'Camera', 'Palette', 'PenTool', 'Code', 'Terminal', 'Cpu', 'Database', 'Shield',
  'Activity', 'Anchor', 'Aperture', 'Atom', 'Award', 'Bird', 'Compass', 'Cookie', 'Dna', 'Fish', 'Flower2', 'Wallet'];
const DENSITIES = [['compact', t('Compact'), 0.9], ['default', t('Default'), 1], ['comfortable', t('Comfortable'), 1.1]];
const FONTS = [
  [t('Kit'), null],
  [t('System'), 'ui-sans-serif, system-ui, sans-serif'],
  [t('Serif'), 'ui-serif, Georgia, Cambria, "Times New Roman", serif'],
  [t('Mono'), 'ui-monospace, SFMono-Regular, Menlo, monospace'],
];

// ---------------------------------------------------------------- the draft

const uiState = () => S.state.ui || null;
const uiRef = () => ofKind('ui')[0] || null;
const emptyTokens = () => ({ theme: {}, light: {}, dark: {} });

/// The kit's value of a token, or undefined for one the kit does not have.
function kitOf(mode, name) {
  const all = (uiState() && uiState().effective) || S.state.kit_tokens || {};
  const row = all[mode] && all[mode][name];
  return row ? row.kit : undefined;
}

const same = (a, b) => String(a).replace(/\s+/g, ' ').trim() === String(b).replace(/\s+/g, ' ').trim();

/// Only what differs from the kit, as the entry keeps it.
function trimmed(tokens) {
  const out = emptyTokens();
  for (const mode of MODES) {
    for (const [name, value] of Object.entries((tokens && tokens[mode]) || {})) {
      if (value == null || String(value).trim() === '') continue;
      const kit = kitOf(mode, name);
      if (kit !== undefined && same(kit, value)) continue;
      out[mode][name] = String(value).trim();
    }
  }
  return out;
}

const sorted = (o) => Object.fromEntries(Object.entries(o || {}).sort(([a], [b]) => (a < b ? -1 : 1)));
const tokensKey = (t) => JSON.stringify(MODES.map((m) => sorted(trimmed(t)[m])));

/// The entry's settings, as the draft holds them.
function stored() {
  const ref = uiRef();
  const e = ref ? ref.entry : {};
  return {
    kit: e.kit || 'react', api: e.api || '', prefix: e.prefix || '', tokens: { ...emptyTokens(), ...copy(e.tokens || {}) },
    nav: { ...SHELL_NAV, ...copy(e.nav || {}) }, appearance: { ...SHELL_LOOK, ...copy(e.appearance || {}) },
    brand: { ...SHELL_BRAND, ...copy(e.brand || {}) }, images: {},
  };
}

/// The draft, to tell whether it changed. The icons are not in it: each is
/// saved as it is chosen (below).
const draftKey = (d) => JSON.stringify([d.kit, d.api, d.prefix.replace(/^\/+|\/+$/g, ''), tokensKey(d.tokens),
  sorted(shellWritten(d.nav, SHELL_NAV)), sorted(shellWritten(lookFixed(d.appearance), SHELL_LOOK)), sorted(brandWritten(d.brand)),
  (d.images && d.images.light) || '', (d.images && d.images.dark) || '']);

/// Without a dark mode the app is light: a dark start goes with it.
function lookFixed(look) {
  const out = { ...SHELL_LOOK, ...(look || {}) };
  if (!out.dark && out.default === 'dark') out.default = 'system';
  return out;
}

/// Bring the draft up to date with the entry. A draft with changes is kept
/// when the entry changes under it; one without follows the entry.
function syncDesign() {
  if (!S.design) S.design = { mode: sessionStorage.getItem('highlevel-design-mode') || 'light', draft: null, saved: null };
  S.design.kit = (uiState() && uiState().effective) || S.state.kit_tokens || {};
  const now = stored();
  const nowKey = draftKey(now);
  if (!S.design.draft || (S.design.saved !== nowKey && !designDirty())) {
    S.design.draft = now;
  }
  S.design.changedUnder = S.design.saved !== null && S.design.saved !== nowKey && designDirty();
  S.design.saved = nowKey;
}

const designDirty = () => !!(S.design && S.design.draft && S.design.saved !== null && draftKey(S.design.draft) !== S.design.saved);

const draftTokens = () => S.design.draft.tokens;

function valueOf(mode, name) {
  const set = draftTokens()[mode] || {};
  return set[name] !== undefined ? set[name] : kitOf(mode, name);
}

/// Whether the app sets the token, rather than leaving it to the kit.
const isSet = (mode, name) => {
  const v = (draftTokens()[mode] || {})[name];
  return v !== undefined && !(kitOf(mode, name) !== undefined && same(kitOf(mode, name), v));
};

function setToken(mode, name, value) {
  const set = draftTokens()[mode];
  if (value == null || String(value).trim() === '') delete set[name];
  else set[name] = value;
}

/// Where a token lives: the fonts hold in both modes, the radius is the kit's light one.
function modeFor(name) {
  if (name.startsWith('font-')) return 'theme';
  if (name === 'radius' || name.startsWith('shadow-')) return 'light';
  if (name === 'spacing') return 'theme';
  return S.design.mode;
}

// ---------------------------------------------------------------- colours

/// A value as CSS has it: shadcn's older themes give bare HSL channels.
function cssColour(value) {
  const v = String(value || '').trim();
  return /^-?[\d.]+\s+[\d.]+%\s+[\d.]+%$/.test(v) ? 'hsl(' + v + ')' : v;
}

const isColour = (value) => !!value && typeof CSS !== 'undefined' && CSS.supports('color', cssColour(value));

let paintCanvas = null;
/// Any CSS colour as #rrggbb, through the browser's own reading of it.
function toHex(value) {
  if (!isColour(value)) return '#000000';
  if (!paintCanvas) paintCanvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  paintCanvas.canvas.width = paintCanvas.canvas.height = 1;
  paintCanvas.clearRect(0, 0, 1, 1);
  paintCanvas.fillStyle = '#000';
  paintCanvas.fillStyle = cssColour(value);
  paintCanvas.fillRect(0, 0, 1, 1);
  const [r, g, b] = paintCanvas.getImageData(0, 0, 1, 1).data;
  return '#' + [r, g, b].map((n) => n.toString(16).padStart(2, '0')).join('');
}

/// #rrggbb as oklch(), the way the kit writes its tokens.
function hexToOklch(hex) {
  const n = parseInt(hex.slice(1), 16);
  const lin = (c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const [r, g, b] = [lin((n >> 16) & 255), lin((n >> 8) & 255), lin(n & 255)];
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const C = Math.sqrt(A * A + B * B);
  let H = (Math.atan2(B, A) * 180) / Math.PI;
  if (H < 0) H += 360;
  const num = (x) => String(Number(x.toFixed(3)));
  return C < 0.0005 ? `oklch(${num(L)} 0 0)` : `oklch(${num(L)} ${num(C)} ${num(H)})`;
}

/// The text that reads best on a colour, by WCAG contrast: the kit's near
/// white or its near black.
function textOn(value) {
  const luminance = (hex) => {
    const n = parseInt(hex.slice(1), 16);
    const lin = (c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * lin((n >> 16) & 255) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
  };
  const ratio = (a, b) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  const bg = luminance(toHex(value));
  const white = 'oklch(0.985 0 0)';
  const black = 'oklch(0.205 0 0)';
  return ratio(bg, luminance(toHex(white))) >= ratio(bg, luminance(toHex(black))) ? white : black;
}

// ---------------------------------------------------------------- reading a theme

/// A theme pasted in: a shadcn registry item, its cssVars, or CSS with
/// `:root { … }` and `.dark { … }` (and `@theme { … }`) blocks.
function readTheme(text) {
  const given = text.trim();
  if (!given) throw new Error(t('Paste a theme first.'));
  if (given.startsWith('{')) {
    let value;
    try { value = JSON.parse(given); } catch (e) { throw new Error(t('That is not JSON that can be read: {error}', { error: String(e.message) })); }
    const vars = value.cssVars || value;
    if (!vars || typeof vars !== 'object' || !['theme', 'light', 'dark'].some((m) => vars[m])) {
      throw new Error(t('A theme is a shadcn registry item with cssVars, or the cssVars themselves: { "light": { … }, "dark": { … } }.'));
    }
    const out = emptyTokens();
    for (const mode of MODES) {
      for (const [name, v] of Object.entries(vars[mode] || {})) out[mode][name.replace(/^--/, '')] = String(v);
    }
    return { tokens: out, name: value.name || null };
  }
  const out = emptyTokens();
  const block = /([^{}]+)\{([^{}]*)\}/g;
  let found = false;
  for (const [, selector, body] of given.matchAll(block)) {
    const sel = selector.trim();
    const mode = /\.dark\b/.test(sel) ? 'dark' : /@theme/.test(sel) ? 'theme' : /:root|html/.test(sel) ? 'light' : null;
    if (!mode) continue;
    for (const [, name, v] of body.matchAll(/--([a-z0-9-]+)\s*:\s*([^;]+);?/gi)) {
      found = true;
      let target = mode;
      // Tailwind's own @theme mapping (`--color-primary: var(--primary)`) is the kit's, not a token.
      if (mode === 'theme' && (/^var\(/.test(v.trim()) || name.startsWith('color-') || name.startsWith('radius-'))) continue;
      if (mode === 'light' && name.startsWith('font-')) target = 'theme';
      out[target][name] = v.trim();
    }
  }
  if (!found) throw new Error(t('No tokens were found: paste a registry item, its cssVars, or CSS with :root and .dark blocks.'));
  return { tokens: out, name: null };
}

// ---------------------------------------------------------------- saving

async function saveDesign() {
  const ref = uiRef();
  if (!ref) return;
  const d = S.design.draft;
  const tokens = trimmed(d.tokens);
  const entry = { kind: 'ui', kit: d.kit || 'react' };
  if (d.api) entry.api = d.api;
  const prefix = d.prefix.replace(/^\/+|\/+$/g, '');
  if (prefix) entry.prefix = prefix;
  const kept = {};
  for (const mode of MODES) if (Object.keys(tokens[mode]).length) kept[mode] = sorted(tokens[mode]);
  if (Object.keys(kept).length) entry.tokens = kept;
  const nav = shellWritten(d.nav, SHELL_NAV);
  if (Object.keys(nav).length) entry.nav = nav;
  const look = shellWritten(lookFixed(d.appearance), SHELL_LOOK);
  if (Object.keys(look).length) entry.appearance = look;
  const brand = brandWritten(d.brand);
  if (Object.keys(brand).length) entry.brand = brand;
  // Whatever else the entry says is kept as it is: the icons too, which are saved as they are chosen.
  for (const [key, value] of Object.entries(ref.entry)) if (!(key in entry) && !['kit', 'api', 'prefix', 'tokens', 'nav', 'appearance', 'brand'].includes(key)) entry[key] = value;
  // A new image is brought in first, as SVG in highlevel/brand/, so that the
  // entry that names it is written beside it.
  const images = d.images || {};
  if (images.light || images.dark) {
    const args = {};
    if (images.light) args.image = images.light;
    if (images.dark) args.image_dark = images.dark;
    if (!(await act(tool('ui_brand', args)))) return;
  }
  await saveEntries([[ref, entry]], () => {
    S.design.draft = stored();
    S.design.saved = draftKey(S.design.draft);
    toast(S.state.app ? t('Saved. The running app takes the new look at the next build.') : t('Saved to highlevel/ui.json. Apply to write it into the app.'));
  });
}

function discardDesign() {
  S.design.draft = stored();
  render();
}

async function turnOnPages(spec) {
  const args = {};
  if (spec.api) args.api = spec.api;
  if (spec.prefix) args.prefix = spec.prefix;
  // Tokens tried before the pages were on stay in the draft, to be saved with them.
  const tried = trimmed(S.design.draft.tokens);
  await act(tool('add_ui', args), () => {
    S.design.draft = null;
    S.design.saved = null;
    syncDesign();
    S.design.draft.tokens = { ...emptyTokens(), ...tried };
    toast(designDirty() ? t('The pages are on. Save the tokens you tried, then review and apply.') : t('The pages are on. Review and apply to write them.'));
  });
}

// ---------------------------------------------------------------- the rail

function DesignRail() {
  syncDesign();
  const ui = uiState();
  const go = (key) => (e) => { e.preventDefault(); designGo(key); };
  return h('nav', { class: 'rail rail-design' },
    h('div', { class: 'rail-head' }, t('The app')),
    h('a', { class: 'rail-link', href: '#dz-nav', onclick: go('nav') }, t('Navigation'), h('span', { class: 'sub' }, shellNav().layout === 'header' ? t('Across the top') : t('Down the side'))),
    h('a', { class: 'rail-link', href: '#dz-look', onclick: go('look') }, t('Light and dark'), h('span', { class: 'sub' }, shellLook().dark ? t('Both') : t('Light only'))),
    h('a', { class: 'rail-link', href: '#dz-mark', onclick: go('mark') }, t('Mark and name'), h('span', { class: 'sub' }, { kit: t('The kit’s'), letters: t('Letters'), icon: t('Icon'), image: t('Image') }[markOf(shellBrand())])),
    h('a', { class: 'rail-link', href: '#dz-shape', onclick: go('shape') }, t('Shape'), h('span', { class: 'sub' }, densityWord())),
    S.state.icons && h('a', { class: 'rail-link', href: '#dz-icons', onclick: go('icons') }, t('Icons'), h('span', { class: 'sub' }, iconsWord())),
    h('div', { class: 'rail-head' }, t('Tokens')),
    [['presets', t('Presets')], ...TOKEN_GROUPS.map((g) => [g.key, g.label]), ['type', t('Fonts')], ['more', t('Other tokens')]]
      .map(([key, label]) => h('a', { class: 'rail-link', href: '#dz-' + key, onclick: (e) => { e.preventDefault(); designGo(key); } }, label)),
    h('div', { class: 'rail-head' }, t('Pages')),
    ui
      ? (ui.screens.length
        ? ui.screens.map((s) => h('a', { class: 'rail-link', href: '#dz-pages', onclick: (e) => { e.preventDefault(); designGo('pages'); } }, s.title, h('span', { class: 'sub mono' }, pagePath(s))))
        : h('p', { class: 'rail-note muted' }, t('No model is in the API yet.')))
      : h('p', { class: 'rail-note muted' }, t('Not on yet.')),
    h('div', { class: 'rail-foot' },
      h('button', { class: 'rail-link', onclick: () => openPanel('design-import') }, t('Import a shadcn theme')),
      ui && h('button', { class: 'rail-link', onclick: () => openPanel('design-export') }, t('Export as a registry item')),
      h('button', { class: 'rail-link', onclick: () => switchView('board') }, t('Storyboard'))));
}

function designGo(key) {
  const el = document.getElementById('dz-' + key);
  if (el) el.scrollIntoView({ block: 'start', behavior: 'smooth' });
}

function pagePath(screen) {
  const prefix = (S.design && S.design.draft && S.design.draft.prefix) || '';
  return (prefix ? '/' + prefix.replace(/^\/+|\/+$/g, '') : '') + screen.path;
}

// ---------------------------------------------------------------- the view

function Design() {
  syncDesign();
  const ui = uiState();
  const d = S.design;
  const dirty = designDirty();
  return h('main', { class: 'design dz-room', 'data-view': 'design' },
    h('header', { class: 'dz-top page-head slim' },
      h('div', { class: 'page-head-main' },
        h('h1', {}, t('Design')),
        h('p', { class: 'page-sub' }, t('The app’s own pages sit on the shadcn Laravel starter kit, and look as its design tokens say. Change a token and see it at once, in light and dark; what you leave alone stays the kit’s.'))),
      ui && h('div', { class: 'dz-actions' },
        d.changedUnder && h('span', { class: 'pill warn', title: t('Something else changed highlevel/ui.json while this draft was open. Saving puts the draft in its place.') }, t('Changed on disk')),
        dirty ? h('span', { class: 'pill quiet' }, t('Not saved')) : h('span', { class: 'pill ok' }, t('Saved')),
        button(t('Discard'), discardDesign, '', { disabled: !dirty }),
        button(t('Save'), saveDesign, 'primary', { disabled: !dirty }))),
    ui ? null : TurnOn(),
    h('div', { class: 'dz-split' },
      h('div', { class: 'dz-editor' },
        NavSettings(),
        LookSettings(),
        MarkSettings(),
        ShapeSettings(),
        S.state.icons && IconsSettings(),
        ModeSwitch(),
        Presets(),
        TOKEN_GROUPS.map(TokenGroup),
        TypeSettings(),
        OtherTokens(),
        ui && PagesSettings()),
      h('div', { class: 'dz-previews' },
        Preview('light'),
        Preview('dark'))));
}

function TurnOn() {
  const apis = (appEntry().apis || []).map((a) => a.version);
  const spec = S.design.turnOn || (S.design.turnOn = { api: apis[0] || '', prefix: '' });
  return h('section', { class: 'dz-turn-on' },
    h('h2', {}, t('Turn on the pages')),
    h('p', {}, t('Highlevel draws a list, a form to create and a record page for each model of an API, with its endpoints as buttons, as Inertia and React pages in the shadcn Laravel starter kit. They use the API’s requests, resources and policies, and sit in the kit’s sidebar beside its own pages.')),
    h('div', { class: 'muted' },
      madeHere()
        ? h('p', {}, t('They need an app made from the starter kit ({kit}), as {make} makes one. {doctor} says whether this app has what they need, with the command for what it lacks.', { kit: String((LANGS[appLang()] || LANGS.php).kit), make: code('highlevel new'), doctor: code('highlevel doctor') }))
        : h('p', {}, t('They are drawn in the app made from the starter kit ({kit}) around these entries, in this folder. Until then the tokens can be tried here, on the kit’s own look.', { kit: String((LANGS[appLang()] || LANGS.php).kit) })),
      !madeHere() && h('details', { class: 'more', open: S.make.running }, h('summary', {}, t('Make the app')), MakeApp(appLang(), !!S.state.ui))),
    apis.length
      ? h('div', { class: 'dz-turn-on-form' },
        field(t('API'), select(spec.api, apis, (v) => { spec.api = v; })),
        field(t('Served under'), input(spec.prefix, (v) => { spec.prefix = v; }, { placeholder: t('nothing, or admin') }), t('A path in front of every page, if any.')),
        button(t('Turn on the pages'), () => turnOnPages(spec), 'primary'))
      : h('p', { class: 'notice quiet' }, t('The pages are drawn from an API. Add one first, with a model in it.')));
}

// ---------------------------------------------------------------- the app's shell

/// A setting of the shell, in the draft: drawn again at once, saved with the rest.
function setShell(part, key, value) {
  S.design.draft[part] = { ...S.design.draft[part], [key]: value };
  render();
}

/// A setting, as a line: its name and what it means on the left, its control on the right.
function option(name, about, control) {
  return h('div', { class: 'dz-option' }, h('div', { class: 'dz-option-text' }, h('span', { class: 'dz-option-name' }, name), about && h('span', { class: 'dz-option-about' }, about)), control);
}

function NavSettings() {
  const nav = shellNav();
  const side = nav.layout === 'sidebar';
  const tile = (layout, name, about) => h('button', {
    type: 'button', class: 'dz-layout' + (nav.layout === layout ? ' on' : ''), role: 'radio', 'aria-checked': nav.layout === layout ? 'true' : 'false',
    onclick: () => setShell('nav', 'layout', layout),
  }, h('i', { class: 'dz-layout-draw ' + layout }, h('b'), h('u')), h('span', {}, name), h('span', { class: 'sub' }, about));
  return section('nav', t('Navigation'), t('Where the app’s pages are listed: the kit’s sidebar or its header, with the kit’s own links beside them.'),
    h('div', { class: 'dz-layouts', role: 'radiogroup', 'aria-label': t('Navigation') },
      tile('sidebar', t('Sidebar'), t('Down the side')),
      tile('header', t('Header'), t('Across the top'))),
    h('div', { class: 'dz-options' },
      side && option(t('Sidebar'), t('Inset sets the page on the sidebar’s colour.'),
        Choice(nav.variant, [['inset', t('Inset')], ['sidebar', t('Edge to edge')], ['floating', t('Floating')]], (v) => setShell('nav', 'variant', v), t('Sidebar'))),
      side && option(t('Closing it'), nav.collapsible === 'none' ? t('It stays open: there is no button to close it.') : t('The button by the page’s title closes it. Try it in the preview.'),
        Choice(nav.collapsible, [['icon', t('To its icons')], ['offcanvas', t('Out of sight')], ['none', t('Stays open')]], (v) => setShell('nav', 'collapsible', v), t('Closing it'))),
      option(t('Grouped by domain'), nav.groups
        ? (side ? t('A heading over each domain’s pages.') : t('A menu for each domain, and a link for a domain of one page.'))
        : t('Every page a link of its own, in one list.'),
      Switch(nav.groups, (v) => setShell('nav', 'groups', v), t('Grouped by domain')))),
    NavPlaces(nav, side));
}

/// Where each link sits: at the top, or at the foot of the sidebar (last in
/// the header). A domain moves with its links; a link of a domain at the
/// foot comes up with it.
function NavPlaces(nav, side) {
  const bottom = nav.bottom || [];
  const { bottom: placed } = shellPlaced(nav);
  const down = (item) => placed.some((b) => b.item === item);
  const move = (next) => setShell('nav', 'bottom', next);
  const items = shellMenu();
  const domains = [...new Set(items.map((i) => i.domain).filter(Boolean))];
  const ofDomain = (d) => (k) => items.some((i) => i.key === k && i.domain === d);
  const place = (label, on, onpick, off) => Choice(on ? 'bottom' : 'top', [['top', t('Top'), off], ['bottom', t('Bottom'), off]], onpick, t('{name}: top or bottom', { name: String(label) }));
  const row = (item, inner) => {
    const withDomain = item.domain && bottom.includes('domain:' + item.domain);
    return h('div', { class: 'dz-place' + (inner ? ' inner' : ''), 'data-key': item.key },
      h('span', { class: 'dz-place-name' }, ShellIcon(item.icon), h('span', {}, item.title)),
      place(item.title, down(item), (v) => move(v === 'bottom' ? [...bottom, item.key] : bottom.filter((k) => k !== item.key)),
        withDomain ? t('At the foot with the rest of {domain}: move the domain', { domain: title(item.domain) }) : null));
  };
  const domainRow = (d) => {
    const key = 'domain:' + d;
    const first = items.find((i) => i.domain === d);
    return h('div', { class: 'dz-place domain', 'data-key': key },
      h('span', { class: 'dz-place-name' }, first && first.group_icon && ShellIcon(first.group_icon), h('b', {}, first ? first.group : d)),
      place(d, bottom.includes(key), (v) => move(v === 'bottom' ? [...bottom.filter((k) => !ofDomain(d)(k)), key] : bottom.filter((k) => k !== key && !ofDomain(d)(k)))));
  };
  return h('div', { class: 'dz-places' },
    h('div', { class: 'dz-option-text' }, h('span', { class: 'dz-option-name' }, t('Top or bottom')),
      h('span', { class: 'dz-option-about' }, side ? t('Links at the bottom sit at the foot of the sidebar, smaller. A domain moves with its pages.') : t('Links at the bottom come last in the header. A domain moves with its pages.'))),
    items.filter((i) => !i.domain).map((i) => row(i)),
    domains.map((d) => [domainRow(d), items.filter((i) => i.domain === d).map((i) => row(i, true))]));
}

function LookSettings() {
  const look = shellLook();
  const noDark = look.dark ? null : t('The app has no dark mode.');
  return section('look', t('Light and dark'), t('Which modes the app has, which it opens in, and where its people choose.'),
    h('div', { class: 'dz-options' },
      option(t('Dark mode'), look.dark ? t('Pages follow the mode chosen, or the computer’s.') : t('Every page is light, whatever the computer says.'),
        Switch(look.dark, (v) => setShell('appearance', 'dark', v), t('Dark mode'))),
      option(t('Opens in'), look.dark
        ? (look.default === 'system' ? t('The computer’s mode, until someone picks one.') : t('This mode, until someone picks another.'))
        : t('Light: there is nothing else.'),
      Choice(look.dark ? look.default : 'light', [['system', t('System'), noDark], ['light', t('Light')], ['dark', t('Dark'), noDark]], (v) => setShell('appearance', 'default', v), t('Opens in'))),
      option(t('A light/dark button in the top bar'), !look.dark ? t('With one mode there is nothing to switch.')
        : look.toggle ? t('One press for the other mode, beside the bell. Settings keeps light, dark and system.') : t('Only in Settings, under Appearance.'),
      Switch(look.toggle && look.dark, (v) => setShell('appearance', 'toggle', v), t('A light/dark button in the top bar'), null, false, noDark))));
}

function ModeSwitch() {
  return h('div', { class: 'dz-mode' },
    h('span', { class: 'muted' }, t('Editing')),
    h('div', { class: 'seg' }, [['light', t('Light')], ['dark', t('Dark')]].map(([mode, label]) =>
      h('button', { class: S.design.mode === mode ? 'on' : '', onclick: () => { S.design.mode = mode; sessionStorage.setItem('highlevel-design-mode', mode); render(); } }, label))),
    h('span', { class: 'hint' }, S.design.mode === 'light' ? t('A light token leaves dark mode as it is.')
      : shellLook().dark ? t('A dark token leaves light mode as it is.') : t('The app has no dark mode: dark tokens are kept, and no page uses them.')));
}

function section(key, label, about, ...body) {
  return h('section', { class: 'dz-group', id: 'dz-' + key },
    h('header', {}, h('h2', {}, label), about && h('p', { class: 'muted' }, about)),
    ...body);
}

function Presets() {
  const current = (mode) => valueOf(mode, 'primary');
  const chosen = PRESETS.find((p) => (p.light ? same(current('light'), p.light) && same(current('dark'), p.dark) : !isSet('light', 'primary') && !isSet('dark', 'primary')));
  return section('presets', t('Presets'), t('A brand colour for buttons, focus rings and the sidebar, in both modes. Fine-tune it below.'),
    h('div', { class: 'dz-presets' }, PRESETS.map((p) => h('button', {
      type: 'button',
      class: 'dz-preset' + (p === chosen ? ' on' : ''),
      title: p.light ? t('{light} in light, {dark} in dark', { light: p.light, dark: p.dark }) : t('The kit’s own black and white'),
      onclick: () => applyPreset(p),
    }, h('i', { style: `background:${p.light || kitOf('light', 'primary')}` }), h('i', { style: `background:${p.dark || kitOf('dark', 'primary')}` }), p.name))));
}

function applyPreset(p) {
  for (const mode of ['light', 'dark']) {
    for (const name of BRAND_TOKENS) {
      const ring = name === 'ring';
      // The ring is the brand colour as the other mode has it: softer beside the button.
      const value = p[mode] && (ring ? p[mode === 'light' ? 'dark' : 'light'] : p[mode]);
      setToken(mode, name, value || null);
    }
    // A dark brand colour carries light text, and a light one dark text.
    for (const [on, fg] of [['primary', 'primary-foreground'], ['sidebar-primary', 'sidebar-primary-foreground']]) {
      if (!p[mode]) { setToken(mode, fg, null); continue; }
      setToken(mode, fg, textOn(valueOf(mode, on)));
    }
  }
  render();
}

function TokenGroup(group) {
  const mode = S.design.mode;
  const names = group.names.filter((n) => kitOf(mode, n) !== undefined || isSet(mode, n));
  return section(group.key, group.label, group.about, h('div', { class: 'dz-rows' }, names.map((n) => TokenRow(mode, n))));
}

function TokenRow(mode, name, more) {
  const value = valueOf(mode, name);
  const kit = kitOf(mode, name);
  const colour = isColour(value) || (kit !== undefined && isColour(kit));
  const set = isSet(mode, name);
  const row = h('div', { class: 'dz-row' + (set ? ' is-set' : ''), 'data-token': mode + ':' + name },
    colour
      ? h('label', { class: 'dz-swatch', title: t('Pick a colour') },
        h('i', { style: `background:${cssColour(value)}` }),
        h('input', { type: 'color', value: toHex(value), oninput: (e) => { const v = hexToOklch(e.target.value); setToken(mode, name, v); refreshRow(row, mode, name, v); } }))
      : h('span', { class: 'dz-swatch none' }),
    h('span', { class: 'dz-name mono' }, name),
    h('input', {
      type: 'text', class: 'dz-value mono', value: value == null ? '' : value, spellcheck: 'false', autocomplete: 'off',
      placeholder: kit || '',
      oninput: (e) => { setToken(mode, name, e.target.value); refreshRow(row, mode, name, null); },
    }),
    more || null,
    ResetToken(mode, name));
  return row;
}

function ResetToken(mode, name) {
  const kit = kitOf(mode, name);
  return isSet(mode, name)
    ? h('button', { class: 'dz-reset', type: 'button', title: kit === undefined ? t('Back to the kit’s: none') : t('Back to the kit’s: {value}', { value: String(kit) }), onclick: () => { setToken(mode, name, null); render(); } }, kit === undefined ? t('Remove') : t('Kit'))
    : h('span', { class: 'dz-reset quiet' }, t('kit'));
}

/// After a keystroke: the row and the previews follow, and the rest is left
/// alone, so that a click that ends the typing lands where it was aimed.
function refreshRow(row, mode, name, typed) {
  const value = valueOf(mode, name);
  const sw = row.querySelector('.dz-swatch i');
  if (sw) sw.style.background = cssColour(value);
  if (typed !== null) {
    const text = row.querySelector('.dz-value');
    if (text) text.value = typed;
  }
  row.classList.toggle('is-set', isSet(mode, name));
  row.lastChild.replaceWith(ResetToken(mode, name));
  paintPreviews();
  refreshSaved();
}

/// Whether there is something to save, without drawing the page again.
function refreshSaved() {
  const dirty = designDirty();
  const save = root.querySelector('.dz-actions .btn.primary');
  if (save) save.disabled = !dirty;
  const discard = root.querySelector('.dz-actions .btn:not(.primary)');
  if (discard) discard.disabled = !dirty;
  const pill = root.querySelector('.dz-actions .pill.ok, .dz-actions .pill.quiet');
  if (pill) { pill.className = 'pill ' + (dirty ? 'quiet' : 'ok'); pill.textContent = dirty ? t('Not saved') : t('Saved'); }
}

// ---------------------------------------------------------------- the mark and the name

function setBrand(changes) {
  S.design.draft.brand = { ...S.design.draft.brand, ...changes };
  render();
}

/// The mark's letters from the app's name: `shop` gives S, `my_shop` MS.
function initials(name) {
  const words = String(name || 'App').split(/[_\s-]+|(?=[A-Z])/).filter(Boolean);
  return (words.length > 1 ? words[0][0] + words[1][0] : words[0].slice(0, 1)).toUpperCase();
}

/// The previews' mark and name, and the browser's tab, drawn again without
/// the rest: so that typing goes on where it is.
function repaintBrand() {
  for (const el of root.querySelectorAll('.dz-preview .sh-brand')) el.replaceWith(ShellBrand());
  const tab = root.querySelector('.dz-tabs');
  if (tab) tab.replaceWith(BrowserTabs());
  refreshSaved();
}

function MarkSettings() {
  const d = S.design.draft;
  const brand = shellBrand();
  const shown = S.design.markTab && S.design.markTab !== markOf(brand) ? S.design.markTab : markOf(brand);
  const clear = { letters: undefined, icon: undefined, image: undefined, image_dark: undefined };
  const pickMark = (m) => {
    S.design.markTab = m;
    if (m === 'kit') return setBrand(clear);
    if (m === 'letters') return setBrand({ ...clear, letters: S.design.lastLetters || initials(appEntry().name) });
    if (m === 'icon') return setBrand({ ...clear, icon: S.design.lastIcon || 'Sparkles' });
    // An image waits for one to be chosen, unless the app has one already.
    const had = stored().brand;
    if (had.image) return setBrand({ ...clear, image: had.image, image_dark: had.image_dark });
    if (d.images && d.images.light) return setBrand({ ...clear, image: 'mark.svg', image_dark: d.images.dark ? 'mark-dark.svg' : undefined });
    render();
  };
  const nameKind = typeof brand.name !== 'string' ? 'app' : brand.name === '' ? 'none' : 'own';
  const tileAbout = brand.tile !== false ? t('On a square of the sidebar’s brand colour, rounded as the corners are.') : t('The mark alone, in the text colour.');
  return section('mark', t('Mark and name'), t('Where the kit draws its logo: the sidebar or the header, the menu on a phone, and the sign-in pages. The browser’s icon is drawn from it.'),
    h('div', { class: 'dz-options' },
      option(t('Mark'), { kit: t('The kit’s own logo.'), letters: t('One or two letters, in the app’s type.'), icon: t('One of lucide’s icons, as the pages use.'), image: t('An SVG, PNG, JPEG, WebP or GIF of at most 1 MB.') }[shown],
        Choice(shown, [['kit', t('Kit')], ['letters', t('Letters')], ['icon', t('Icon')], ['image', t('Image')]], pickMark, t('Mark'))),
      shown === 'letters' && h('div', { class: 'dz-option dz-option-body' },
        h('input', { type: 'text', class: 'dz-letters', maxlength: '2', value: brand.letters || '', 'aria-label': t('Letters'), spellcheck: 'false', autocomplete: 'off',
          oninput: (e) => { const v = e.target.value.replace(/\s/g, ''); S.design.lastLetters = v; d.brand = { ...d.brand, letters: v || undefined }; S.design.markTab = 'letters'; repaintBrand(); } }),
        h('span', { class: 'dz-option-about' }, t('Without spaces: S, Nw, 42.'))),
      shown === 'icon' && h('div', { class: 'dz-option dz-option-body' }, IconPicker({ key: 'brand', current: brand.icon, suggest: MARK_ICONS,
        onpick: (name) => { S.design.lastIcon = name; S.design.markTab = 'icon'; setBrand({ ...clear, icon: name }); } })),
      shown === 'image' && h('div', { class: 'dz-option dz-option-body' }, ImagePicker(brand)),
      option(t('Name beside it'), nameKind === 'app' ? t('The app’s name, as APP_NAME sets it.') : nameKind === 'none' ? t('The mark alone, as for a logo that holds the name.') : t('A name of its own, in place of the app’s.'),
        Choice(nameKind, [['app', t('The app’s')], ['own', t('Its own')], ['none', t('None')]], (v) => setBrand({ name: v === 'app' ? undefined : v === 'none' ? '' : brand.name || title(appEntry().name || 'App') }), t('Name beside it'))),
      nameKind === 'own' && h('div', { class: 'dz-option dz-option-body' },
        h('input', { type: 'text', class: 'dz-brand-name', maxlength: '60', value: brand.name, 'aria-label': t('Name'), autocomplete: 'off',
          oninput: (e) => { d.brand = { ...d.brand, name: e.target.value }; repaintBrand(); } })),
      option(t('On a tile'), tileAbout, Switch(brand.tile !== false, (v) => setBrand({ tile: v }), t('On a tile'))),
      option(t('The browser’s icon'), markOf(brand) === 'kit' ? t('The kit’s, until the app has a mark of its own.') : brand.favicon !== false ? t('Drawn from the mark, in light and dark as the computer is.') : t('The kit’s own.'),
        Switch(brand.favicon !== false && markOf(brand) !== 'kit', (v) => setBrand({ favicon: v }), t('The browser’s icon'), null, false, markOf(brand) === 'kit' ? t('The app has no mark of its own.') : null))),
    BrowserTabs());
}

/// The browser's tab, with the icon it would show.
function BrowserTabs() {
  const brand = shellBrand();
  const own = brand.favicon !== false && markOf(brand) !== 'kit';
  const name = typeof brand.name === 'string' && brand.name ? brand.name : title(appEntry().name || 'App');
  const tab = (mode) => h('div', { class: 'dz-tab dz-tab-' + mode, 'data-mode': mode, style: previewVars(mode) },
    own ? BrandMark(brand, 'fav') : h('i', { class: 'sh-logo fav kit-fav' }),
    h('span', {}, 'Dashboard - ' + name));
  return h('div', { class: 'dz-tabs', 'aria-label': t('The browser’s tab') }, tab('light'), shellLook().dark && tab('dark'));
}

function ImagePicker(brand) {
  const d = S.design.draft;
  const choose = (which) => {
    const input = h('input', { type: 'file', accept: 'image/svg+xml,image/png,image/jpeg,image/webp,image/gif' });
    input.onchange = () => {
      const file = input.files && input.files[0];
      if (!file) return;
      if (file.size > 1024 * 1024) return toast(t('The image is {size} KB; a mark may be at most 1024 KB.', { size: Math.round(file.size / 1024) }), 'bad');
      const reader = new FileReader();
      reader.onload = () => {
        d.images = { ...(d.images || {}), [which]: reader.result };
        S.design.markTab = 'image';
        setBrand(which === 'light'
          ? { letters: undefined, icon: undefined, image: 'mark.svg', image_dark: brand.image_dark }
          : { image_dark: 'mark-dark.svg' });
      };
      reader.readAsDataURL(file);
    };
    input.click();
  };
  const light = brand.image && brandImage(brand.image);
  const dark = brand.image_dark && brandImage(brand.image_dark);
  const slot = (which, url, label, about) => h('div', { class: 'dz-image ' + which },
    h('span', { class: 'dz-image-well' }, url ? h('img', { src: url, alt: '' }) : h('span', { class: 'muted' }, t('None'))),
    h('span', { class: 'dz-option-text' }, h('span', { class: 'dz-option-name' }, label), h('span', { class: 'dz-option-about' }, about)),
    h('span', { class: 'dz-image-acts' },
      button(url ? t('Replace') : t('Choose…'), () => choose(which)),
      which === 'dark' && url && button(t('Remove'), () => { if (d.images) delete d.images.dark; setBrand({ image_dark: undefined }); })));
  return h('div', { class: 'dz-images' },
    slot('light', light, t('Image'), t('Kept as SVG in highlevel/brand/. One that runs scripts or loads from elsewhere is refused.')),
    brand.image && slot('dark', dark, t('In dark mode'), dark ? t('Drawn where the page is dark.') : t('For when the image would not show on a dark sidebar.')));
}

// ---------------------------------------------------------------- icons

/// How many slots have an icon set, in a word for the rail.
function iconsWord() {
  const list = (S.state.icons && S.state.icons.icons) || [];
  const set = list.filter((s) => s.set).length;
  return set ? t.n(set, '{n} set', '{n} set') : t('By default');
}

/// Every slot an icon marks, as `ui icon` lists them, in groups: each model
/// with its own endpoints and the values of its enums, then the domains,
/// then the notifications.
function slotGroups() {
  const groups = [];
  const group = (key, label, about) => {
    let g = groups.find((x) => x.key === key);
    if (!g) groups.push((g = { key, label, about, rows: [] }));
    return g;
  };
  for (const s of (S.state.icons && S.state.icons.icons) || []) {
    if (s.kind === 'domain') group('domains', t('Domains'), t('Their headings in the navigation')).rows.push(s);
    else if (s.kind === 'notification') group('notifications', t('Notifications'), t('Their lines in the bell')).rows.push(s);
    else { const model = s.slot.split('.')[0]; group('model:' + model, title(model), t('Its pages, its own endpoints, the values of its enums')).rows.push(s); }
  }
  const rank = (g) => (g.key === 'domains' ? 1 : g.key === 'notifications' ? 2 : 0);
  return groups.map((g, i) => [g, i]).sort(([a, i], [b, j]) => rank(a) - rank(b) || i - j).map(([g]) => g);
}

/// What a slot marks, in words: `Order.ship_paid` is “Ship paid”.
function slotWords(s) {
  const key = s.slot;
  if (s.kind === 'value') return title(key.slice(key.indexOf('=') + 1));
  if (s.kind === 'endpoint') return title(key.slice(key.indexOf('.') + 1));
  if (key.includes(':')) return title(key.slice(key.indexOf(':') + 1));
  return title(key);
}

/// A slot's icon, set at once with `ui icon`, or given back its default.
function setSlotIcon(slot, icon, key) {
  iconAct({ key, redraw: render }, tool('ui_icon', icon ? { slot, icon } : { slot, reset: true }), () => closePicker());
}

function SlotRow(s) {
  const key = 'slot:' + s.slot;
  const open = ip().open === key;
  const how = s.set ? 'set' : s.icon ? 'by default' : 'none';
  return [
    h('button', {
      type: 'button', class: 'dz-slot' + (open ? ' open' : '') + (s.set ? ' is-set' : ''), 'data-slot': s.slot, 'aria-expanded': open ? 'true' : 'false',
      title: s.set ? t('Chosen for it') : s.icon ? t('From the words of its name') : t('None of the words of its name is known'),
      onclick: () => openPicker(key),
    },
    h('span', { class: 'ip-well' + (s.icon ? '' : ' quiet') }, s.icon ? LucideIcon(s.icon) : null),
    h('span', { class: 'dz-slot-text' }, h('span', { class: 'dz-slot-name' }, slotWords(s)), h('span', { class: 'dz-slot-key mono' }, s.slot)),
    h('span', { class: 'dz-slot-icon mono' }, s.icon ? (s.own ? t('{icon}, yours', { icon: String(s.icon) }) : s.icon) : ''),
    h('span', { class: 'dz-slot-how ' + how.replace(' ', '-') }, s.set ? t('set') : s.icon ? t('by default') : t('none'))),
    open && h('div', { class: 'dz-slot-pick' }, IconPicker({
      key, current: s.icon, close: true, isDefault: !s.set,
      onpick: (name) => setSlotIcon(s.slot, name, key),
      ondefault: () => setSlotIcon(s.slot, null, key),
    })),
  ];
}

/// The standard actions: one icon each, on every model, not to be changed.
function StandardRows() {
  const standard = (S.state.icons && S.state.icons.standard) || {};
  return Object.entries(standard).map(([action, icon]) => h('div', {
    class: 'dz-slot fixed', 'data-action': action, title: t('Drawn alike on every model, so that a button means one thing wherever it is'),
  },
  h('span', { class: 'ip-well' }, LucideIcon(icon)),
  h('span', { class: 'dz-slot-text' }, h('span', { class: 'dz-slot-name' }, title(action)), h('span', { class: 'dz-slot-key mono' }, action)),
  h('span', { class: 'dz-slot-icon mono' }, icon),
  h('span', { class: 'dz-slot-how fixed' }, t('fixed'))));
}

function IconsSettings() {
  const head = (label, about) => h('div', { class: 'dz-slot-head' }, h('span', {}, label), about && h('span', { class: 'muted' }, about));
  return section('icons', t('Icons'), t('What marks each thing on the pages: a model, its own endpoints, the values of its enums, a domain, a notification. One left alone takes an icon from the words of its name. A choice is saved at once, as {command} saves it.', { command: code('highlevel ui icon') }),
    h('div', { class: 'dz-slots' },
      slotGroups().map((g) => h('div', { class: 'dz-slot-group', 'data-group': g.key }, head(g.label, g.about), g.rows.map(SlotRow))),
      h('div', { class: 'dz-slot-group', 'data-group': 'standard' }, head(t('Standard actions'), t('The same on every model')), StandardRows())));
}

// ---------------------------------------------------------------- shape

const shapePresets = () => (uiState() && uiState().shape && uiState().shape.presets) || [];
const shadowSteps = () => (uiState() && uiState().shape && uiState().shape.steps) || ['2xs', 'xs', 'sm', 'md', 'lg', 'xl', '2xl'];
const remOf = (v) => { const n = parseFloat(v); return Number.isNaN(n) ? 0 : /px$/.test(String(v).trim()) ? n / 16 : n; };
const num = (v, places) => String(Number(v.toFixed(places)));

/// Spacing as a share of the kit's: 0.9 for 0.225rem.
function densityNow() {
  return Math.round((remOf(valueOf('theme', 'spacing') || '0.25rem') / 0.25) * 1000) / 1000;
}

function densityWord() {
  const d = densityNow();
  const named = DENSITIES.find(([, , r]) => Math.abs(r - d) < 1e-6);
  return named ? named[1] : Math.round(d * 100) + '%';
}

/// A shadow preset's name and what it does, in the console's language. A
/// preset the console does not know yet is shown as the server names it.
const SHADOW_WORDS = {
  flat: () => [t('Flat'), t('Buttons, fields and cards lie flat on the page, set apart by their borders; menus and dialogs keep a shadow.')],
  kit: () => [t('Kit'), t("Tailwind's own, as the kit has them.")],
  raised: () => [t('Raised'), t('Softer and wider, so cards and menus stand off the page.')],
};
const shadowName = (p) => (SHADOW_WORDS[p.name] ? SHADOW_WORDS[p.name]()[0] : p.name[0].toUpperCase() + p.name.slice(1));
const shadowAbout = (p) => (SHADOW_WORDS[p.name] ? SHADOW_WORDS[p.name]()[1] : p.about.replace(/^./, (c) => c.toUpperCase()) + '.');

/// The preset the shadows are, as the draft has them.
function shadowPresetNow() {
  const steps = shadowSteps();
  return shapePresets().find((p) => steps.every((step, i) => {
    const name = 'shadow-' + step;
    const dark = draftTokens().dark[name];
    return same(valueOf('light', name) || '', p.light[i]) && (p.dark ? dark !== undefined && same(dark, p.dark[i]) : dark === undefined);
  }));
}

function applyShadows(p) {
  shadowSteps().forEach((step, i) => {
    const name = 'shadow-' + step;
    setToken('light', name, same(kitOf('light', name) || '', p.light[i]) ? null : p.light[i]);
    setToken('dark', name, p.dark ? p.dark[i] : null);
    delete draftTokens().theme[name];
  });
  render();
}

/// A slider that moves the previews as it is dragged, and draws the rest
/// when it is let go.
function Slider(value, min, max, step, label, onmove) {
  const out = h('output', { class: 'dz-slider-value mono' }, label(value));
  const range = h('input', { type: 'range', min, max, step, value, class: 'dz-slider', 'aria-valuetext': label(value),
    oninput: (e) => { const v = Number(e.target.value); onmove(v); out.textContent = label(v); e.target.setAttribute('aria-valuetext', label(v)); paintPreviews(); refreshSaved(); },
    onchange: () => render() });
  return h('span', { class: 'dz-slider-wrap' }, range, out);
}

function ShapeSettings() {
  const r = remOf(valueOf('light', 'radius'));
  const d = densityNow();
  const preset = shadowPresetNow();
  const corners = (v) => (v === 0 ? t('Square') : num(v, 4) + 'rem · ' + num(v * 16, 1) + 'px');
  const named = DENSITIES.find(([, , ratio]) => Math.abs(ratio - d) < 1e-6);
  return section('shape', t('Shape'), t('How round the corners are, how close things sit, and how shadows fall: the radius, Tailwind’s spacing and its shadows, as tokens.'),
    h('div', { class: 'dz-options' },
      option(t('Corners'), t('Buttons and fields take this, less a little; cards and dialogs a little more.'),
        Slider(r, 0, 1.25, 0.0625, corners, (v) => setToken('light', 'radius', num(v, 4) + 'rem'))),
      option(t('Density'), named && named[0] !== 'default' ? t('Every gap, padding and control height is {percent}% of the kit’s; text keeps its size.', { percent: Math.round(d * 100) }) : t('How much room there is around everything: padding, gaps and the height of controls.'),
        h('span', { class: 'dz-inline' },
          Choice(named ? named[0] : '', DENSITIES.map(([k, label]) => [k, label]), (k) => { const ratio = DENSITIES.find(([key]) => key === k)[2]; setToken('theme', 'spacing', ratio === 1 ? null : num(0.25 * ratio, 4) + 'rem'); render(); }, t('Density')),
          Slider(d, 0.75, 1.25, 0.025, (v) => Math.round(v * 100) + '%', (v) => setToken('theme', 'spacing', Math.abs(v - 1) < 1e-6 ? null : num(0.25 * v, 4) + 'rem')))),
      option(t('Shadows'), preset ? shadowAbout(preset) : t('Shadows of their own, set below as tokens.'),
        h('span', { class: 'dz-shadows', role: 'radiogroup', 'aria-label': t('Shadows') }, shapePresets().map((p) => h('button', {
          type: 'button', class: 'dz-shadow' + (preset === p ? ' on' : ''), role: 'radio', 'aria-checked': preset === p ? 'true' : 'false', onclick: () => applyShadows(p),
        }, h('i', { style: `box-shadow:${p.light[2]}` }), shadowName(p)))))));
}

function TypeSettings() {
  const font = valueOf('theme', 'font-sans');
  return section('type', t('Fonts'), t('The type the pages are set in, in light and dark.'),
    h('div', { class: 'dz-chips' }, h('span', { class: 'muted' }, t('Fonts')),
      FONTS.map(([label, value]) => h('button', { type: 'button', class: 'dz-chip' + ((value ? same(font, value) : !isSet('theme', 'font-sans')) ? ' on' : ''), style: `font-family:${value || kitOf('theme', 'font-sans')}`, onclick: () => { setToken('theme', 'font-sans', value); render(); } }, label))),
    h('div', { class: 'dz-rows' }, ['font-sans', 'font-serif', 'font-mono'].map((n) => TokenRow('theme', n))),
    h('p', { class: 'hint' }, t('A font the kit does not load, such as Inter, is loaded by the app: add it to resources/views/app.blade.php.')));
}

function OtherTokens() {
  const known = new Set([...TOKEN_GROUPS.flatMap((g) => g.names), 'radius', 'spacing', 'font-sans', 'font-serif', 'font-mono', ...shadowSteps().map((s) => 'shadow-' + s)]);
  const rows = [];
  for (const mode of MODES) {
    for (const name of Object.keys(draftTokens()[mode] || {})) {
      if (!known.has(name) && (mode === 'theme' || mode === S.design.mode)) rows.push(TokenRow(mode, name, h('span', { class: 'tag' }, { theme: t('both'), light: t('light'), dark: t('dark') }[mode] || mode)));
    }
  }
  const add = S.design.adding || (S.design.adding = { name: '', value: '', both: false });
  return section('more', t('Other tokens'), t('A token of your own, for a class of your own: `font-heading` gives Tailwind `font-heading`.'),
    rows.length ? h('div', { class: 'dz-rows' }, rows) : null,
    h('div', { class: 'dz-add' },
      input(add.name, (v) => { add.name = v.replace(/^--/, '').trim(); }, { placeholder: t('name, such as font-heading'), class: 'mono' }),
      input(add.value, (v) => { add.value = v; }, { placeholder: t('value'), class: 'mono' }),
      check(t('In both modes'), add.both, (v) => { add.both = v; }),
      button(t('Add'), () => {
        if (!/^[a-z][a-z0-9-]*$/.test(add.name)) return toast(t('A token’s name is lowercase letters, digits and dashes, such as font-heading.'), 'bad');
        if (!add.value.trim()) return toast(t('Give the token a value.'), 'bad');
        setToken(add.both ? 'theme' : S.design.mode, add.name, add.value.trim());
        S.design.adding = null;
        render();
      })));
}

function PagesSettings() {
  const d = S.design.draft;
  const ui = uiState();
  const apis = (appEntry().apis || []).map((a) => a.version);
  return section('pages', t('Pages'), t('Where the pages are and what they are drawn from. Each model of the API has a list, a form to create one and a record page, as its policy allows.'),
    h('div', { class: 'dz-settings' },
      field(t('Kit'), select(d.kit, [['react', 'React (php-react)'], ['vue', t('{kit}: planned', { kit: 'Vue' })], ['svelte', t('{kit}: planned', { kit: 'Svelte' })]], (v) => { d.kit = v; render(); })),
      field(t('API'), select(d.api || apis[0] || '', apis, (v) => { d.api = v; render(); })),
      field(t('Served under'), input(d.prefix, (v) => { d.prefix = v; refreshSaved(); }, { placeholder: t('nothing, or admin'), onchange: () => render() }), t('A path in front of every page.'))),
    h('table', { class: 'dz-pages' },
      h('thead', {}, h('tr', {}, h('th', {}, t('Model')), h('th', {}, t('Path')), h('th', {}, t('Pages')), h('th', {}, t('Buttons')), h('th', {}, t('Icon')))),
      h('tbody', {}, ui.screens.map((s) => {
        const key = 'pages:' + s.model;
        const open = ip().open === key;
        const slot = ((S.state.icons && S.state.icons.icons) || []).find((x) => x.slot === s.model) || { slot: s.model, icon: s.icon, set: false };
        return [
          h('tr', {},
            h('td', {}, s.title, h('span', { class: 'sub mono' }, s.model)),
            h('td', { class: 'mono' }, pagePath(s)),
            h('td', {}, s.pages.map((p) => tag(p))),
            h('td', {}, s.endpoints.length ? s.endpoints.map((e) => h('span', { class: 'tag dz-endpoint' }, PageIcon(slotIcon(s.model + '.' + e.name)), e.on === 'collection' ? t('{endpoint} (list)', { endpoint: String(e.label) }) : e.label)) : h('span', { class: 'muted' }, t('none'))),
            h('td', {}, h('button', { type: 'button', class: 'ip-current small', 'data-model': s.model, 'aria-expanded': open ? 'true' : 'false', title: slot.set ? t('Chosen for it') : t('By default: from the words of its name'), onclick: () => openPicker(key) },
              h('span', { class: 'ip-well' + (slot.icon ? '' : ' quiet') }, slot.icon && LucideIcon(slot.icon)),
              h('span', { class: 'mono' + (slot.set ? '' : ' muted') }, slot.icon || t('None'))))),
          open && h('tr', { class: 'dz-pick-row' }, h('td', { colspan: 5 }, IconPicker({
            key, current: slot.icon, close: true, isDefault: !slot.set,
            onpick: (name) => setSlotIcon(s.model, name, key),
            ondefault: () => setSlotIcon(s.model, null, key),
          }))),
        ];
      }))),
    h('p', { class: 'hint' }, t('A model’s icon marks it in the navigation and on its pages. Its buttons and the values of its enums have theirs: see Icons, above.')));
}

// ---------------------------------------------------------------- the preview

/// Every token of a mode, as variables the preview reads.
function previewVars(mode) {
  const all = {};
  const kit = (S.design && S.design.kit) || {};
  // As the stylesheet has it: dark mode is light mode with the dark tokens over it.
  for (const m of mode === 'dark' ? ['theme', 'light', 'dark'] : ['theme', mode]) {
    for (const name of Object.keys(kit[m] || {})) all[name] = valueOf(m, name);
    for (const name of Object.keys(draftTokens()[m] || {})) all[name] = valueOf(m, name);
  }
  const vars = Object.entries(all).filter(([, v]) => v != null).map(([n, v]) => `--t-${n}:${cssColour(v)}`);
  vars.push('--d:' + densityNow());
  return vars.join(';');
}

function paintPreviews() {
  for (const pane of root.querySelectorAll('.dz-preview, .dz-tab')) pane.setAttribute('style', previewVars(pane.dataset.mode));
}

/// Sample rows for the first page, from its model's fields.
function sampleRows(model) {
  // The design preview shows short values: long text, pairs and files are left to the pages.
  const fields = storedFields(model).filter((f) => !['longtext', 'richtext', 'keyvalue', 'file', 'image'].includes(f.type)).slice(0, 3);
  const names = ['Ada Lovelace', 'Grace Hopper', 'Alan Turing'];
  const sample = (f, i) => {
    switch (f.type) {
      case 'integer': return String([12, 7, 31][i]);
      case 'decimal': case 'money': return ['42.50', '18.00', '120.75'][i];
      case 'boolean': return { badge: i % 2 ? 'No' : 'Yes' };
      case 'enum': { const v = (f.values || ['draft'])[i % Math.max(1, (f.values || []).length)]; return { badge: v, slot: model + '.' + f.name + '=' + v }; }
      case 'date': return ['2026-03-14', '2026-03-12', '2026-02-28'][i];
      case 'datetime': return ['2026-03-14 09:30', '2026-03-12 16:05', '2026-02-28 11:00'][i];
      case 'email': return ['ada@example.com', 'grace@example.com', 'alan@example.com'][i];
      case 'belongs_to': return names[i];
      case 'tags': return { badge: (f.values && f.values.length ? f.values : ['new', 'sale', 'gift'])[i % 3] || 'new' };
      default: return [names[i], 'Second ' + f.name, 'Third ' + f.name][i];
    }
  };
  return { fields, rows: [0, 1, 2].map((i) => fields.map((f) => sample(f, i))) };
}

function Preview(mode) {
  const ui = uiState();
  const screens = ui ? ui.screens : models().map((m) => ({ model: m.entry.name, title: title(plural(lower(m.entry.name))), path: '' }));
  const first = screens[0] || { model: '', title: 'Records' };
  const { fields, rows } = first.model ? sampleRows(first.model) : { fields: [], rows: [] };
  const cols = fields.length ? fields.map((f) => f.name.replace(/_/g, ' ').replace(/^./, (c) => c.toUpperCase())) : ['Name', 'Status', 'Total'];
  const body = fields.length ? rows : [['Ada Lovelace', { badge: 'paid' }, '42.50'], ['Grace Hopper', { badge: 'draft' }, '18.00'], ['Alan Turing', { badge: 'paid' }, '120.75']];
  const one = first.title.replace(/s$/, '').toLowerCase();
  const editing = S.design.mode === mode;
  const pick = () => { S.design.mode = mode; sessionStorage.setItem('highlevel-design-mode', mode); render(); };
  const unused = mode === 'dark' && !shellLook().dark;
  return h('section', { class: 'dz-pane' + (editing ? ' on' : '') + (unused ? ' unused' : ''), onclick: (e) => { if (!editing && !e.target.closest('input')) pick(); } },
    h('header', { class: 'dz-pane-head' }, h('span', {}, mode === 'light' ? t('Light') : t('Dark')), editing && h('span', { class: 'tag' }, t('editing')),
      unused && h('span', { class: 'dz-pane-note' }, t('Not used: the app has no dark mode.'))),
    h('div', { class: 'dz-preview dz-' + mode, 'data-mode': mode, style: previewVars(mode) }, AppShell({
      scope: mode, mode, crumb: first.title, current: first.model ? first.model + '.list' : '',
      onlook: () => { if (shellLook().dark) { S.design.mode = mode === 'light' ? 'dark' : 'light'; sessionStorage.setItem('highlevel-design-mode', S.design.mode); render(); } },
      main: h('div', { class: 'p-main' },
        h('div', { class: 'p-head' }, h('h4', {}, PageIcon(first.model && slotIcon(first.model)), first.title),
          h('span', { class: 'p-btn primary' }, actionIcon('create') ? [PageIcon(actionIcon('create')), 'New ' + one] : '+ New ' + one)),
        h('div', { class: 'p-tools' }, h('span', { class: 'p-input' }, 'Search…'), h('span', { class: 'p-input focus' }, 'Any status ▾'), h('span', { class: 'p-btn outline' }, 'Filter')),
        h('div', { class: 'p-card p-table', style: '--cols:' + cols.length },
          h('div', { class: 'p-tr p-th' }, cols.map((c) => h('span', {}, c)), h('span', {})),
          body.map((r, i) => h('div', { class: 'p-tr' + (i === 1 ? ' hover' : '') }, r.map((cell) => h('span', {}, cell && cell.badge ? h('em', { class: 'p-badge' + (i === 1 ? ' quiet' : '') }, PageIcon(cell.slot && slotIcon(cell.slot)), cell.badge) : cell)), h('span', { class: 'p-more' }, '•••')))),
        h('div', { class: 'p-pager' }, h('span', { class: 'p-muted' }, 'Page 1 of 4'), h('span', { class: 'p-btn outline' }, 'Previous'), h('span', { class: 'p-btn outline' }, 'Next')),
        h('div', { class: 'p-split' },
          h('div', { class: 'p-card p-dialog' },
            h('b', {}, 'Save ' + one),
            h('span', { class: 'p-muted' }, 'The changes are kept with the record.'),
            h('span', { class: 'p-input' }, 'A value'),
            h('div', { class: 'p-row' }, h('span', { class: 'p-btn destructive' }, 'Delete'), h('span', { class: 'p-grow' }), h('span', { class: 'p-btn secondary' }, 'Cancel'), h('span', { class: 'p-btn primary' }, 'Save'))),
          h('div', { class: 'p-card p-chart' },
            h('b', {}, 'This week'),
            h('div', { class: 'p-bars' }, [62, 88, 45, 72, 54].map((v, i) => h('i', { style: `height:${v}%;background:var(--t-chart-${i + 1})` })))))) })));
}


// ---------------------------------------------------------------- import and export

DRAWERS['design-import'] = (d) => {
  d.text = d.text || '';
  d.merge = !!d.merge;
  let read = null;
  let problem = null;
  const parse = () => {
    try { read = readTheme(d.text); problem = null; } catch (e) { read = null; problem = e.message; }
  };
  return {
    over: t('Design'),
    title: t('Import a shadcn theme'),
    body: [
      para(t('Paste a theme made for shadcn, as tweakcn or ui.shadcn.com/themes give it: a registry item (registry:theme), its cssVars, or the CSS with :root and .dark. It goes into the draft, to be seen before it is saved; what says the same as the kit is left out.')),
      h('textarea', { class: 'mono dz-paste', rows: 14, spellcheck: 'false', placeholder: '{ "name": "…", "type": "registry:theme", "cssVars": { "light": { … }, "dark": { … } } }', oninput: (e) => { d.text = e.target.value; } }, d.text),
      check(t('Keep the tokens there are, and lay the theme’s over them'), d.merge, (v) => { d.merge = v; }),
    ],
    foot: [
      button(t('Cancel'), closeDrawer),
      button(t('Import into the draft'), () => {
        parse();
        if (!read) return showError([{ text: problem }]);
        if (!uiState()) return showError([{ text: t('Turn the pages on first: the theme is kept with them.') }]);
        const base = d.merge ? draftTokens() : emptyTokens();
        for (const mode of MODES) Object.assign(base[mode], read.tokens[mode]);
        S.design.draft.tokens = { ...emptyTokens(), ...trimmed(base) };
        const count = MODES.reduce((n, m) => n + Object.keys(S.design.draft.tokens[m]).length, 0);
        closeDrawer();
        toast(read.name ? t.n(count, 'Imported “{name}”: {n} token differ from the kit. Save to keep it.', 'Imported “{name}”: {n} tokens differ from the kit. Save to keep them.', { name: String(read.name) }) : t.n(count, 'Imported the theme: {n} token differ from the kit. Save to keep it.', 'Imported the theme: {n} tokens differ from the kit. Save to keep them.'));
      }, 'primary'),
    ],
  };
};

DRAWERS['design-export'] = (d) => {
  if (!d.loaded) {
    d.loaded = true;
    tool('ui_export').then((result) => { d.item = result.ok ? result.data : null; d.error = result.ok ? null : result.text; redrawDrawer(); });
  }
  const text = d.item ? JSON.stringify(d.item, null, 2) : '';
  return {
    over: t('Design'),
    title: t('Export as a registry item'),
    body: [
      para(t('The tokens as a shadcn registry item, whole: every token the pages use, so it looks the same in a project with other defaults. Serve it as JSON and add it to another project with npx shadcn add <url>.')),
      designDirty() && h('p', { class: 'notice' }, t('This is the theme as saved. Save the draft to include its changes.')),
      d.error ? h('p', { class: 'refused' }, d.error) : text ? h('pre', { class: 'mono dz-export' }, text) : h('p', { class: 'muted' }, t('Reading…')),
    ],
    foot: [
      button(t('Close'), closeDrawer),
      text && button(t('Copy'), () => { navigator.clipboard.writeText(text).then(() => toast(t('Copied.')), () => toast(t('The browser did not let the page copy: select the text instead.'), 'bad')); }, 'primary'),
    ],
  };
};
