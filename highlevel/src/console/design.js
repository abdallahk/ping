// The Highlevel console: the design of the app's own pages. The pages are
// drawn on top of the shadcn Laravel starter kit; their look is the kit's
// design tokens, with the app's laid over them. Tokens are edited here as a
// draft, seen at once in light and dark, and saved to highlevel/ui.json.
// A theme made for shadcn comes in as it is (a registry item, its cssVars, or
// the CSS that tweakcn and ui.shadcn.com/themes give) and goes out as one.
'use strict';

VIEWS.push(['design', 'Design']);
if (sessionStorage.getItem('highlevel-view') === 'design') S.view = 'design';

const MODES = ['theme', 'light', 'dark'];

/// The tokens as the screens use them, in groups a person thinks in.
const TOKEN_GROUPS = [
  { key: 'brand', label: 'Brand', about: 'The colour of buttons, links and what is chosen, and the text on it.', names: ['primary', 'primary-foreground', 'ring'] },
  { key: 'surfaces', label: 'Surfaces', about: 'The page, and the cards and menus on it.', names: ['background', 'foreground', 'card', 'card-foreground', 'popover', 'popover-foreground'] },
  { key: 'quiet', label: 'Quiet colours', about: 'Secondary buttons, hovered rows, hints and labels.', names: ['secondary', 'secondary-foreground', 'muted', 'muted-foreground', 'accent', 'accent-foreground'] },
  { key: 'lines', label: 'Lines and danger', about: 'Borders, the edges of inputs, and what deletes.', names: ['border', 'input', 'destructive', 'destructive-foreground'] },
  { key: 'sidebar', label: 'Sidebar', about: 'The navigation beside every page.', names: ['sidebar', 'sidebar-foreground', 'sidebar-primary', 'sidebar-primary-foreground', 'sidebar-accent', 'sidebar-accent-foreground', 'sidebar-border', 'sidebar-ring'] },
  { key: 'charts', label: 'Charts', about: 'The series of a chart, in order.', names: ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5'] },
];

/// Tailwind's palette, at the shades shadcn's own themes use: the darker in
/// light mode, the lighter in dark mode.
const PRESETS = [
  { name: 'Neutral', light: null, dark: null },
  { name: 'Blue', light: 'oklch(0.546 0.245 262.881)', dark: 'oklch(0.707 0.165 254.624)' },
  { name: 'Green', light: 'oklch(0.627 0.194 149.214)', dark: 'oklch(0.792 0.209 151.711)' },
  { name: 'Rose', light: 'oklch(0.586 0.253 17.585)', dark: 'oklch(0.712 0.194 13.428)' },
  { name: 'Orange', light: 'oklch(0.646 0.222 41.116)', dark: 'oklch(0.75 0.183 55.934)' },
  { name: 'Violet', light: 'oklch(0.541 0.281 293.009)', dark: 'oklch(0.702 0.183 293.541)' },
];
const BRAND_TOKENS = ['primary', 'ring', 'sidebar-primary'];
const RADII = ['0rem', '0.3rem', '0.5rem', '0.625rem', '0.75rem', '1rem'];
const FONTS = [
  ['Kit', null],
  ['System', 'ui-sans-serif, system-ui, sans-serif'],
  ['Serif', 'ui-serif, Georgia, Cambria, "Times New Roman", serif'],
  ['Mono', 'ui-monospace, SFMono-Regular, Menlo, monospace'],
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
    kit: e.kit || 'react', api: e.api || '', prefix: e.prefix || '', tokens: { ...emptyTokens(), ...copy(e.tokens || {}) }, icons: copy(e.icons || {}),
    nav: { ...SHELL_NAV, ...copy(e.nav || {}) }, appearance: { ...SHELL_LOOK, ...copy(e.appearance || {}) },
  };
}

const draftKey = (d) => JSON.stringify([d.kit, d.api, d.prefix.replace(/^\/+|\/+$/g, ''), tokensKey(d.tokens), sorted(d.icons),
  sorted(shellWritten(d.nav, SHELL_NAV)), sorted(shellWritten(lookFixed(d.appearance), SHELL_LOOK))]);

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
  if (name === 'radius') return 'light';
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
  const t = text.trim();
  if (!t) throw new Error('Paste a theme first.');
  if (t.startsWith('{')) {
    let value;
    try { value = JSON.parse(t); } catch (e) { throw new Error('That is not JSON that can be read: ' + e.message); }
    const vars = value.cssVars || value;
    if (!vars || typeof vars !== 'object' || !['theme', 'light', 'dark'].some((m) => vars[m])) {
      throw new Error('A theme is a shadcn registry item with cssVars, or the cssVars themselves: { "light": { … }, "dark": { … } }.');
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
  for (const [, selector, body] of t.matchAll(block)) {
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
  if (!found) throw new Error('No tokens were found: paste a registry item, its cssVars, or CSS with :root and .dark blocks.');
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
  const icons = Object.fromEntries(Object.entries(d.icons).filter(([, v]) => v && v.trim()).map(([k, v]) => [k, v.trim()]));
  if (Object.keys(icons).length) entry.icons = icons;
  // Whatever else the entry says is kept as it is.
  for (const [key, value] of Object.entries(ref.entry)) if (!(key in entry) && !['kit', 'api', 'prefix', 'tokens', 'icons', 'nav', 'appearance'].includes(key)) entry[key] = value;
  await saveEntries([[ref, entry]], () => {
    S.design.draft = stored();
    S.design.saved = draftKey(S.design.draft);
    toast(S.state.app ? 'Saved. The running app takes the new look at the next build.' : 'Saved to highlevel/ui.json. Apply to write it into the app: the stylesheet, the navigation and the modes.');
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
    toast(designDirty() ? 'The pages are on. Save the tokens you tried, then review and apply.' : 'The pages are on. Review and apply to write them.');
  });
}

// ---------------------------------------------------------------- the rail

function DesignRail() {
  syncDesign();
  const ui = uiState();
  const go = (key) => (e) => { e.preventDefault(); designGo(key); };
  return h('nav', { class: 'rail rail-design' },
    h('div', { class: 'rail-head' }, 'The app'),
    h('a', { class: 'rail-link', href: '#dz-nav', onclick: go('nav') }, 'Navigation', h('span', { class: 'sub' }, shellNav().layout === 'header' ? 'Across the top' : 'Down the side')),
    h('a', { class: 'rail-link', href: '#dz-look', onclick: go('look') }, 'Light and dark', h('span', { class: 'sub' }, shellLook().dark ? 'Both' : 'Light only')),
    h('div', { class: 'rail-head' }, 'Tokens'),
    [['presets', 'Presets'], ...TOKEN_GROUPS.map((g) => [g.key, g.label]), ['shape', 'Shape and type'], ['more', 'Other tokens']]
      .map(([key, label]) => h('a', { class: 'rail-link', href: '#dz-' + key, onclick: (e) => { e.preventDefault(); designGo(key); } }, label)),
    h('div', { class: 'rail-head' }, 'Pages'),
    ui
      ? (ui.screens.length
        ? ui.screens.map((s) => h('a', { class: 'rail-link', href: '#dz-pages', onclick: (e) => { e.preventDefault(); designGo('pages'); } }, s.title, h('span', { class: 'sub mono' }, pagePath(s))))
        : h('p', { class: 'rail-note muted' }, 'No model is in the API yet.'))
      : h('p', { class: 'rail-note muted' }, 'Not on yet.'),
    h('div', { class: 'rail-foot' },
      h('button', { class: 'rail-link', onclick: () => openPanel('design-import') }, 'Import a shadcn theme'),
      ui && h('button', { class: 'rail-link', onclick: () => openPanel('design-export') }, 'Export as a registry item'),
      h('button', { class: 'rail-link', onclick: () => switchView('board') }, 'Storyboard')));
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
  return h('main', { class: 'design', 'data-view': 'design' },
    h('header', { class: 'dz-top' },
      h('div', {},
        h('h1', {}, 'Design'),
        h('p', { class: 'muted' }, 'The app’s own pages sit on the shadcn Laravel starter kit, and look as its design tokens say. Change a token and see it at once, in light and dark; what you leave alone stays the kit’s.')),
      ui && h('div', { class: 'dz-actions' },
        d.changedUnder && h('span', { class: 'pill warn', title: 'Something else changed highlevel/ui.json while this draft was open. Saving puts the draft in its place.' }, 'Changed on disk'),
        dirty ? h('span', { class: 'pill quiet' }, 'Not saved') : h('span', { class: 'pill ok' }, 'Saved'),
        button('Discard', discardDesign, '', { disabled: !dirty }),
        button('Save', saveDesign, 'primary', { disabled: !dirty }))),
    ui ? null : TurnOn(),
    h('div', { class: 'dz-split' },
      h('div', { class: 'dz-editor' },
        NavSettings(),
        LookSettings(),
        ModeSwitch(),
        Presets(),
        TOKEN_GROUPS.map(TokenGroup),
        ShapeAndType(),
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
    h('h2', {}, 'Turn on the pages'),
    h('p', {}, 'Highlevel draws a list, a form to create and a record page for each model of an API, with its endpoints as buttons, as Inertia and React pages in the shadcn Laravel starter kit. They use the API’s requests, resources and policies, and sit in the kit’s sidebar beside its own pages.'),
    h('p', { class: 'muted' }, 'The app is made from the kit: ', code('laravel new my-app --react'), ', then ', code('npx shadcn add shadcn/laravel-starter-kits/php-react'), '. Until then the tokens can be tried here, on the kit’s own look.'),
    apis.length
      ? h('div', { class: 'dz-turn-on-form' },
        field('API', select(spec.api, apis, (v) => { spec.api = v; })),
        field('Served under', input(spec.prefix, (v) => { spec.prefix = v; }, { placeholder: 'nothing, or admin' }), 'A path in front of every page, if any.'),
        button('Turn on the pages', () => turnOnPages(spec), 'primary'))
      : h('p', { class: 'notice quiet' }, 'The pages are drawn from an API. Add one first, with a model in it.'));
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
  return section('nav', 'Navigation', 'Where the app’s pages are listed: the kit’s sidebar or its header, with the kit’s own links beside them.',
    h('div', { class: 'dz-layouts', role: 'radiogroup', 'aria-label': 'Navigation' },
      tile('sidebar', 'Sidebar', 'Down the side'),
      tile('header', 'Header', 'Across the top')),
    h('div', { class: 'dz-options' },
      side && option('Sidebar', 'Inset sets the page on the sidebar’s colour.',
        Choice(nav.variant, [['inset', 'Inset'], ['sidebar', 'Edge to edge'], ['floating', 'Floating']], (v) => setShell('nav', 'variant', v), 'Sidebar')),
      side && option('Closing it', nav.collapsible === 'none' ? 'It stays open: there is no button to close it.' : 'The button by the page’s title closes it. Try it in the preview.',
        Choice(nav.collapsible, [['icon', 'To its icons'], ['offcanvas', 'Out of sight'], ['none', 'Stays open']], (v) => setShell('nav', 'collapsible', v), 'Closing it')),
      option('Grouped by domain', nav.groups
        ? (side ? 'A heading over each domain’s pages.' : 'A menu for each domain, and a link for a domain of one page.')
        : 'Every page a link of its own, in one list.',
      Switch(nav.groups, (v) => setShell('nav', 'groups', v), 'Grouped by domain'))));
}

function LookSettings() {
  const look = shellLook();
  const where = shellNav().layout === 'header' ? 'among the header’s buttons' : 'at the foot of the sidebar';
  const noDark = look.dark ? null : 'The app has no dark mode.';
  return section('look', 'Light and dark', 'Which modes the app has, which it opens in, and where its people choose.',
    h('div', { class: 'dz-options' },
      option('Dark mode', look.dark ? 'Pages follow the mode chosen, or the computer’s.' : 'Every page is light, whatever the computer says.',
        Switch(look.dark, (v) => setShell('appearance', 'dark', v), 'Dark mode')),
      option('Opens in', look.dark
        ? (look.default === 'system' ? 'The computer’s mode, until someone picks one.' : 'This mode, until someone picks another.')
        : 'Light: there is nothing else.',
      Choice(look.dark ? look.default : 'light', [['system', 'System', noDark], ['light', 'Light'], ['dark', 'Dark', noDark]], (v) => setShell('appearance', 'default', v), 'Opens in')),
      option('A switch in the navigation', !look.dark ? 'With one mode there is nothing to switch.'
        : look.toggle ? 'Light, dark or system, ' + where + '. Settings has it too.' : 'Only in Settings, under Appearance.',
      Switch(look.toggle && look.dark, (v) => setShell('appearance', 'toggle', v), 'A switch in the navigation', null, false, noDark))));
}

function ModeSwitch() {
  return h('div', { class: 'dz-mode' },
    h('span', { class: 'muted' }, 'Editing'),
    h('div', { class: 'seg' }, [['light', 'Light'], ['dark', 'Dark']].map(([mode, label]) =>
      h('button', { class: S.design.mode === mode ? 'on' : '', onclick: () => { S.design.mode = mode; sessionStorage.setItem('highlevel-design-mode', mode); render(); } }, label))),
    h('span', { class: 'hint' }, S.design.mode === 'light' ? 'A light token leaves dark mode as it is.'
      : shellLook().dark ? 'A dark token leaves light mode as it is.' : 'The app has no dark mode: dark tokens are kept, and no page uses them.'));
}

function section(key, label, about, ...body) {
  return h('section', { class: 'dz-group', id: 'dz-' + key },
    h('header', {}, h('h2', {}, label), about && h('p', { class: 'muted' }, about)),
    ...body);
}

function Presets() {
  const current = (mode) => valueOf(mode, 'primary');
  const chosen = PRESETS.find((p) => (p.light ? same(current('light'), p.light) && same(current('dark'), p.dark) : !isSet('light', 'primary') && !isSet('dark', 'primary')));
  return section('presets', 'Presets', 'A brand colour for buttons, focus rings and the sidebar, in both modes. Fine-tune it below.',
    h('div', { class: 'dz-presets' }, PRESETS.map((p) => h('button', {
      type: 'button',
      class: 'dz-preset' + (p === chosen ? ' on' : ''),
      title: p.light ? `${p.light} in light, ${p.dark} in dark` : 'The kit’s own black and white',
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
      ? h('label', { class: 'dz-swatch', title: 'Pick a colour' },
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
    ? h('button', { class: 'dz-reset', type: 'button', title: 'Back to the kit’s: ' + (kit === undefined ? 'none' : kit), onclick: () => { setToken(mode, name, null); render(); } }, kit === undefined ? 'Remove' : 'Kit')
    : h('span', { class: 'dz-reset quiet' }, 'kit');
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
  if (pill) { pill.className = 'pill ' + (dirty ? 'quiet' : 'ok'); pill.textContent = dirty ? 'Not saved' : 'Saved'; }
}

function ShapeAndType() {
  const radius = valueOf('light', 'radius') || '0.625rem';
  const font = valueOf('theme', 'font-sans');
  return section('shape', 'Shape and type', 'How round the corners are, and the type the pages are set in. Both hold in light and dark.',
    h('div', { class: 'dz-chips' }, h('span', { class: 'muted' }, 'Corners'),
      RADII.map((r) => h('button', { type: 'button', class: 'dz-chip' + (same(radius, r) ? ' on' : ''), onclick: () => { setToken('light', 'radius', r); render(); } },
        h('i', { class: 'dz-corner', style: `border-top-left-radius:calc(${r} * 1.6)` }), r.replace(/rem$/, '')))),
    h('div', { class: 'dz-rows' }, TokenRow('light', 'radius')),
    h('div', { class: 'dz-chips' }, h('span', { class: 'muted' }, 'Type'),
      FONTS.map(([label, value]) => h('button', { type: 'button', class: 'dz-chip' + ((value ? same(font, value) : !isSet('theme', 'font-sans')) ? ' on' : ''), style: `font-family:${value || kitOf('theme', 'font-sans')}`, onclick: () => { setToken('theme', 'font-sans', value); render(); } }, label))),
    h('div', { class: 'dz-rows' }, ['font-sans', 'font-serif', 'font-mono'].map((n) => TokenRow('theme', n))),
    h('p', { class: 'hint' }, 'A font the kit does not load, such as Inter, is loaded by the app: add it to resources/views/app.blade.php.'));
}

function OtherTokens() {
  const known = new Set([...TOKEN_GROUPS.flatMap((g) => g.names), 'radius', 'font-sans', 'font-serif', 'font-mono']);
  const rows = [];
  for (const mode of MODES) {
    for (const name of Object.keys(draftTokens()[mode] || {})) {
      if (!known.has(name) && (mode === 'theme' || mode === S.design.mode)) rows.push(TokenRow(mode, name, h('span', { class: 'tag' }, mode === 'theme' ? 'both' : mode)));
    }
  }
  const add = S.design.adding || (S.design.adding = { name: '', value: '', both: false });
  return section('more', 'Other tokens', 'A token of your own, for a class of your own: `font-heading` gives Tailwind `font-heading`.',
    rows.length ? h('div', { class: 'dz-rows' }, rows) : null,
    h('div', { class: 'dz-add' },
      input(add.name, (v) => { add.name = v.replace(/^--/, '').trim(); }, { placeholder: 'name, such as font-heading', class: 'mono' }),
      input(add.value, (v) => { add.value = v; }, { placeholder: 'value', class: 'mono' }),
      check('In both modes', add.both, (v) => { add.both = v; }),
      button('Add', () => {
        if (!/^[a-z][a-z0-9-]*$/.test(add.name)) return toast('A token’s name is lowercase letters, digits and dashes, such as font-heading.', 'bad');
        if (!add.value.trim()) return toast('Give the token a value.', 'bad');
        setToken(add.both ? 'theme' : S.design.mode, add.name, add.value.trim());
        S.design.adding = null;
        render();
      })));
}

function PagesSettings() {
  const d = S.design.draft;
  const ui = uiState();
  const apis = (appEntry().apis || []).map((a) => a.version);
  return section('pages', 'Pages', 'Where the pages are and what they are drawn from. Each model of the API has a list, a form to create one and a record page, as its policy allows.',
    h('div', { class: 'dz-settings' },
      field('Kit', select(d.kit, [['react', 'React (php-react)'], ['vue', 'Vue: planned'], ['svelte', 'Svelte: planned']], (v) => { d.kit = v; render(); })),
      field('API', select(d.api || apis[0] || '', apis, (v) => { d.api = v; render(); })),
      field('Served under', input(d.prefix, (v) => { d.prefix = v; refreshSaved(); }, { placeholder: 'nothing, or admin', onchange: () => render() }), 'A path in front of every page.')),
    h('table', { class: 'dz-pages' },
      h('thead', {}, h('tr', {}, h('th', {}, 'Model'), h('th', {}, 'Path'), h('th', {}, 'Pages'), h('th', {}, 'Buttons'), h('th', {}, 'Sidebar icon'))),
      h('tbody', {}, ui.screens.map((s) => h('tr', {},
        h('td', {}, s.title, h('span', { class: 'sub mono' }, s.model)),
        h('td', { class: 'mono' }, pagePath(s)),
        h('td', {}, s.pages.map((p) => tag(p))),
        h('td', {}, s.endpoints.length ? s.endpoints.map((e) => tag(e.label + (e.on === 'collection' ? ' (list)' : ''))) : h('span', { class: 'muted' }, 'none')),
        h('td', {}, input(d.icons[s.model] || '', (v) => { d.icons[s.model] = v; refreshSaved(); }, { placeholder: s.icon, class: 'mono dz-icon', title: 'A lucide-react icon, such as Receipt' })))))),
    h('p', { class: 'hint' }, 'Icons are lucide-react names, as on lucide.dev: Receipt, Users, Package.'));
}

// ---------------------------------------------------------------- the preview

/// Every token of a mode, as variables the preview reads.
function previewVars(mode) {
  const all = {};
  const kit = (S.design && S.design.kit) || {};
  for (const m of ['theme', mode]) {
    for (const name of Object.keys(kit[m] || {})) all[name] = valueOf(m, name);
    for (const name of Object.keys(draftTokens()[m] || {})) all[name] = valueOf(m, name);
  }
  if (all.radius === undefined) all.radius = valueOf('light', 'radius');
  return Object.entries(all).filter(([, v]) => v != null).map(([n, v]) => `--t-${n}:${cssColour(v)}`).join(';');
}

function paintPreviews() {
  for (const pane of root.querySelectorAll('.dz-preview')) pane.setAttribute('style', previewVars(pane.dataset.mode));
}

/// Sample rows for the first page, from its model's fields.
function sampleRows(model) {
  const fields = storedFields(model).filter((f) => f.type !== 'longtext').slice(0, 3);
  const names = ['Ada Lovelace', 'Grace Hopper', 'Alan Turing'];
  const sample = (f, i) => {
    switch (f.type) {
      case 'integer': return String([12, 7, 31][i]);
      case 'decimal': case 'money': return ['42.50', '18.00', '120.75'][i];
      case 'boolean': return { badge: i % 2 ? 'No' : 'Yes' };
      case 'enum': return { badge: (f.values || ['draft'])[i % Math.max(1, (f.values || []).length)] };
      case 'date': return ['2026-03-14', '2026-03-12', '2026-02-28'][i];
      case 'datetime': return ['2026-03-14 09:30', '2026-03-12 16:05', '2026-02-28 11:00'][i];
      case 'email': return ['ada@example.com', 'grace@example.com', 'alan@example.com'][i];
      case 'belongs_to': return names[i];
      default: return [names[i], 'Second ' + f.name, 'Third ' + f.name][i];
    }
  };
  return { fields, rows: [0, 1, 2].map((i) => fields.map((f) => sample(f, i))) };
}

function Preview(mode) {
  const ui = uiState();
  const screens = ui ? ui.screens : models().map((m) => ({ model: m.entry.name, title: title(m.entry.name) + 's', path: '' }));
  const first = screens[0] || { model: '', title: 'Records' };
  const { fields, rows } = first.model ? sampleRows(first.model) : { fields: [], rows: [] };
  const cols = fields.length ? fields.map((f) => f.name.replace(/_/g, ' ').replace(/^./, (c) => c.toUpperCase())) : ['Name', 'Status', 'Total'];
  const body = fields.length ? rows : [['Ada Lovelace', { badge: 'paid' }, '42.50'], ['Grace Hopper', { badge: 'draft' }, '18.00'], ['Alan Turing', { badge: 'paid' }, '120.75']];
  const one = first.title.replace(/s$/, '').toLowerCase();
  const editing = S.design.mode === mode;
  const pick = () => { S.design.mode = mode; sessionStorage.setItem('highlevel-design-mode', mode); render(); };
  const unused = mode === 'dark' && !shellLook().dark;
  return h('section', { class: 'dz-pane' + (editing ? ' on' : '') + (unused ? ' unused' : ''), onclick: (e) => { if (!editing && !e.target.closest('input')) pick(); } },
    h('header', { class: 'dz-pane-head' }, h('span', {}, mode === 'light' ? 'Light' : 'Dark'), editing && h('span', { class: 'tag' }, 'editing'),
      unused && h('span', { class: 'dz-pane-note' }, 'Not used: the app has no dark mode.')),
    h('div', { class: 'dz-preview dz-' + mode, 'data-mode': mode, style: previewVars(mode) }, AppShell({
      scope: mode, mode, crumb: first.title, current: first.model ? first.model + '.list' : '',
      onlook: () => { if (shellLook().dark) { S.design.mode = mode === 'light' ? 'dark' : 'light'; sessionStorage.setItem('highlevel-design-mode', S.design.mode); render(); } },
      main: h('div', { class: 'p-main' },
        h('div', { class: 'p-head' }, h('h4', {}, first.title), h('span', { class: 'p-btn primary' }, '+ New ' + one)),
        h('div', { class: 'p-tools' }, h('span', { class: 'p-input' }, 'Search…'), h('span', { class: 'p-input focus' }, 'Any status ▾'), h('span', { class: 'p-btn outline' }, 'Filter')),
        h('div', { class: 'p-card p-table', style: '--cols:' + cols.length },
          h('div', { class: 'p-tr p-th' }, cols.map((c) => h('span', {}, c)), h('span', {})),
          body.map((r, i) => h('div', { class: 'p-tr' + (i === 1 ? ' hover' : '') }, r.map((cell) => h('span', {}, cell && cell.badge ? h('em', { class: 'p-badge' + (i === 1 ? ' quiet' : '') }, cell.badge) : cell)), h('span', { class: 'p-more' }, '•••')))),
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
    over: 'Design',
    title: 'Import a shadcn theme',
    body: [
      para('Paste a theme made for shadcn, as tweakcn or ui.shadcn.com/themes give it: a registry item (registry:theme), its cssVars, or the CSS with :root and .dark. It goes into the draft, to be seen before it is saved; what says the same as the kit is left out.'),
      h('textarea', { class: 'mono dz-paste', rows: 14, spellcheck: 'false', placeholder: '{ "name": "…", "type": "registry:theme", "cssVars": { "light": { … }, "dark": { … } } }', oninput: (e) => { d.text = e.target.value; } }, d.text),
      check('Keep the tokens there are, and lay the theme’s over them', d.merge, (v) => { d.merge = v; }),
    ],
    foot: [
      button('Cancel', closeDrawer),
      button('Import into the draft', () => {
        parse();
        if (!read) return showError([{ text: problem }]);
        if (!uiState()) return showError([{ text: 'Turn the pages on first: the theme is kept with them.' }]);
        const base = d.merge ? draftTokens() : emptyTokens();
        for (const mode of MODES) Object.assign(base[mode], read.tokens[mode]);
        S.design.draft.tokens = { ...emptyTokens(), ...trimmed(base) };
        const count = MODES.reduce((n, m) => n + Object.keys(S.design.draft.tokens[m]).length, 0);
        closeDrawer();
        toast(`Imported ${read.name ? '“' + read.name + '”' : 'the theme'}: ${count} token${count === 1 ? '' : 's'} differ from the kit. Save to keep ${count === 1 ? 'it' : 'them'}.`);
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
    over: 'Design',
    title: 'Export as a registry item',
    body: [
      para('The tokens as a shadcn registry item, whole: every token the pages use, so it looks the same in a project with other defaults. Serve it as JSON and add it to another project with npx shadcn add <url>.'),
      designDirty() && h('p', { class: 'notice' }, 'This is the theme as saved. Save the draft to include its changes.'),
      d.error ? h('p', { class: 'refused' }, d.error) : text ? h('pre', { class: 'mono dz-export' }, text) : h('p', { class: 'muted' }, 'Reading…'),
    ],
    foot: [
      button('Close', closeDrawer),
      text && button('Copy', () => { navigator.clipboard.writeText(text).then(() => toast('Copied.'), () => toast('The browser did not let the page copy: select the text instead.', 'bad')); }, 'primary'),
    ],
  };
};
