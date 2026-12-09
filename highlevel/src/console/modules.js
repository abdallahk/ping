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

/// A feature's own icon, and an integration's that is not a brand's; any
/// other shows its category's.
const MODULE_OWN_ICONS = {
  teams: 'Users', activity: 'History', settings: 'Settings2', flags: 'Flag', subscriptions: 'Repeat', wallets: 'Wallet',
  comments: 'MessageSquareText', reviews: 'Star', coupons: 'TicketPercent', tickets: 'LifeBuoy', bookings: 'CalendarCheck',
  follows: 'UserPlus', favorites: 'Heart', tasks: 'ListTodo', invoices: 'Receipt', polls: 'Vote',
  calendar: 'CalendarPlus', frankfurter: 'ArrowLeftRight', vat: 'Landmark', webhooks: 'Webhook',
};

/// A module's mark: the service's own, for an integration Simple Icons draws;
/// otherwise its icon.
function ModMark(mod, cls) {
  const brand = !modFeature(mod) && MARKS[mod.name];
  return h('span', { class: 'mod-mark' + (brand ? ' is-brand' : '') + (cls ? ' ' + cls : ''), 'data-category': mod.category },
    brand ? Mark(mod.name) : Icon(MODULE_OWN_ICONS[mod.name] || MODULE_ICONS[mod.category] || 'Box'));
}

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
  try { r = await tool('modules', {}); } catch (e) { r = { ok: false, text: t('The console is not answering.') }; }
  m.asking = false;
  if (modState() !== m) return;
  if (r.ok && r.data && r.data.modules) { m.list = r.data.modules; m.problem = null; } else m.problem = r.text || t('The catalogue could not be read.');
  modDraw();
}

const modAdded = (mod) => !!(mod.project && mod.project.added);
const modFeature = (mod) => mod.type === 'feature';
const modOfKind = (mod, kind) => (kind === 'feature') === modFeature(mod);
const modEntries = (mod, kind) => (mod.entries || []).filter((e) => e.kind === kind);
const modAnd = (names) => (names.length > 1 ? t('{names} and {last}', { names: t.join(names.slice(0, -1)), last: names[names.length - 1] }) : names.join(''));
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
/// A category's name in the console's language. The catalogue names them in
/// English; a category not listed here is shown as it is.
const MODULE_CATEGORIES = {
  Accounts: () => t('Accounts'),
  AI: () => t('AI'),
  Analytics: () => t('Analytics'),
  Billing: () => t('Billing'),
  Content: () => t('Content'),
  Developer: () => t('Developer'),
  Finance: () => t('Finance'),
  Location: () => t('Location'),
  Marketing: () => t('Marketing'),
  Messaging: () => t('Messaging'),
  Operations: () => t('Operations'),
  Payments: () => t('Payments'),
  Productivity: () => t('Productivity'),
  Scheduling: () => t('Scheduling'),
  Security: () => t('Security'),
  Social: () => t('Social'),
  Support: () => t('Support'),
};
const modCategory = (category) => (MODULE_CATEGORIES[category] ? MODULE_CATEGORIES[category]() : category);
const modFind = (name) => (modState().list || []).find((mod) => mod.name === name);
const modCategories = (list, kind) => [...new Set(list.filter((mod) => modOfKind(mod, kind)).map((mod) => mod.category))].sort();
const modCoded = (text) => String(text || '').split(/(`[^`]+`)/).map((part) => (/^`[^`]+`$/.test(part) ? code(part.slice(1, -1)) : part));

/// What the project has of a module, in a few words.
function modStanding(mod) {
  const p = mod.project || {};
  if (!p.added) return null;
  if (p.update) return { tone: 'warn', words: t('Update to {version}', { version: mod.version }) };
  if ((p.changed || []).length || (p.gone || []).length) return { tone: 'note', words: t('Added, changed here') };
  return { tone: 'ok', words: t('Added') };
}

/// The settings a module reads that .env does not set yet.
const modUnset = (mod) => (mod.settings || []).filter((s) => !((mod.project && mod.project.set) || []).includes(s.name));

// ---------------------------------------------------------------- doing

async function modAdd(mod, force) {
  const p = mod.project || {};
  const changed = (p.changed || []);
  if (p.added && changed.length && !force) {
    const yes = await ask(t('Update {module}, writing over your changes?', { module: mod.title }), {
      yes: t('Write over them'),
      detail: changed.length === 1
        ? t('{file} was changed since {module} was added. Updating writes it as the module has it, and what was changed in it is lost.', { file: changed[0], module: mod.title })
        : t.n(changed.length, '{n} of its files was changed since it was added: {files}. Updating writes them as the module has them, and what was changed in them is lost.', '{n} of its files were changed since it was added: {files}. Updating writes them as the module has them, and what was changed in them is lost.', { files: t.join(changed) }),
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
    ? t.n(actions.length, '{models}, with {n} action and the tests of each.', '{models}, with {n} actions and the tests of each.', { models: modAnd(models) })
    : names.length > 1 ? t('{names}, with their tests.', { names: modAnd(names) }) : t('{name}, with its tests.', { name: modAnd(names) });
  const settings = unset.length ? unset.map((s) => '`' + s.name + '`').reduce((all, s) => t('{names} and {last}', { names: all, last: s })) : '';
  toast((p.added ? t('{module} is updated to {version}.', { module: mod.title, version: now.version }) : t('{module} is in the app: {what}', { module: mod.title, what }))
    + (unset.length ? ' ' + (names.length > 1 || models.length ? t('Set {settings} to use them.', { settings }) : t('Set {settings} to use it.', { settings })) : ''), 'note');
}

async function modRemove(mod) {
  const p = mod.project || {};
  const changed = p.changed || [];
  const entries = (mod.entries || []).map((e) => e.name);
  const models = modEntries(mod, 'model').map((e) => e.name);
  const taken = models.length
    ? t.n(models.length, '{models}, with everything {module} added for them, are taken out of the app. The next apply drops its table, with what it holds, and asks first.', '{models}, with everything {module} added for them, are taken out of the app. The next apply drops their tables, with what they hold, and asks first.', { models: modAnd(models), module: mod.title })
    : t.n(entries.length, '{entries} and its tests are taken out of the app.', '{entries}, with their tests, are taken out of the app.', { entries: modAnd(entries) });
  const yes = await ask(t('Remove {module}?', { module: mod.title }), {
    yes: t('Remove it'),
    detail: taken
      + (changed.length ? ' ' + t.n(changed.length, 'That includes a file you changed: {files}.', 'That includes files you changed: {files}.', { files: t.join(changed) }) : '')
      + ((mod.settings || []).length ? ' ' + t('Its settings stay in .env, where nothing reads them.') : ''),
  });
  if (!yes) return;
  const done = await act(tool('remove', changed.length ? { what: 'module', names: [mod.name], force: true } : { what: 'module', names: [mod.name] }));
  if (done) await modLoad();
}

async function modSave(mod, setting) {
  const m = modState();
  const value = m.typed[setting.name] || '';
  if (!value.trim()) { toast(t('Paste the value first.'), 'bad'); return; }
  m.saving = setting.name;
  modDraw();
  let r;
  try { r = await api('POST', '/api/env', { name: setting.name, value }); } catch (e) { r = { ok: false, text: t('The console is not answering.') }; }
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
    h('input', { type: 'search', class: 'rail-filter', id: 'mod-filter', placeholder: t('Find a module…'), value: m.filter, spellcheck: 'false', 'aria-label': t('Find a module'),
      oninput: (e) => { m.filter = e.target.value; if (S.route.item) navigate('modules'); else modDraw(); setTimeout(() => { const el = document.getElementById('mod-filter'); if (el && document.activeElement !== el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); } }); } }),
    link('all', t('All modules'), list.length),
    link('added', t('In this app'), added),
    ['feature', 'integration'].map((kind) => {
      const mods = list.filter((mod) => modOfKind(mod, kind));
      return mods.length > 0 && [
        h('div', { class: 'rail-head mod-rail-kind' }, h('a', { href: hashFor('modules'), 'data-mod-category': kind, class: m.category === kind && !S.route.item ? 'on' : '', onclick: (e) => { e.preventDefault(); pick(kind); } }, kind === 'feature' ? t('Features') : t('Integrations')), h('span', { class: 'sub' }, mods.length)),
        modCategories(list, kind).map((c) => link((kind === 'feature' ? 'feature:' : 'integration:') + c, modCategory(c), mods.filter((mod) => mod.category === c).length, c)),
      ];
    }));
}

// ---------------------------------------------------------------- the catalogue

function ModCatalogue() {
  const m = modState();
  const want = m.filter.trim().toLowerCase();
  const shown = (m.list || []).filter((mod) => modPicked(mod, m.category)
    && (!want || [mod.name, mod.title, mod.summary, mod.category, modCategory(mod.category), mod.type, ...(mod.entries || []).map((e) => e.name)].join(' ').toLowerCase().includes(want)));
  const added = shown.filter(modAdded);
  const grid = (mods) => h('div', { class: 'mod-grid' }, mods.map(ModTile));
  // What is left to add, features first: each kind under its own head.
  const kinds = [
    ['feature', t('Features'), t('Parts of an app, with their models, pages, the work on them and its tests.')],
    ['integration', t('Integrations'), t('Actions that speak to a service, tested with what they send stood in for.')],
  ].map(([kind, title, sub]) => ({ kind, title, sub, mods: shown.filter((mod) => !modAdded(mod) && modOfKind(mod, kind)) })).filter((k) => k.mods.length > 0);
  const headed = m.category !== 'added' && (added.length > 0 || kinds.length > 1);
  return [
    shown.length === 0 && h('section', { class: 'card empty-card empty-state mod-none' },
      EmptyArt(), h('h3', {}, m.category === 'added' && !want ? t('No module in this app yet') : t('No module matches')),
      h('p', { class: 'card-sub' }, m.category === 'added' && !want ? t('Add one from the catalogue: its actions arrive with their tests, ready to call from any step.') : t('Try another word, or look through every category.')),
      button(t('See every module'), () => { m.filter = ''; m.category = 'all'; modDraw(); }, 'small')),
    added.length > 0 && m.category !== 'added' && [h('h2', { class: 'mod-group-head' }, t('In this app'), h('span', { class: 'n' }, added.length)), grid(added)],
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
      ModMark(mod),
      h('strong', { class: 'mod-tile-name', lang: 'en' }, mod.title),
      standing && h('span', { class: 'mod-state ' + standing.tone }, standing.tone === 'ok' && Icon('Check'), standing.words)),
    h('p', { class: 'mod-tile-sum', lang: 'en' }, mod.summary),
    unset.length > 0 && h('div', { class: 'mod-tile-foot' },
      h('span', { class: 'mod-unset', title: t.n(unset.length, '{settings} not set in .env', '{settings} not set in .env', { settings: t.join(unset.map((s) => s.name)) }) }, Icon('KeyRound'), t.n(unset.length, '{n} to set', '{n} to set'))));
}

// ---------------------------------------------------------------- one module

function ModPage(mod) {
  const p = mod.project || {};
  const added = modAdded(mod);
  const changed = p.changed || [];
  const gone = p.gone || [];
  return [
    added && p.update && h('div', { class: 'deploy-note warn mod-note' }, Icon('Info'),
      h('p', { class: 'grow' }, changed.length
        ? t('This app has {module} {version}; Highlevel has {latest}. Updating writes the files you left alone and stops at the ones you changed, unless you say to write over them.', { module: mod.title, version: p.version, latest: mod.version })
        : t('This app has {module} {version}; Highlevel has {latest}. Updating writes the files you left alone.', { module: mod.title, version: p.version, latest: mod.version })),
      button(t('Update'), () => modAdd(mod), 'small primary')),
    added && !p.update && (changed.length > 0 || gone.length > 0) && h('div', { class: 'deploy-note mod-note' }, Icon('Pencil'),
      h('p', { class: 'grow' },
        changed.length > 0 && [t('Changed here since it was added: {files}.', { files: changed.map((f, i) => [i ? ', ' : '', code(f)]) }), ' '],
        gone.length > 0 && [t('Taken out: {files}.', { files: gone.map((f, i) => [i ? ', ' : '', code(f)]) }), ' ', t.n(gone.length, 'Adding it again puts it back.', 'Adding it again puts them back.')]),
      gone.length > 0 && button(t('Put back'), () => modAdd(mod), 'small')),
    mod.about && h('section', { class: 'card mod-about' }, h('p', { lang: 'en' }, modCoded(mod.about))),
    modFeature(mod) && ModFeatureParts(mod),
    h('div', { class: 'mod-cols' },
      h('section', { class: 'card flush mod-adds' },
        h('div', { class: 'card-head' }, Icon('SquareFunction'), h('h3', {}, modFeature(mod) ? t('Its actions') : t('What it adds'))),
        h('div', { class: 'mod-entries' }, modEntries(mod, 'action').map((e) => ModEntry(mod, e))),
        h('p', { class: 'mod-adds-foot muted' }, Icon('Folder'), h('span', {}, added ? t('In {folder}, with their tests.', { folder: code('highlevel/modules/' + mod.name) }) : t('Adding writes them to {folder}, with their tests.', { folder: code('highlevel/modules/' + mod.name) })))),
      ModSettings(mod)),
    modFeature(mod) ? h('section', { class: 'card mod-use' },
      h('div', { class: 'card-head' }, Icon('Blocks'), h('h3', {}, t('Building on it'))),
      h('p', { class: 'card-sub' }, t('Once added, its models are the app’s own: a model of yours can belong to one of them, a field can be added to them, and their pages changed like any. Its actions are tried and tested from Functions, beside yours, and generated in every language the app is.')),
      h('div', { class: 'mod-use-acts' },
        added && button([Icon('Database'), t('Open in Models')], () => navigate('models', (modEntries(mod, 'model')[0] || {}).name), 'small'),
        added && button([Icon('SquareFunction'), t('Open in Functions')], () => navigate('functions'), 'small')),
      ModCredits(mod)) : h('section', { class: 'card mod-use' },
      h('div', { class: 'card-head' }, Icon('Code'), h('h3', {}, t('Calling it'))),
      h('p', { class: 'card-sub' }, t('Its actions are the app’s own once added: called from a step like any action, tried from Functions, and tested there with what each sends stood in for, so nothing reaches {module} while you build.', { module: mod.title })),
      h('div', { class: 'mod-use-acts' },
        mod.docs && h('a', { class: 'btn small', href: mod.docs, target: '_blank', rel: 'noreferrer' }, Icon('BookOpen'), t('{module}’s documentation', { module: mod.title })),
        added && button([Icon('SquareFunction'), t('Open in Functions')], () => navigate('functions'), 'small'))),
  ];
}

/// The packages a feature follows the design of, each a link with its
/// licence: credited, since none of their code is in it.
function ModCredits(mod) {
  const credits = mod.credits || [];
  if (!credits.length) return null;
  const parts = credits.map((c) => [h('a', { href: c.url, target: '_blank', rel: 'noreferrer' }, c.name), ' (' + c.licence + ')']);
  const packages = parts.length > 1 ? t('{names} and {last}', { names: parts.slice(0, -1).map((p, i) => [i ? ', ' : '', p]), last: parts[parts.length - 1] }) : parts[0];
  return h('p', { class: 'mod-credits muted' }, Icon('BookOpen'), h('span', {}, t('It follows the design of {packages}. With thanks to their authors; none of their code is in it.', { packages })));
}

/// What a feature adds besides its actions: its models with their fields,
/// what it sends and runs, its pages and what it serves.
function ModFeatureParts(mod) {
  const added = modAdded(mod);
  const of = (kind) => modEntries(mod, kind);
  const models = of('model');
  const around = [
    ...of('notification').map((e) => ({ icon: 'Mail', name: e.name, about: t('sent to {to}', { to: e.to }) })),
    ...of('schedule').map((e) => ({ icon: 'Clock', name: e.name, about: t('runs {when}', { when: e.when }) })),
    ...of('job').filter((e) => !of('schedule').some((s) => s.name === e.name)).map((e) => ({ icon: 'Layers', name: e.name, about: t('a job') })),
    ...of('event').map((e) => ({ icon: 'Zap', name: e.name, about: t('an event, answered by {listeners}', { listeners: modAnd(of('listener').map((l) => l.name)) }) })),
    ...of('page').map((e) => ({ icon: 'PanelsTopLeft', name: e.name, about: t('a page') })),
    ...of('controller').map((e) => ({ icon: 'Webhook', name: e.model, about: e.endpoints.length ? t('in the API, with {endpoints}', { endpoints: t.join(e.endpoints.map((n) => n.replace(/_/g, ' '))) }) : t('in the API') })),
  ];
  const policies = of('policy').length;
  return h('div', { class: 'mod-cols mod-parts' },
    h('section', { class: 'card flush mod-models' },
      h('div', { class: 'card-head' }, Icon('Database'), h('h3', {}, t('Its models')), h('span', { class: 'muted' }, t.n(models.length, '{n} table', '{n} tables'))),
      models.map((e) => h(added ? 'a' : 'div', { class: 'mod-model', 'data-model': e.name, href: added ? hashFor('models', e.name) : null },
        h('code', { class: 'mod-entry-name' }, e.name),
        h('div', { class: 'mod-fields' }, (e.fields || []).map((f) => {
          const [name, ty] = f.split(': ');
          return h('span', { class: 'mod-field' }, name, h('span', { class: 'muted' }, ' ' + ty));
        }))))),
    h('section', { class: 'card flush mod-around' },
      h('div', { class: 'card-head' }, Icon('Workflow'), h('h3', {}, t('Around them'))),
      around.map((a) => h('div', { class: 'mod-around-row' }, Icon(a.icon), h('code', {}, a.name), h('span', { class: 'muted' }, a.about))),
      policies > 0 && h('p', { class: 'mod-adds-foot muted' }, Icon('Shield'), h('span', {}, t.n(policies, 'Who may do what to each, in {n} policy.', 'Who may do what to each, in {n} policies.')))));
}

function ModEntry(mod, e) {
  const fn = modAdded(mod) ? functions().find((f) => f.name === e.name) : null;
  const open = fn ? () => openPanel('action', { action: e.name }) : null;
  return h(open ? 'button' : 'div', { class: 'mod-entry' + (open ? ' open' : ''), 'data-entry': e.name, type: open ? 'button' : null, onclick: open },
    h('div', { class: 'mod-entry-head' },
      h('code', { class: 'mod-entry-name' }, e.name),
      fn ? TestChip(e.name) : e.tests > 0 && h('span', { class: 'mod-tests muted' }, t.n(e.tests, '{n} test', '{n} tests'))),
    e.params && h('span', { class: 'mono muted mod-sig' }, '(', e.params.join(', '), ')', e.returns && [' → ', e.returns]));
}

function ModSettings(mod) {
  const m = modState();
  const p = mod.project || {};
  const set = p.set || [];
  const settings = mod.settings || [];
  return h('section', { class: 'card flush mod-settings' },
    h('div', { class: 'card-head' }, Icon('KeyRound'), h('h3', {}, t('Settings, in .env')),
      settings.length > 0 && h('span', { class: 'muted' }, t.n(settings.length, '{set} of {n} set', '{set} of {n} set', { set: set.length }))),
    settings.length === 0 && h('p', { class: 'card-sub pad' }, t('It reads nothing from .env.')),
    p.env === false && settings.length > 0 && h('p', { class: 'card-sub pad mod-no-env' }, t('There is no .env yet. Run {command} first, as Doctor says; then each can be set here.', { command: code('cp .env.example .env') })),
    settings.map((s) => {
      const isSet = set.includes(s.name);
      const saving = m.saving === s.name;
      const typed = m.typed[s.name] || '';
      return h('div', { class: 'mod-setting' + (isSet ? ' set' : ''), 'data-setting': s.name },
        h('div', { class: 'mod-setting-head' },
          h('code', {}, s.name),
          h('span', { class: 'mod-chip' + (isSet ? ' ok' : p.added ? ' unset' : '') }, isSet ? [Icon('Check'), t('Is set')] : t('Not set')),
          s.where && h('a', { class: 'mod-where', href: s.where, target: '_blank', rel: 'noreferrer' }, t('Where to find it'), Icon('ExternalLink'))),
        h('p', { class: 'muted', lang: 'en' }, modCoded(s.about)),
        p.env !== false && h('form', { class: 'mod-setting-form', onsubmit: (e) => { e.preventDefault(); modSave(mod, s); } },
          h('input', { type: s.secret === false ? 'text' : 'password', class: 'mod-setting-value', value: typed, autocomplete: 'off', spellcheck: 'false',
            placeholder: isSet ? t('Replace the value in .env') : t('Paste the value'), 'aria-label': s.name,
            oninput: (e) => { m.typed[s.name] = e.target.value; const b = e.target.form.querySelector('button'); if (b) b.disabled = !e.target.value.trim() || !!m.saving; } }),
          h('button', { type: 'submit', class: 'btn small', disabled: !typed.trim() || !!m.saving }, saving ? [Icon('LoaderCircle', 'spin'), t('Saving…')] : t('Save to .env'))));
    }),
    settings.length > 0 && h('p', { class: 'mod-settings-foot muted' }, Icon('Lock'), t('Written to .env alone, which git leaves out; never read back here.')));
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
    head = ModHead(t('Modules'), null, []);
    body = m.problem
      ? h('section', { class: 'card' }, h('div', { class: 'card-head' }, Icon('CircleAlert'), h('h3', {}, t('The catalogue could not be read')), button(t('Try again'), () => { m.problem = null; modLoad(); }, 'small')), h('p', { class: 'card-sub' }, m.problem))
      : h('section', { class: 'card deploy-skeleton', 'aria-busy': 'true' }, h('div', { class: 'deploy-skel-row' }, h('i'), h('span'), h('span')), h('p', { class: 'muted' }, t('Reading the catalogue…')));
  } else if (S.route.item && !mod) {
    head = ModHead(t('Modules'), null, [], true);
    body = h('section', { class: 'card empty-card empty-state' }, EmptyArt(), h('h3', {}, t('No module “{name}”', { name: S.route.item })), button(t('See every module'), () => navigate('modules'), 'small'));
  } else if (mod) {
    const added = modAdded(mod);
    const p = mod.project || {};
    head = ModHead([ModMark(mod, 'big'), h('span', {}, mod.title)], [h('span', { class: 'mod-kicker' }, modFeature(mod) ? [t('Feature'), ' · '] : '', modCategory(mod.category), ' · ', added ? t('version {version} in this app', { version: p.version }) : t('version {version}', { version: mod.version })), mod.summary], [
      added && button([Icon('Trash2'), t('Remove')], () => modRemove(mod), 'small ghost mod-remove', { disabled: !!S.busy }),
      !added && button([Icon('Plus'), t('Add to the app')], () => modAdd(mod), 'small primary mod-add', { disabled: !!S.busy }),
      added && p.update && button([Icon('RefreshCw'), t('Update')], () => modAdd(mod), 'small primary mod-update', { disabled: !!S.busy }),
    ], true);
    body = ModPage(mod);
  } else {
    head = ModHead(t('Modules'), t('Prebuilt, tested parts of an app: features, with their models, pages and the work on them, and integrations with the services apps speak to most. Added, they are the app’s own entries, with their tests, in every language it is written in.'), [
      button(Icon(m.asking ? 'LoaderCircle' : 'RefreshCw', m.asking ? 'spin' : ''), () => modLoad(), 'small icon-only', { title: t('Read the catalogue again'), 'aria-label': t('Read the catalogue again'), disabled: m.asking }),
    ]);
    body = ModCatalogue();
  }
  return h('main', { class: 'studio-page mod-page' }, head, h('div', { class: 'page-inner' }, body));
}

const ModHead = (title, sub, actions, back) => h('header', { class: 'page-head slim' },
  h('div', { class: 'page-head-main' },
    back && h('a', { class: 'crumb', href: hashFor('modules') }, Icon('ChevronRight', 'flip'), t('Modules')),
    h('h1', {}, title), sub && h('p', { class: 'page-sub' }, sub)),
  h('div', { class: 'page-actions' }, actions));

addSection({
  id: 'modules', label: t('Modules'), icon: 'Blocks', order: 38, group: 'build', keys: 'o',
  rail: ModRail, main: ModMain,
  crumb: (item) => { const mod = item && modFind(item); return mod ? mod.title : null; },
  count: () => {
    const m = S.mods && S.mods.folder === (S.folder || '') ? S.mods : null;
    if (!m) { if (S.state) modLoad(); return null; }
    return (m.list || []).filter(modAdded).length || null;
  },
});

addCommand({ label: t('Add a module'), icon: 'Blocks', run: () => navigate('modules') });
