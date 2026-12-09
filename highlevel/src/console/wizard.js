// The wizard that starts an app, and the agent panel.
'use strict';

// ---------------------------------------------------------------- wizard

const WIZARD_STEPS = [
  [t('The app'), t('Its name, its language, its time zone and its database.')],
  [t('Services'), t('The queue, the scheduler and the rest behind it.')],
  [t('The API'), t('How the app is reached and who signs in.')],
  [t('Models'), t('The records the app keeps.')],
  [t('Policies and pages'), t('Who may use each model, and whether the app has pages.')],
  [t('Create'), t('Write the entries, then make the app around them.')],
];

const LANG_ABOUT = {
  php: t('Laravel itself.'),
  go: t('Laravel for Go: the same app, generated in Go.'),
  rust: t('Laravel for Rust: the same app, generated in Rust.'),
};

const TEMPLATES = {
  Shop: [
    { name: 'Customer', fields: [{ name: 'name', type: 'text' }, { name: 'email', type: 'email', unique: true }, { name: 'orders', type: 'has_many', model: 'Order' }] },
    { name: 'Order', fields: [{ name: 'number', type: 'text', unique: true }, { name: 'status', type: 'enum', values: ['draft', 'paid', 'shipped'], default: 'draft' }, { name: 'total', type: 'money', min: 0, default: 0 }, { name: 'note', type: 'longtext', optional: true }, { name: 'customer', type: 'belongs_to', model: 'Customer' }] },
  ],
  Blog: [
    { name: 'Post', fields: [{ name: 'title', type: 'text' }, { name: 'body', type: 'longtext' }, { name: 'published', type: 'boolean', default: 'false' }, { name: 'author', type: 'belongs_to', model: 'User' }, { name: 'comments', type: 'has_many', model: 'Comment' }] },
    { name: 'Comment', fields: [{ name: 'body', type: 'longtext' }, { name: 'post', type: 'belongs_to', model: 'Post' }, { name: 'author', type: 'belongs_to', model: 'User' }] },
  ],
  Tasks: [
    { name: 'Project', fields: [{ name: 'name', type: 'text' }, { name: 'due', type: 'date', optional: true }, { name: 'tasks', type: 'has_many', model: 'Task' }] },
    { name: 'Task', fields: [{ name: 'title', type: 'text' }, { name: 'status', type: 'enum', values: ['todo', 'doing', 'done'], default: 'todo' }, { name: 'project', type: 'belongs_to', model: 'Project' }, { name: 'assignee', type: 'belongs_to', model: 'User', optional: true }] },
  ],
};

function startWizard() {
  const st = S.state;
  const app = st.project ? appEntry() : {};
  const api = (app.apis || [])[0];
  const made = Object.keys(LANGS).find((l) => (st.made || {})[l]);
  S.drawer = null;
  S.wizard = {
    step: 0,
    lang: (app.targets || [])[0] || made || 'php',
    app: { name: app.name || String(st.folder || 'app').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, ''), timezone: app.timezone || 'UTC', connections: { default: 'sqlite', ...(app.connections || {}) } },
    prims: { ...(app.primitives || { queue: 'database', scheduler: 'cron' }) },
    api: { version: api ? api.version : 'v1', auth: api ? (api.auth || 'token') : 'token', register: api ? !!api.register : false },
    entities: [],
    // A new app has pages unless it is said otherwise; an app there is keeps what it has.
    pages: st.project ? !!st.ui : true,
    log: [],
    did: {},
    running: false,
    finished: false,
  };
}

function leaveWizard() {
  sessionStorage.setItem('highlevel-wizard-skipped', '1');
  S.wizard = null;
  // The wizard showed its own run of `highlevel new`: home shows the project, not that run again.
  sessionStorage.removeItem('highlevel-making');
  history.replaceState(null, '', hashFor('home'));
  onRoute();
}

const wizardEntities = (w) => w.entities.filter((e) => (e.name || '').trim());

function wizardCheck(w) {
  if (w.step === 0 && !/^[a-z][a-z0-9_]*$/.test(w.app.name)) return t('Name the app in lowercase letters, digits and underscores, such as shop.');
  if (w.step === 3) {
    const seen = new Set(modelNames());
    for (const e of wizardEntities(w)) {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(e.name)) return t('Name each model with a capitalised word: “{name}” is not one.', { name: e.name });
      if (seen.has(e.name)) return t('There are two models named {name}.', { name: e.name });
      seen.add(e.name);
      for (const f of e.fields.filter((x) => (x.name || '').trim())) {
        if (isRelation(f) && !f.model) return t('{field} needs the model it relates to.', { field: e.name + '.' + f.name });
        if (f.type === 'enum' && !(f.values || []).length) return t('{field} needs its list of values.', { field: e.name + '.' + f.name });
      }
    }
  }
  return null;
}

/// What the wizard will do, in order: each step with what it says, what it
/// runs, and the command line (or the file) that does the same.
function wizardPlan(w) {
  const steps = [];
  const version = w.api.version || 'v1';
  if (!S.state.project) steps.push({ label: t('Start the project in highlevel/'), command: 'highlevel init --name ' + w.app.name + ' --lang ' + w.lang, run: () => tool('init', { name: w.app.name, lang: w.lang }) });
  steps.push({
    label: t('Write the app’s settings: {framework}, its services and its API', { framework: LANGS[w.lang].framework }),
    command: 'highlevel/app.json',
    again: true,
    run: () => {
      const now = ofKind('app')[0];
      const entry = now ? copy(now.entry) : { kind: 'app', name: w.app.name, targets: [w.lang] };
      entry.name = w.app.name;
      // The language chosen, and no other: each target is an app to make. An
      // app whose first language stays as it was keeps the others it has.
      entry.targets = (entry.targets || [])[0] === w.lang ? entry.targets : [w.lang];
      entry.timezone = w.app.timezone || 'UTC';
      entry.connections = { ...(entry.connections || {}), ...w.app.connections };
      entry.primitives = { ...w.prims };
      const api = { version, auth: w.api.auth };
      if (w.api.auth === 'token' && w.api.register) api.register = true;
      entry.apis = [api, ...(entry.apis || []).filter((a) => a.version !== api.version)];
      return writeFiles({ 'highlevel/app.json': entry });
    },
  });
  const added = wizardEntities(w);
  if (added.length) {
    steps.push({
      label: t.n(added.length, 'Add the model {names}', 'Add the models {names}', { names: t.join(added.map((e) => e.name)) }),
      command: added.map((e) => modelPath(e.name, e.domain)).join('  '),
      run: () => createEntities(added.map((e) => ({ ...e, access: 'none' }))),
    });
    for (const e of added) {
      const rules = (ACCESS[e.access] || ACCESS.none).rules;
      if (!rules) continue;
      steps.push({ label: t('Write {model}’s policy', { model: e.name }), command: 'highlevel add policy ' + e.name + ' ' + rules.join(' '), run: () => tool('add_policy', { model: e.name, rules }) });
      steps.push({ label: t('Add {model}’s resource to the API, with its requests and controller', { model: e.name }), command: 'highlevel add resource ' + e.name + ' --api ' + version, run: () => tool('add_resource', { model: e.name, api: version }) });
    }
  }
  if (w.pages && !S.state.ui) steps.push({ label: t('Turn on the pages'), command: 'highlevel add ui --api ' + version, run: () => tool('add_ui', { api: version }) });
  return steps;
}

async function runWizard(w) {
  w.running = true;
  w.log = [];
  w.failed = null;
  render();
  for (const step of wizardPlan(w)) {
    const { label, command } = step;
    const key = label + JSON.stringify([w.lang, w.app, w.prims, w.api, w.pages, wizardEntities(w)]);
    if (w.did[label] === key && !step.again) { w.log.push({ label, command, ok: true }); continue; }
    w.log.push({ label, command, ok: null });
    render();
    let result;
    try { result = await step.run(); } catch (e) { result = { ok: false, text: t('The console is not answering.') }; }
    // The steps after this one read the entries as they now are.
    await reload();
    w.log[w.log.length - 1].ok = result.ok;
    if (!result.ok) { w.failed = problems(result); break; }
    w.did[label] = key;
  }
  w.running = false;
  w.finished = !w.failed;
  render();
}

/// One of a set of choices, as a card with a radio button.
function WizardChoice(on, group, name, about, pick) {
  return h('label', { class: 'choice' + (on ? ' on' : '') },
    h('input', { type: 'radio', name: group, checked: on, onchange: () => { pick(); render(); } }),
    h('span', {}, h('strong', {}, name), h('span', { class: 'hint' }, about)));
}

/// How the wizard ends: what to do next, for the language chosen.
function WizardNext(w) {
  const l = LANGS[w.lang];
  if (!madeHere(w.lang)) {
    return [
      h('h3', { class: 'wizard-sub' }, t('Now make the app around them')),
      MakeApp(w.lang, w.pages),
    ];
  }
  return [
    h('p', { class: 'hint' }, t('Next: review what will be generated and apply it, or start {command} to have each change applied as you make it.', { command: code('highlevel dev') })),
    w.pages && h('p', { class: 'hint' }, t('The pages are drawn on the shadcn Laravel starter kit ({kit}), as {command} makes an app.', { kit: l.kit, command: code('highlevel new' + (w.lang === 'php' ? '' : ' --lang ' + w.lang)) }), ' ', t('{command} says whether this one has what they need, with the command for what it lacks.', { command: code('highlevel doctor') })),
  ];
}

function WizardStep(w) {
  const redraw = render;
  const signs = w.api.auth === 'token';
  if (w.step === 0) {
    const l = LANGS[w.lang];
    return [
      h('p', { class: 'lead' }, t('Highlevel keeps an app as a small set of entries in a {folder} folder and generates the code around them. This wizard writes the first ones; the storyboard is where you carry on.', { folder: code('highlevel/') })),
      h('div', { class: 'field', role: 'radiogroup', 'aria-label': t('Language') }, h('span', { class: 'field-label' }, t('Language')),
        h('div', { class: 'choices three' }, Object.entries(LANGS).map(([key, x]) => WizardChoice(w.lang === key, 'lang', x.name, LANG_ABOUT[key], () => { w.lang = key; })))),
      AppForm(w.app),
      h('p', { class: 'hint where' }, madeHere(w.lang)
        ? t('In {folder} · already {a_framework} app.', { folder: code(S.state.root), a_framework: l.an })
        : t('In {folder} · not {a_framework} app yet: the entries are written first, and the last step makes the app around them.', { folder: code(S.state.root), a_framework: l.an })),
    ];
  }
  if (w.step === 1) return [h('p', { class: 'lead' }, t('Choose what is there. Each can be changed later, and none of them holds a password: those stay in the app’s .env file.')), PrimitivesForm(w.prims)];
  if (w.step === 2) {
    return [
      h('p', { class: 'lead' }, t('Everything the app does is reached through a versioned API. The tables and forms on the storyboard are drawn from its resources and requests.')),
      h('div', { class: 'choices' },
        WizardChoice(signs, 'auth', t('People sign in'), t('Each request carries a token. The API gets endpoints to sign in and out, and policies can speak of signed-in users, roles and owners.'), () => { w.api.auth = 'token'; }),
        WizardChoice(!signs, 'auth', t('No sign-in'), t('Anyone who can reach the API can use what is open. For an internal service, or to start with.'), () => { w.api.auth = 'none'; w.entities.forEach((e) => { e.access = e.access === 'none' ? 'none' : 'open'; }); })),
      signs && check(t('Anyone may register an account'), w.api.register, (v) => { w.api.register = v; }),
      h('div', { class: 'row2' }, field(t('Version'), input(w.api.version, (v) => { w.api.version = v.trim(); }, { placeholder: 'v1' }), t('Paths start with /api/{version}.', { version: w.api.version || 'v1' }))),
    ];
  }
  if (w.step === 3) {
    const have = modelNames();
    const names = [...have, ...wizardEntities(w).map((e) => e.name)];
    return [
      h('p', { class: 'lead' }, t('A model is one kind of record the app keeps, with its fields, in a table of its own. Start from an example or from nothing.')),
      h('div', { class: 'templates' }, Object.keys(TEMPLATES).map((name) => button({ Shop: t('Shop'), Blog: t('Blog'), Tasks: t('Tasks') }[name] || name, () => {
        w.entities.push(...copy(TEMPLATES[name]).filter((e) => !names.includes(e.name)).map((e) => ({ ...e, domain: '', access: signs ? 'members' : 'open' })));
        redraw();
      }, 'chipbtn')), h('span', { class: 'hint' }, t('adds an example'))),
      have.length ? h('p', { class: 'hint' }, t('Already here: {models}.', { models: t.join(have) })) : '',
      w.entities.map((e, i) => h('div', { class: 'entity-card' },
        h('div', { class: 'entity-top' },
          input(e.name, (v) => { e.name = v.trim(); }, { placeholder: t('Model name, such as Order'), class: 'entity-name', 'aria-label': t('Model name') }),
          input(e.domain, (v) => { e.domain = v.trim(); }, { placeholder: t('domain (optional)'), class: 'entity-domain', 'aria-label': t('Domain') }),
          h('button', { class: 'x', title: t('Remove this model'), onclick: () => { w.entities.splice(i, 1); redraw(); } }, '×')),
        FieldRows(e.fields, redraw, names))),
      button(t('+ Model'), () => { w.entities.push({ name: '', domain: '', fields: [{ name: 'name', type: 'text' }], access: signs ? 'members' : 'open' }); redraw(); }),
      h('p', { class: 'hint' }, t('Every model also gets an id and the times it was created and updated.'), ' ', t('{model} is built in: relate to it for owners and authors.', { model: code('User') })),
    ];
  }
  if (w.step === 4) {
    const added = wizardEntities(w);
    return [
      h('p', { class: 'lead' }, t('A model in the API has a policy, which says who may list, show, create, update and delete its records, and a resource, with a request for each of its forms.')),
      !added.length && h('p', { class: 'hint' }, t('No new models. You can add them on the storyboard.')),
      h('div', { class: 'access-list' }, added.map((e) => h('label', { class: 'access-row' },
        h('span', {}, h('strong', {}, e.name), h('span', { class: 'hint' }, e.access === 'none' ? t('Kept in the database, but not in the API.') : w.pages ? t('Policy · resource and requests · controller · pages') : t('Policy · resource and requests · controller'))),
        select(e.access, accessChoices(signs), (v) => { e.access = v; redraw(); })))),
      h('h3', { class: 'wizard-sub' }, t('Pages')),
      S.state.ui
        ? h('p', { class: 'hint' }, t('The app has its pages already: each model in the API is in them.'))
        : h('div', { class: 'choices' },
          WizardChoice(w.pages, 'pages', t('With pages'), t('A list, a form to create and a record page for each model in the API, in the app’s own navigation, on the shadcn Laravel starter kit. The same as {command}.', { command: code('highlevel add ui') }), () => { w.pages = true; }),
          WizardChoice(!w.pages, 'pages', t('API only'), t('JSON endpoints and no pages of its own. Pages can be turned on later, under Design.'), () => { w.pages = false; })),
    ];
  }
  const plan = wizardPlan(w);
  const lines = w.log.length ? w.log : plan.map(({ label, command }) => ({ label, command, ok: undefined }));
  return [
    h('p', { class: 'lead' }, w.finished ? t('The entries are written, in {folder}.', { folder: code('highlevel/') }) : t('This is what will be written, each with the command that does the same. Nothing here runs or deploys anything.')),
    h('ol', { class: 'plan' }, lines.map((line) => h('li', { class: line.ok === true ? 'ok' : line.ok === false ? 'bad' : line.ok === null ? 'now' : '' },
      h('span', {}, line.label), line.command && h('code', { class: 'plan-cmd' }, line.command)))),
    w.failed && h('div', { class: 'refused' }, h('p', {}, t('That step was refused, and nothing from it was written:')), Problems(w.failed), h('p', {}, t('Go back, change it, and create again. What was already written is kept.'))),
    w.finished && WizardNext(w),
  ];
}

function Wizard() {
  const w = S.wizard;
  const last = w.step === WIZARD_STEPS.length - 1;
  const go = (to) => {
    const wrong = to > w.step ? wizardCheck(w) : null;
    w.problem = wrong;
    if (!wrong) { w.step = to; w.failed = null; if (!w.finished) w.log = []; }
    render();
  };
  return h('div', { class: 'wizard' },
    h('aside', { class: 'wizard-side' },
      h('div', { class: 'brand' }, h('span', { class: 'mark' }, 'highlevel')),
      h('p', { class: 'tagline' }, t('Compose the app. The code is generated.')),
      h('ol', { class: 'wizard-steps' }, WIZARD_STEPS.map(([name, about], i) => h('li', { class: i === w.step ? 'on' : i < w.step ? 'done' : '', onclick: () => { if (i < w.step && !w.running) go(i); } },
        h('span', { class: 'n' }, i < w.step ? '✓' : i + 1), h('span', {}, h('strong', {}, name), h('span', { class: 'hint' }, about))))),
      S.state.project && h('button', { class: 'skip', onclick: leaveWizard }, t('Skip to the project →'))),
    h('main', { class: 'wizard-main' },
      h('div', { class: 'wizard-card' },
        h('span', { class: 'over' }, t('Step {step} of {total}', { step: w.step + 1, total: WIZARD_STEPS.length })),
        h('h1', {}, WIZARD_STEPS[w.step][0]),
        WizardStep(w),
        w.problem && h('div', { class: 'refused' }, h('p', {}, w.problem)),
        h('div', { class: 'wizard-foot' },
          w.step > 0 && !w.finished && button(t('Back'), () => go(w.step - 1), '', { disabled: w.running }),
          h('span', { class: 'grow' }),
          !last && button(t('Continue'), () => go(w.step + 1), 'primary'),
          last && !w.finished && button(w.running ? t('Writing…') : w.failed ? t('Create again') : t('Create the app'), () => runWizard(w), 'primary', { disabled: w.running }),
          last && w.finished && button(t('Open the project'), leaveWizard, 'primary')))));
}
