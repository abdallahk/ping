// Modules: prebuilt, tested parts of an app, from the console. A feature is
// a part of an app of its own, such as teams: its models, their API and
// pages, and the work on them. An integration speaks to a service, such as
// Stripe or Slack.
//
// The catalogue, features first and then integrations, each by category,
// with what the project has added; a page for each module with what it adds,
// the settings it reads from .env and where each is found, and Add, Update
// and Remove. A setting is typed in
// here and written to .env alone: the page never reads a value back, only
// whether one is there. Each change is the same operation `highlevel add
// module` and `remove module` make, so a terminal and an agent see the same.

const MODULE_ICONS = {
  Accounts: 'Users',
  Operations: 'SlidersHorizontal',
  Billing: 'Receipt',
  Content: 'MessagesSquare',
  Support: 'LifeBuoy',
  Scheduling: 'CalendarClock',
  Social: 'Heart',
  Payments: 'CreditCard',
  Messaging: 'MessageSquare',
  Marketing: 'Megaphone',
  AI: 'Sparkles',
  Developer: 'Code',
  Productivity: 'NotebookPen',
  Security: 'ShieldCheck',
  Data: 'Database',
  Location: 'MapPin',
  Analytics: 'Activity',
  Finance: 'Coins',
  Records: 'ScrollText',
};

/// The section's state, a project's own: another project starts afresh.
function modState() {
  if (!S.mods || S.mods.folder !== (S.folder || '')) {
    S.mods = { folder: S.folder || '', list: null, asking: false, problem: null, filter: '', category: 'all', typed: {}, saving: null };
  }
  return S.mods;
}

const modOn = () => S.state && S.route.section === 'modules';
const modDraw = () => { if (modOn()) render(); };

async function modLoad() {
  const m = modState();
  if (m.asking) return;
  m.asking = true;
  let r;
  try { r = await tool('modules', {}); } catch (e) { r = { ok: false, text: 'The console is not answering.' }; }
  m.asking = false;
  if (modState() !== m) return;
  if (r.ok && r.data && r.data.modules) { m.list = r.data.modules; m.problem = null; } else m.problem = r.text || 'The catalogue could not be read.';
  modDraw();
}

const modAdded = (mod) => !!(mod.project && mod.project.added);
const modFeature = (mod) => mod.type === 'feature';
const modOfKind = (mod, kind) => (kind === 'feature') === modFeature(mod);
const modEntries = (mod, kind) => (mod.entries || []).filter((e) => e.kind === kind);
const modAnd = (names) => (names.length > 1 ? names.slice(0, -1).join(', ') + ' and ' + names[names.length - 1] : names.join(''));
const modCount = (n, one, many) => n + ' ' + (n === 1 ? one : many);
/// A module's category as the rail keeps it: a feature's and an integration's
/// may share a name.
const modKey = (mod) => (modFeature(mod) ? 'feature:' : 'integration:') + mod.category;
/// Whether a module is among those the rail picked.
function modPicked(mod, picked) {
  if (picked === 'all') return true;
  if (picked === 'added') return modAdded(mod);
  if (picked === 'feature' || picked === 'integration') return modOfKind(mod, picked);
  return modKey(mod) === picked;
}
const modFind = (name) => (modState().list || []).find((mod) => mod.name === name);
const modCategories = (list, kind) => [...new Set(list.filter((mod) => modOfKind(mod, kind)).map((mod) => mod.category))].sort();
const modCoded = (text) => String(text || '').split(/(`[^`]+`)/).map((part) => (/^`[^`]+`$/.test(part) ? code(part.slice(1, -1)) : part));

/// What the project has of a module, in a few words.
function modStanding(mod) {
  const p = mod.project || {};
  if (!p.added) return null;
  if (p.update) return { tone: 'warn', words: 'Update to ' + mod.version };
  if ((p.changed || []).length || (p.gone || []).length) return { tone: 'note', words: 'Added, changed here' };
  return { tone: 'ok', words: 'Added' };
}

/// The settings a module reads that .env does not set yet.
const modUnset = (mod) => (mod.settings || []).filter((s) => !((mod.project && mod.project.set) || []).includes(s.name));

// ---------------------------------------------------------------- doing

async function modAdd(mod, force) {
  const p = mod.project || {};
  const changed = (p.changed || []);
  if (p.added && changed.length && !force) {
    const yes = await ask('Update ' + mod.title + ', writing over your changes?', {
      yes: 'Write over them',
      detail: changed.length === 1
        ? changed[0] + ' was changed since ' + mod.title + ' was added. Updating writes it as the module has it, and what was changed in it is lost.'
        : changed.length + ' of its files were changed since it was added: ' + changed.join(', ') + '. Updating writes them as the module has them, and what was changed in them is lost.',
    });
    if (!yes) return;
    force = true;
  }
  // The command line's notes say how to see the settings; here they are on
  // the page, so the toast says what came in and what is left to set.
  const adding = tool('add_module', force ? { name: mod.name, force: true } : { name: mod.name })
    .then((r) => { if (r.ok && r.data) r.data.notes = []; return r; });
  const done = await act(adding);
  if (!done) return;
  Sound.play('done');
  await modLoad();
  const now = modFind(mod.name) || mod;
  const unset = modUnset(now);
  const quoted = (list) => list.map((e) => '`' + e.name + '`');
  const models = quoted(modEntries(now, 'model'));
  const actions = modEntries(now, 'action');
  const names = models.length ? models : quoted(actions);
  const what = models.length
    ? modAnd(models) + ', with ' + modCount(actions.length, 'action', 'actions') + ' and the tests of each.'
    : modAnd(names) + ', with ' + (names.length > 1 ? 'their' : 'its') + ' tests.';
  toast((p.added ? mod.title + ' is updated to ' + now.version + '.' : mod.title + ' is in the app: ' + what)
    + (unset.length ? ' Set ' + unset.map((s) => '`' + s.name + '`').join(' and ') + ' to use ' + (names.length > 1 || models.length ? 'them.' : 'it.') : ''), 'note');
}

async function modRemove(mod) {
  const p = mod.project || {};
  const changed = p.changed || [];
  const entries = (mod.entries || []).map((e) => e.name);
  const models = modEntries(mod, 'model').map((e) => e.name);
  const taken = models.length
    ? modAnd(models) + ', with everything ' + mod.title + ' added for them, are taken out of the app. The next apply drops ' + (models.length === 1 ? 'its table' : 'their tables') + ', with what ' + (models.length === 1 ? 'it holds' : 'they hold') + ', and asks first.'
    : (entries.length === 1 ? entries[0] + ' and its tests are' : modAnd(entries) + ', with their tests, are') + ' taken out of the app.';
  const yes = await ask('Remove ' + mod.title + '?', {
    yes: 'Remove it',
    detail: taken
      + (changed.length ? ' That includes ' + (changed.length === 1 ? 'a file you changed: ' : 'files you changed: ') + changed.join(', ') + '.' : '')
      + ((mod.settings || []).length ? ' Its settings stay in .env, where nothing reads them.' : ''),
  });
  if (!yes) return;
  const done = await act(tool('remove', changed.length ? { what: 'module', names: [mod.name], force: true } : { what: 'module', names: [mod.name] }));
  if (done) await modLoad();
}

async function modSave(mod, setting) {
  const m = modState();
  const value = m.typed[setting.name] || '';
  if (!value.trim()) { toast('Paste the value first.', 'bad'); return; }
  m.saving = setting.name;
  modDraw();
  let r;
  try { r = await api('POST', '/api/env', { name: setting.name, value }); } catch (e) { r = { ok: false, text: 'The console is not answering.' }; }
  m.saving = null;
  if (r.ok) {
    delete m.typed[setting.name];
    Sound.play('click');
    toast(r.text);
    await modLoad();
  } else {
    Sound.play('error');
    toast(r.text, 'bad');
    modDraw();
  }
}

// ---------------------------------------------------------------- the rail

function ModRail() {
  const m = modState();
  const list = m.list || [];
  const added = list.filter(modAdded).length;
  const pick = (category) => { m.category = category; if (S.route.item) navigate('modules'); else modDraw(); };
  const link = (key, label, n, category) => h('a', { class: 'rail-link' + (m.category === key && !S.route.item ? ' on' : ''), href: hashFor('modules'), 'data-mod-category': key, onclick: (e) => { e.preventDefault(); pick(key); } },
    h('span', { class: 'mod-rail-label' }, category && Icon(MODULE_ICONS[category] || 'Box'), label), h('span', { class: 'sub' }, n));
  return h('nav', { class: 'rail mod-rail' },
    h('input', { type: 'search', class: 'rail-filter', id: 'mod-filter', placeholder: 'Find a module…', value: m.filter, spellcheck: 'false', 'aria-label': 'Find a module',
      oninput: (e) => { m.filter = e.target.value; if (S.route.item) navigate('modules'); else modDraw(); setTimeout(() => { const el = document.getElementById('mod-filter'); if (el && document.activeElement !== el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); } }); } }),
    link('all', 'All modules', list.length),
    link('added', 'In this app', added),
    ['feature', 'integration'].map((kind) => {
      const mods = list.filter((mod) => modOfKind(mod, kind));
      return mods.length > 0 && [
        h('div', { class: 'rail-head mod-rail-kind' }, h('a', { href: hashFor('modules'), 'data-mod-category': kind, class: m.category === kind && !S.route.item ? 'on' : '', onclick: (e) => { e.preventDefault(); pick(kind); } }, kind === 'feature' ? 'Features' : 'Integrations'), h('span', { class: 'sub' }, mods.length)),
        modCategories(list, kind).map((c) => link((kind === 'feature' ? 'feature:' : 'integration:') + c, c, mods.filter((mod) => mod.category === c).length, c)),
      ];
    }));
}

// ---------------------------------------------------------------- the catalogue

function ModCatalogue() {
  const m = modState();
  const want = m.filter.trim().toLowerCase();
  const shown = (m.list || []).filter((mod) => modPicked(mod, m.category)
    && (!want || [mod.name, mod.title, mod.summary, mod.category, mod.type, ...(mod.entries || []).map((e) => e.name)].join(' ').toLowerCase().includes(want)));
  const added = shown.filter(modAdded);
  const grid = (mods) => h('div', { class: 'mod-grid' }, mods.map(ModTile));
  // What is left to add, features first: each kind under its own head.
  const kinds = [
    ['feature', 'Features', 'Parts of an app, with their models, pages, the work on them and its tests.'],
    ['integration', 'Integrations', 'Actions that speak to a service, tested with what they send stood in for.'],
  ].map(([kind, title, sub]) => ({ kind, title, sub, mods: shown.filter((mod) => !modAdded(mod) && modOfKind(mod, kind)) })).filter((k) => k.mods.length > 0);
  const headed = m.category !== 'added' && (added.length > 0 || kinds.length > 1);
  return [
    shown.length === 0 && h('section', { class: 'card empty-card mod-none' },
      Icon('Search'), h('h3', {}, m.category === 'added' && !want ? 'No module in this app yet' : 'No module matches'),
      h('p', { class: 'card-sub' }, m.category === 'added' && !want ? 'Add one from the catalogue: its actions arrive with their tests, ready to call from any step.' : 'Try another word, or look through every category.'),
      button('See every module', () => { m.filter = ''; m.category = 'all'; modDraw(); }, 'small')),
    added.length > 0 && m.category !== 'added' && [h('h2', { class: 'mod-group-head' }, 'In this app', h('span', { class: 'n' }, added.length)), grid(added)],
    added.length > 0 && m.category === 'added' && grid(added),
    m.category !== 'added' && kinds.map((k) => [
      headed && h('h2', { class: 'mod-group-head', 'data-mod-kind': k.kind }, k.title, h('span', { class: 'n' }, k.mods.length), h('span', { class: 'mod-group-sub' }, k.sub)),
      grid(k.mods),
    ]),
  ];
}

function ModTile(mod) {
  const standing = modStanding(mod);
  const unset = modAdded(mod) ? modUnset(mod) : [];
  return h('a', { class: 'mod-tile' + (modAdded(mod) ? ' added' : ''), href: hashFor('modules', mod.name), 'data-module': mod.name },
    h('div', { class: 'mod-tile-top' },
      h('span', { class: 'mod-mark', 'data-category': mod.category }, Icon(MODULE_ICONS[mod.category] || 'Box')),
      h('span', { class: 'mod-tile-name' }, h('strong', {}, mod.title), h('span', { class: 'muted' }, mod.category, modFeature(mod) && h('span', { class: 'mod-kind' }, 'Feature'))),
      standing && h('span', { class: 'mod-state ' + standing.tone }, standing.tone === 'ok' && Icon('Check'), standing.words)),
    h('p', { class: 'mod-tile-sum' }, mod.summary),
    h('div', { class: 'mod-tile-foot' },
      modFeature(mod)
        ? h('span', { class: 'mono muted', title: modCount(modEntries(mod, 'model').length, 'model', 'models') + ' and ' + modCount(modEntries(mod, 'action').length, 'action', 'actions') }, modEntries(mod, 'model').map((e) => e.name).join(' · '))
        : h('span', { class: 'mono muted' }, (mod.entries || []).map((e) => e.name).join(' · ')),
      unset.length > 0 && h('span', { class: 'mod-unset', title: unset.map((s) => s.name).join(', ') + ' not set in .env' }, Icon('KeyRound'), unset.length + ' to set')));
}

// ---------------------------------------------------------------- one module

function ModPage(mod) {
  const p = mod.project || {};
  const added = modAdded(mod);
  const changed = p.changed || [];
  const gone = p.gone || [];
  return [
    added && p.update && h('div', { class: 'deploy-note warn mod-note' }, Icon('Info'),
      h('p', { class: 'grow' }, 'This app has ', mod.title, ' ', p.version, '; Highlevel has ', mod.version, '. Updating writes the files you left alone', changed.length ? ' and stops at the ones you changed, unless you say to write over them.' : '.'),
      button('Update', () => modAdd(mod), 'small primary')),
    added && !p.update && (changed.length > 0 || gone.length > 0) && h('div', { class: 'deploy-note mod-note' }, Icon('Pencil'),
      h('p', { class: 'grow' },
        changed.length > 0 && ['Changed here since it was added: ', changed.map((f, i) => [i ? ', ' : '', code(f)]), '. '],
        gone.length > 0 && ['Taken out: ', gone.map((f, i) => [i ? ', ' : '', code(f)]), '. ', 'Adding it again puts ', gone.length === 1 ? 'it' : 'them', ' back.']),
      gone.length > 0 && button('Put back', () => modAdd(mod), 'small')),
    mod.about && h('section', { class: 'card mod-about' }, h('p', {}, modCoded(mod.about))),
    modFeature(mod) && ModFeatureParts(mod),
    h('div', { class: 'mod-cols' },
      h('section', { class: 'card flush mod-adds' },
        h('div', { class: 'card-head' }, Icon('SquareFunction'), h('h3', {}, modFeature(mod) ? 'Its actions' : 'What it adds')),
        h('div', { class: 'mod-entries' }, modEntries(mod, 'action').map((e) => ModEntry(mod, e))),
        h('p', { class: 'mod-adds-foot muted' }, Icon('Folder'), h('span', {}, added ? 'In ' : 'Adding writes them to ', code('highlevel/modules/' + mod.name), ', with their tests.'))),
      ModSettings(mod)),
    modFeature(mod) ? h('section', { class: 'card mod-use' },
      h('div', { class: 'card-head' }, Icon('Blocks'), h('h3', {}, 'Building on it')),
      h('p', { class: 'card-sub' }, 'Once added, its models are the app’s own: a model of yours can belong to one of them, a field can be added to them, and their pages changed like any. Its actions are tried and tested from Functions, beside yours, and generated in every language the app is.'),
      h('div', { class: 'mod-use-acts' },
        added && button([Icon('Database'), 'Open in Models'], () => navigate('models', (modEntries(mod, 'model')[0] || {}).name), 'small'),
        added && button([Icon('SquareFunction'), 'Open in Functions'], () => navigate('functions'), 'small')),
      ModCredits(mod)) : h('section', { class: 'card mod-use' },
      h('div', { class: 'card-head' }, Icon('Code'), h('h3', {}, 'Calling it')),
      h('p', { class: 'card-sub' }, 'Its actions are the app’s own once added: called from a step like any action, tried from Functions, and tested there with what each sends stood in for, so nothing reaches ', mod.title, ' while you build.'),
      h('div', { class: 'mod-use-acts' },
        mod.docs && h('a', { class: 'btn small', href: mod.docs, target: '_blank', rel: 'noreferrer' }, Icon('BookOpen'), mod.title, '’s documentation'),
        added && button([Icon('SquareFunction'), 'Open in Functions'], () => navigate('functions'), 'small'))),
  ];
}

/// The packages a feature follows the design of, each a link with its
/// licence: credited, since none of their code is in it.
function ModCredits(mod) {
  const credits = mod.credits || [];
  if (!credits.length) return null;
  const parts = [];
  credits.forEach((c, i) => {
    if (i) parts.push(i === credits.length - 1 ? ' and ' : ', ');
    parts.push(h('a', { href: c.url, target: '_blank', rel: 'noreferrer' }, c.name), ' (' + c.licence + ')');
  });
  return h('p', { class: 'mod-credits muted' }, Icon('BookOpen'), h('span', {}, 'It follows the design of ', ...parts, '. With thanks to their authors; none of their code is in it.'));
}

/// What a feature adds besides its actions: its models with their fields,
/// what it sends and runs, its pages and what it serves.
function ModFeatureParts(mod) {
  const added = modAdded(mod);
  const of = (kind) => modEntries(mod, kind);
  const models = of('model');
  const around = [
    ...of('notification').map((e) => ({ icon: 'Mail', name: e.name, about: 'sent to ' + e.to })),
    ...of('schedule').map((e) => ({ icon: 'Clock', name: e.name, about: 'runs ' + e.when })),
    ...of('job').filter((e) => !of('schedule').some((s) => s.name === e.name)).map((e) => ({ icon: 'Layers', name: e.name, about: 'a job' })),
    ...of('event').map((e) => ({ icon: 'Zap', name: e.name, about: 'an event, answered by ' + modAnd(of('listener').map((l) => l.name)) })),
    ...of('page').map((e) => ({ icon: 'PanelsTopLeft', name: e.name, about: 'a page' })),
    ...of('controller').map((e) => ({ icon: 'Webhook', name: e.model, about: 'in the API' + (e.endpoints.length ? ', with ' + e.endpoints.map((n) => n.replace(/_/g, ' ')).join(', ') : '') })),
  ];
  const policies = of('policy').length;
  return h('div', { class: 'mod-cols mod-parts' },
    h('section', { class: 'card flush mod-models' },
      h('div', { class: 'card-head' }, Icon('Database'), h('h3', {}, 'Its models'), h('span', { class: 'muted' }, modCount(models.length, 'table', 'tables'))),
      models.map((e) => h(added ? 'a' : 'div', { class: 'mod-model', 'data-model': e.name, href: added ? hashFor('models', e.name) : null },
        h('code', { class: 'mod-entry-name' }, e.name),
        h('div', { class: 'mod-fields' }, (e.fields || []).map((f) => {
          const [name, ty] = f.split(': ');
          return h('span', { class: 'mod-field' }, name, h('span', { class: 'muted' }, ' ' + ty));
        }))))),
    h('section', { class: 'card flush mod-around' },
      h('div', { class: 'card-head' }, Icon('Workflow'), h('h3', {}, 'Around them')),
      around.map((a) => h('div', { class: 'mod-around-row' }, Icon(a.icon), h('code', {}, a.name), h('span', { class: 'muted' }, a.about))),
      policies > 0 && h('p', { class: 'mod-adds-foot muted' }, Icon('Shield'), h('span', {}, 'Who may do what to each, in ', modCount(policies, 'policy', 'policies'), '.'))));
}

function ModEntry(mod, e) {
  const fn = modAdded(mod) ? functions().find((f) => f.name === e.name) : null;
  const open = fn ? () => openPanel('action', { action: e.name }) : null;
  return h(open ? 'button' : 'div', { class: 'mod-entry' + (open ? ' open' : ''), 'data-entry': e.name, type: open ? 'button' : null, onclick: open },
    h('div', { class: 'mod-entry-head' },
      h('code', { class: 'mod-entry-name' }, e.name),
      fn ? TestChip(e.name) : e.tests > 0 && h('span', { class: 'mod-tests muted' }, e.tests + (e.tests === 1 ? ' test' : ' tests'))),
    e.params && h('span', { class: 'mono muted mod-sig' }, '(', e.params.join(', '), ')', e.returns && [' → ', e.returns]));
}

function ModSettings(mod) {
  const m = modState();
  const p = mod.project || {};
  const set = p.set || [];
  const settings = mod.settings || [];
  return h('section', { class: 'card flush mod-settings' },
    h('div', { class: 'card-head' }, Icon('KeyRound'), h('h3', {}, 'Settings, in .env'),
      settings.length > 0 && h('span', { class: 'muted' }, set.length + ' of ' + settings.length + ' set')),
    settings.length === 0 && h('p', { class: 'card-sub pad' }, 'It reads nothing from .env.'),
    p.env === false && settings.length > 0 && h('p', { class: 'card-sub pad mod-no-env' }, 'There is no .env yet. Run ', code('cp .env.example .env'), ' first, as Doctor says; then each can be set here.'),
    settings.map((s) => {
      const isSet = set.includes(s.name);
      const saving = m.saving === s.name;
      const typed = m.typed[s.name] || '';
      return h('div', { class: 'mod-setting' + (isSet ? ' set' : ''), 'data-setting': s.name },
        h('div', { class: 'mod-setting-head' },
          h('code', {}, s.name),
          h('span', { class: 'mod-chip' + (isSet ? ' ok' : p.added ? ' unset' : '') }, isSet ? [Icon('Check'), 'Set'] : 'Not set'),
          s.where && h('a', { class: 'mod-where', href: s.where, target: '_blank', rel: 'noreferrer' }, 'Where to find it', Icon('ExternalLink'))),
        h('p', { class: 'muted' }, modCoded(s.about)),
        p.env !== false && h('form', { class: 'mod-setting-form', onsubmit: (e) => { e.preventDefault(); modSave(mod, s); } },
          h('input', { type: s.secret === false ? 'text' : 'password', class: 'mod-setting-value', value: typed, autocomplete: 'off', spellcheck: 'false',
            placeholder: isSet ? 'Replace the value in .env' : 'Paste the value', 'aria-label': s.name,
            oninput: (e) => { m.typed[s.name] = e.target.value; const b = e.target.form.querySelector('button'); if (b) b.disabled = !e.target.value.trim() || !!m.saving; } }),
          h('button', { type: 'submit', class: 'btn small', disabled: !typed.trim() || !!m.saving }, saving ? [Icon('LoaderCircle', 'spin'), 'Saving…'] : 'Save to .env')));
    }),
    settings.length > 0 && h('p', { class: 'mod-settings-foot muted' }, Icon('Lock'), 'Written to .env alone, which git leaves out; never read back here.'));
}

// ---------------------------------------------------------------- the page

function ModMain() {
  const m = modState();
  if (!m.list && !m.asking && !m.problem) modLoad();
  const mod = S.route.item ? modFind(S.route.item) : null;
  const list = m.list || [];
  let head;
  let body;
  if (!m.list) {
    head = ModHead('Modules', null, []);
    body = m.problem
      ? h('section', { class: 'card' }, h('div', { class: 'card-head' }, Icon('CircleAlert'), h('h3', {}, 'The catalogue could not be read'), button('Try again', () => { m.problem = null; modLoad(); }, 'small')), h('p', { class: 'card-sub' }, m.problem))
      : h('section', { class: 'card deploy-skeleton', 'aria-busy': 'true' }, h('div', { class: 'deploy-skel-row' }, h('i'), h('span'), h('span')), h('p', { class: 'muted' }, 'Reading the catalogue…'));
  } else if (S.route.item && !mod) {
    head = ModHead('Modules', null, [], true);
    body = h('section', { class: 'card empty-card' }, Icon('Search'), h('h3', {}, 'No module “' + S.route.item + '”'), button('See every module', () => navigate('modules'), 'small'));
  } else if (mod) {
    const added = modAdded(mod);
    const p = mod.project || {};
    head = ModHead(mod.title, [h('span', { class: 'mod-kicker' }, h('span', { class: 'mod-mark small', 'data-category': mod.category }, Icon(MODULE_ICONS[mod.category] || 'Box')), modFeature(mod) ? 'Feature · ' : '', mod.category, ' · ', added ? 'version ' + p.version + ' in this app' : 'version ' + mod.version), mod.summary], [
      added && button([Icon('Trash2'), 'Remove'], () => modRemove(mod), 'small ghost mod-remove', { disabled: !!S.busy }),
      !added && button([Icon('Plus'), 'Add to the app'], () => modAdd(mod), 'small primary mod-add', { disabled: !!S.busy }),
      added && p.update && button([Icon('RefreshCw'), 'Update'], () => modAdd(mod), 'small primary mod-update', { disabled: !!S.busy }),
    ], true);
    body = ModPage(mod);
  } else {
    head = ModHead('Modules', 'Prebuilt, tested parts of an app: features, with their models, pages and the work on them, and integrations with the services apps speak to most. Added, they are the app’s own entries, with their tests, in every language it is written in.', [
      button(Icon(m.asking ? 'LoaderCircle' : 'RefreshCw', m.asking ? 'spin' : ''), () => modLoad(), 'small icon-only', { title: 'Read the catalogue again', 'aria-label': 'Read the catalogue again', disabled: m.asking }),
    ]);
    body = ModCatalogue();
  }
  return h('main', { class: 'studio-page mod-page' }, head, h('div', { class: 'page-inner' }, body));
}

const ModHead = (title, sub, actions, back) => h('header', { class: 'page-head slim' },
  h('div', { class: 'page-head-main' },
    back && h('a', { class: 'crumb', href: hashFor('modules') }, Icon('ChevronRight', 'flip'), 'Modules'),
    h('h1', {}, title), sub && h('p', { class: 'page-sub' }, sub)),
  h('div', { class: 'page-actions' }, actions));

addSection({
  id: 'modules', label: 'Modules', icon: 'Blocks', order: 38, group: 'build', keys: 'o',
  rail: ModRail, main: ModMain,
  crumb: (item) => { const mod = item && modFind(item); return mod ? mod.title : null; },
  count: () => {
    const m = S.mods && S.mods.folder === (S.folder || '') ? S.mods : null;
    if (!m) { if (S.state) modLoad(); return null; }
    return (m.list || []).filter(modAdded).length || null;
  },
});

addCommand({ label: 'Add a module', icon: 'Blocks', run: () => navigate('modules') });
