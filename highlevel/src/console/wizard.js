// The wizard that starts an app, and the agent panel.
'use strict';

// ---------------------------------------------------------------- wizard

const WIZARD_STEPS = [
  ['The app', 'Its name, its language, its time zone and its database.'],
  ['Services', 'The queue, the scheduler and the rest behind it.'],
  ['The API', 'How the app is reached and who signs in.'],
  ['Models', 'The records the app keeps.'],
  ['Policies and pages', 'Who may use each model, and whether the app has pages.'],
  ['Create', 'Write the entries, then make the app around them.'],
];

const LANG_ABOUT = {
  php: 'Laravel itself.',
  go: 'Laravel for Go: the same app, generated in Go.',
  rust: 'Laravel for Rust: the same app, generated in Rust.',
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
  render();
  redrawDrawer();
}

const wizardEntities = (w) => w.entities.filter((e) => (e.name || '').trim());

function wizardCheck(w) {
  if (w.step === 0 && !/^[a-z][a-z0-9_]*$/.test(w.app.name)) return 'Name the app in lowercase letters, digits and underscores, such as shop.';
  if (w.step === 3) {
    const seen = new Set(modelNames());
    for (const e of wizardEntities(w)) {
      if (!/^[A-Z][A-Za-z0-9]*$/.test(e.name)) return 'Name each model with a capitalised word: “' + e.name + '” is not one.';
      if (seen.has(e.name)) return 'There are two models named ' + e.name + '.';
      seen.add(e.name);
      for (const f of e.fields.filter((x) => (x.name || '').trim())) {
        if (isRelation(f) && !f.model) return e.name + '.' + f.name + ' needs the model it relates to.';
        if (f.type === 'enum' && !(f.values || []).length) return e.name + '.' + f.name + ' needs its list of values.';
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
  if (!S.state.project) steps.push({ label: 'Start the project in highlevel/', command: 'highlevel init --name ' + w.app.name + ' --lang ' + w.lang, run: () => tool('init', { name: w.app.name, lang: w.lang }) });
  steps.push({
    label: 'Write the app’s settings: ' + LANGS[w.lang].framework + ', its services and its API',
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
      label: 'Add the ' + (added.length === 1 ? 'model ' : 'models ') + added.map((e) => e.name).join(', '),
      command: added.map((e) => modelPath(e.name, e.domain)).join('  '),
      run: () => createEntities(added.map((e) => ({ ...e, access: 'none' }))),
    });
    for (const e of added) {
      const rules = (ACCESS[e.access] || ACCESS.none).rules;
      if (!rules) continue;
      steps.push({ label: 'Write ' + e.name + '’s policy', command: 'highlevel add policy ' + e.name + ' ' + rules.join(' '), run: () => tool('add_policy', { model: e.name, rules }) });
      steps.push({ label: 'Add ' + e.name + '’s resource to the API, with its requests and controller', command: 'highlevel add resource ' + e.name + ' --api ' + version, run: () => tool('add_resource', { model: e.name, api: version }) });
    }
  }
  if (w.pages && !S.state.ui) steps.push({ label: 'Turn on the pages', command: 'highlevel add ui --api ' + version, run: () => tool('add_ui', { api: version }) });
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
    try { result = await step.run(); } catch (e) { result = { ok: false, text: 'The console is not answering.' }; }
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
      h('h3', { class: 'wizard-sub' }, 'Now make the app around them'),
      h('p', { class: 'para' }, 'The code is generated into ' + l.an + ' app' + (w.pages ? ' made from the shadcn Laravel starter kit (' + l.kit + ')' : '') + '. This folder holds only the entries so far.'),
      MakeApp(w.lang, w.pages),
    ];
  }
  return [
    h('p', { class: 'hint' }, 'Next: review what will be generated and apply it, or start ', code('highlevel dev'), ' to have each change applied as you make it.'),
    w.pages && h('p', { class: 'hint' }, 'The pages are drawn on the shadcn Laravel starter kit (' + l.kit + '), as ', code('highlevel new <name>' + (w.lang === 'php' ? '' : ' --lang ' + w.lang)), ' makes an app. ', code('highlevel doctor'), ' says whether this one has what they need, with the command for what it lacks.'),
  ];
}

function WizardStep(w) {
  const redraw = render;
  const signs = w.api.auth === 'token';
  if (w.step === 0) {
    const l = LANGS[w.lang];
    return [
      h('p', { class: 'lead' }, 'Highlevel keeps an app as a small set of entries in a ', code('highlevel/'), ' folder and generates the code around them. This wizard writes the first ones; the storyboard is where you carry on.'),
      h('div', { class: 'field', role: 'radiogroup', 'aria-label': 'Language' }, h('span', { class: 'field-label' }, 'Language'),
        h('div', { class: 'choices three' }, Object.entries(LANGS).map(([key, x]) => WizardChoice(w.lang === key, 'lang', x.name, LANG_ABOUT[key], () => { w.lang = key; })))),
      AppForm(w.app),
      h('p', { class: 'hint where' }, 'In ', code(S.state.root), madeHere(w.lang)
        ? ' · already ' + l.an + ' app.'
        : ' · not ' + l.an + ' app yet: the entries are written first, and the last step gives the commands that make the app around them.'),
    ];
  }
  if (w.step === 1) return [h('p', { class: 'lead' }, 'Choose what is there. Each can be changed later, and none of them holds a password: those stay in the app’s .env file.'), PrimitivesForm(w.prims)];
  if (w.step === 2) {
    return [
      h('p', { class: 'lead' }, 'Everything the app does is reached through a versioned API. The tables and forms on the storyboard are drawn from its resources and requests.'),
      h('div', { class: 'choices' },
        WizardChoice(signs, 'auth', 'People sign in', 'Each request carries a token. The API gets endpoints to sign in and out, and policies can speak of signed-in users, roles and owners.', () => { w.api.auth = 'token'; }),
        WizardChoice(!signs, 'auth', 'No sign-in', 'Anyone who can reach the API can use what is open. For an internal service, or to start with.', () => { w.api.auth = 'none'; w.entities.forEach((e) => { e.access = e.access === 'none' ? 'none' : 'open'; }); })),
      signs && check('Anyone may register an account', w.api.register, (v) => { w.api.register = v; }),
      h('div', { class: 'row2' }, field('Version', input(w.api.version, (v) => { w.api.version = v.trim(); }, { placeholder: 'v1' }), 'Paths start with /api/' + (w.api.version || 'v1') + '.')),
    ];
  }
  if (w.step === 3) {
    const have = modelNames();
    const names = [...have, ...wizardEntities(w).map((e) => e.name)];
    return [
      h('p', { class: 'lead' }, 'A model is one kind of record the app keeps, with its fields, in a table of its own. Start from an example or from nothing.'),
      h('div', { class: 'templates' }, Object.keys(TEMPLATES).map((name) => button(name, () => {
        w.entities.push(...copy(TEMPLATES[name]).filter((e) => !names.includes(e.name)).map((e) => ({ ...e, domain: '', access: signs ? 'members' : 'open' })));
        redraw();
      }, 'chipbtn')), h('span', { class: 'hint' }, 'adds an example')),
      have.length ? h('p', { class: 'hint' }, 'Already here: ' + have.join(', ') + '.') : '',
      w.entities.map((e, i) => h('div', { class: 'entity-card' },
        h('div', { class: 'entity-top' },
          input(e.name, (v) => { e.name = v.trim(); }, { placeholder: 'Model name, such as Order', class: 'entity-name', 'aria-label': 'Model name' }),
          input(e.domain, (v) => { e.domain = v.trim(); }, { placeholder: 'domain (optional)', class: 'entity-domain', 'aria-label': 'Domain' }),
          h('button', { class: 'x', title: 'Remove this model', onclick: () => { w.entities.splice(i, 1); redraw(); } }, '×')),
        FieldRows(e.fields, redraw, names))),
      button('+ Model', () => { w.entities.push({ name: '', domain: '', fields: [{ name: 'name', type: 'text' }], access: signs ? 'members' : 'open' }); redraw(); }),
      h('p', { class: 'hint' }, 'Every model also gets an id and the times it was created and updated. ', code('User'), ' is built in: relate to it for owners and authors.'),
    ];
  }
  if (w.step === 4) {
    const added = wizardEntities(w);
    return [
      h('p', { class: 'lead' }, 'A model in the API has a policy, which says who may list, show, create, update and delete its records, and a resource, with a request for each of its forms.'),
      !added.length && h('p', { class: 'hint' }, 'No new models. You can add them on the storyboard.'),
      h('div', { class: 'access-list' }, added.map((e) => h('label', { class: 'access-row' },
        h('span', {}, h('strong', {}, e.name), h('span', { class: 'hint' }, e.access === 'none' ? 'Kept in the database, but not in the API.' : 'Policy · resource and requests · controller' + (w.pages ? ' · pages' : ''))),
        select(e.access, accessChoices(signs), (v) => { e.access = v; redraw(); })))),
      h('h3', { class: 'wizard-sub' }, 'Pages'),
      S.state.ui
        ? h('p', { class: 'hint' }, 'The app has its pages already: each model in the API is in them.')
        : h('div', { class: 'choices' },
          WizardChoice(w.pages, 'pages', 'With pages', ['A list, a form to create and a record page for each model in the API, in the app’s own navigation, on the shadcn Laravel starter kit. The same as ', code('highlevel add ui'), '.'], () => { w.pages = true; }),
          WizardChoice(!w.pages, 'pages', 'API only', 'JSON endpoints and no pages of its own. Pages can be turned on later, under Design.', () => { w.pages = false; })),
    ];
  }
  const plan = wizardPlan(w);
  const lines = w.log.length ? w.log : plan.map(({ label, command }) => ({ label, command, ok: undefined }));
  return [
    h('p', { class: 'lead' }, w.finished ? ['The entries are written, in ', code('highlevel/'), '.'] : 'This is what will be written, each with the command that does the same. Nothing here runs or deploys anything.'),
    h('ol', { class: 'plan' }, lines.map((line) => h('li', { class: line.ok === true ? 'ok' : line.ok === false ? 'bad' : line.ok === null ? 'now' : '' },
      h('span', {}, line.label), line.command && h('code', { class: 'plan-cmd' }, line.command)))),
    w.failed && h('div', { class: 'refused' }, h('p', {}, 'That step was refused, and nothing from it was written:'), Problems(w.failed), h('p', {}, 'Go back, change it, and create again. What was already written is kept.')),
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
      h('p', { class: 'tagline' }, 'Compose the app. The code is generated.'),
      h('ol', { class: 'wizard-steps' }, WIZARD_STEPS.map(([name, about], i) => h('li', { class: i === w.step ? 'on' : i < w.step ? 'done' : '', onclick: () => { if (i < w.step && !w.running) go(i); } },
        h('span', { class: 'n' }, i < w.step ? '✓' : i + 1), h('span', {}, h('strong', {}, name), h('span', { class: 'hint' }, about))))),
      S.state.project && h('button', { class: 'skip', onclick: leaveWizard }, 'Skip to the storyboard →')),
    h('main', { class: 'wizard-main' },
      h('div', { class: 'wizard-card' },
        h('span', { class: 'over' }, 'Step ' + (w.step + 1) + ' of ' + WIZARD_STEPS.length),
        h('h1', {}, WIZARD_STEPS[w.step][0]),
        WizardStep(w),
        w.problem && h('div', { class: 'refused' }, h('p', {}, w.problem)),
        h('div', { class: 'wizard-foot' },
          w.step > 0 && !w.finished && button('Back', () => go(w.step - 1), '', { disabled: w.running }),
          h('span', { class: 'grow' }),
          !last && button('Continue', () => go(w.step + 1), 'primary'),
          last && !w.finished && button(w.running ? 'Writing…' : w.failed ? 'Create again' : 'Create the app', () => runWizard(w), 'primary', { disabled: w.running }),
          last && w.finished && button('Open the storyboard', leaveWizard, 'primary')))));
}

// ---------------------------------------------------------------- agent

S.agent = { status: null, events: [], next: 0, running: false, login: null, input: '', checking: false };

async function agentStatus() {
  S.agent.checking = true;
  redrawAgent();
  try { S.agent.status = await api('GET', '/api/agent'); } catch (e) { S.agent.status = null; }
  S.agent.checking = false;
  redrawAgent();
}

function redrawAgent() {
  if (S.drawer && S.drawer.type === 'agent') redrawDrawer();
}

/// Text with the little formatting an answer uses: paragraphs, lists, code.
function Prose(text) {
  const out = [];
  const inline = (line) => line.split(/(`[^`]+`|\*\*[^*]+\*\*)/).map((part) => (part.startsWith('`') && part.length > 2 ? code(part.slice(1, -1)) : part.startsWith('**') && part.length > 4 ? h('strong', {}, part.slice(2, -2)) : part));
  String(text).split(/```[a-z]*\n?/).forEach((block, i) => {
    if (i % 2) { out.push(h('pre', {}, block.replace(/\n$/, ''))); return; }
    for (const para of block.split(/\n{2,}/)) {
      const lines = para.split('\n').filter((l) => l.trim());
      if (!lines.length) continue;
      if (lines.every((l) => /^\s*([-*]|\d+\.)\s+/.test(l))) out.push(h('ul', {}, lines.map((l) => h('li', {}, inline(l.replace(/^\s*([-*]|\d+\.)\s+/, ''))))));
      else out.push(h('p', {}, lines.map((l, k) => [k ? h('br') : '', inline(l.replace(/^#+\s*/, ''))])));
    }
  });
  return out;
}

function AgentLog() {
  const a = S.agent;
  const results = Object.fromEntries(a.events.filter((e) => e.kind === 'result').map((e) => [e.id, e]));
  const brief = (value) => {
    const text = Object.values(value || {}).map((v) => (typeof v === 'string' ? v : JSON.stringify(v))).join(' ');
    return text.length > 70 ? text.slice(0, 70) + '…' : text;
  };
  const rows = a.events.map((e) => {
    if (e.kind === 'user') return h('div', { class: 'msg you' }, e.text);
    if (e.kind === 'text') return h('div', { class: 'msg agent' }, Prose(e.text));
    if (e.kind === 'tool') {
      const r = results[e.id];
      return h('details', { class: 'toolcall ' + (r ? (r.ok ? 'ok' : 'bad') : 'now') },
        h('summary', {}, h('i', { class: 'state' }, r ? (r.ok ? '✓' : '✕') : ''), h('strong', {}, e.name), h('span', { class: 'muted' }, brief(e.input))),
        h('pre', {}, JSON.stringify(e.input, null, 2)), r && h('pre', { class: 'said' }, r.text));
    }
    if (e.kind === 'start' && e.server !== 'connected') return h('div', { class: 'msg note bad' }, 'Highlevel’s tools did not reach the agent (' + e.server + ').');
    if (e.kind === 'done' && !e.ok) return h('div', { class: 'msg note bad' }, e.text || 'The agent stopped.');
    if (e.kind === 'done') return h('div', { class: 'msg note' }, 'Done' + (e.turns ? ' in ' + e.turns + (e.turns === 1 ? ' turn' : ' turns') : '') + (e.ms ? ', ' + Math.round(e.ms / 1000) + ' s' : '') + '.');
    return null;
  });
  if (a.running) rows.push(h('div', { class: 'msg note working' }, h('i', { class: 'spark working' }), 'Working…'));
  return rows;
}

function AgentBar() {
  const a = S.agent;
  return a.running
    ? button('Stop', () => api('POST', '/api/agent/stop'), 'danger')
    : button('Send', sendToAgent, 'primary');
}

async function sendToAgent() {
  const a = S.agent;
  const prompt = a.input.trim();
  if (!prompt || a.running) return;
  const sent = await api('POST', '/api/agent/send', { prompt });
  if (!sent.ok) { toast(sent.text || 'The agent could not be started.', 'bad'); return; }
  a.input = '';
  a.running = true;
  const box = document.querySelector('.agent-input');
  if (box) box.value = '';
  await agentPoll(true);
}

function LoginCard() {
  const a = S.agent;
  const login = a.login || {};
  const text = login.text || '';
  const link = (text.match(/https:\/\/\S+/) || [])[0];
  return h('div', { class: 'connect' },
    h('h4', {}, 'Sign in to Claude'),
    para('The agent is the Claude Code installed on this computer. It signs in itself; Highlevel never sees or stores the sign-in, or any key.'),
    h('div', { class: 'stack' },
      !login.running && button('Sign in with a Claude subscription', async () => { const r = await api('POST', '/api/agent/login'); if (!r.ok) toast(r.text, 'bad'); await agentPoll(true); }, 'primary'),
      login.running && [
        para('Claude Code has opened the sign-in page in your browser. If it did not open, use this link:'),
        link && h('a', { class: 'login-link', href: link, target: '_blank', rel: 'noreferrer' }, link),
        h('div', { class: 'inline' },
          input(a.code || '', (v) => { a.code = v; }, { placeholder: 'Paste the code here, if the page gives you one' }),
          button('Continue', async () => { const r = await api('POST', '/api/agent/login/answer', { text: a.code || '' }); if (!r.ok) toast(r.text, 'bad'); a.code = ''; })),
        button('Cancel', async () => { await api('POST', '/api/agent/login/cancel'); await agentPoll(true); }),
      ],
      login.ok === false && para('The sign-in did not finish. Try again, or run ', code('claude auth login'), ' in a terminal.')),
    h('h4', {}, 'Or use an API key'),
    para('Set ', code('ANTHROPIC_API_KEY'), ' in the terminal before starting Highlevel, and Claude Code uses it. ', a.status && a.status.api_key ? 'One is set, but Claude Code does not accept it as it is.' : 'None is set now.'),
    h('div', { class: 'actions' }, button(a.checking ? 'Checking…' : 'Check again', agentStatus)));
}

DRAWERS.agent = () => {
  const a = S.agent;
  const st = a.status;
  const claude = st && st.claude;
  const providers = h('div', { class: 'providers' },
    h('span', { class: 'provider on' }, 'Claude', claude && claude.signed_in ? h('i', { class: 'dot' }) : ''),
    h('span', { class: 'provider off', title: 'The same panel driving OpenAI’s agent is planned next.' }, 'OpenAI', h('em', {}, 'next')));
  if (!st) return { over: 'Agent', title: 'Connect an agent', body: [providers, para(a.checking ? 'Looking for Claude Code…' : 'The console is not answering.')] };
  if (!claude.installed) {
    return {
      over: 'Agent', title: 'Connect an agent',
      body: [providers,
        h('div', { class: 'connect' },
          h('h4', {}, 'Claude Code is not installed'),
          para('The console’s agent is Claude Code, run on this computer with Highlevel’s operations as its tools. It works with a Claude subscription or an API key.'),
          para('Install it, then check again:'), h('pre', {}, 'npm install -g @anthropic-ai/claude-code'),
          para('If it is installed somewhere unusual, start Highlevel with ', code('HIGHLEVEL_CLAUDE'), ' set to its path.'),
          h('div', { class: 'actions' }, button(a.checking ? 'Checking…' : 'Check again', agentStatus, 'primary')))],
    };
  }
  if (!claude.signed_in) return { over: 'Agent', title: 'Connect an agent', body: [providers, LoginCard()] };
  const ideas = models().length
    ? ['Explain what this app does', 'Who may delete the records of each model?', 'Add an optional phone number to ' + modelNames()[0]]
    : ['Add a Product model with a name, a price and a stock count', 'Set up a small blog: posts and comments'];
  return {
    over: 'Agent',
    title: 'Claude',
    body: [
      providers,
      h('p', { class: 'agent-how' }, claude.version, claude.method ? ' · signed in ' + claude.method : '', ' · ',
        h('button', { class: 'linkbtn', onclick: async () => { await api('POST', '/api/agent/reset'); a.events = []; a.next = 0; a.running = false; redrawAgent(); } }, 'New conversation')),
      h('div', { class: 'agent-log' }, AgentLog(),
        !a.events.length && h('div', { class: 'agent-empty' },
          para('Ask for a change in plain words. The agent makes it with the same operations as this console, so the storyboard changes as it works and every refusal applies to it too.'),
          h('div', { class: 'stack' }, ideas.map((idea) => button(idea, () => { a.input = idea; sendToAgent(); }, 'idea'))))),
    ],
    foot: h('div', { class: 'composer' },
      h('textarea', { class: 'agent-input', rows: '2', placeholder: S.state.project ? 'What should change?' : 'Start a project first.', oninput: (e) => { a.input = e.target.value; }, onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); sendToAgent(); } } }, a.input),
      h('span', { class: 'agent-bar' }, AgentBar())),
    after: (el) => { const log = el.querySelector('.agent-log'); if (log) log.scrollTop = log.scrollHeight; },
  };
};

/// Fetch what the agent has done since last asked, and draw it without
/// disturbing what is being typed.
async function agentPoll(force) {
  const a = S.agent;
  const open = S.drawer && S.drawer.type === 'agent';
  if (!force && !open && !a.running) return;
  let got;
  try { got = await api('GET', '/api/agent/events?after=' + a.next); } catch (e) { return; }
  if (got.next < a.next) { a.events = []; a.next = 0; return; }
  const was = { running: a.running, login: JSON.stringify(a.login) };
  a.events.push(...got.events);
  a.next = got.next;
  a.running = got.running;
  a.login = got.login;
  const signedIn = was.login !== JSON.stringify(a.login) && got.login.ok === true;
  if (signedIn) { await agentStatus(); return; }
  if (!open) { if (was.running !== a.running) render(); return; }
  if (was.login !== JSON.stringify(a.login)) { redrawAgent(); return; }
  if (!got.events.length && was.running === a.running) return;
  const log = document.querySelector('.agent-log');
  const bar = document.querySelector('.agent-bar');
  if (!log || !bar) { redrawAgent(); return; }
  const opened = [...log.querySelectorAll('details')].map((d) => d.open);
  log.replaceChildren(...AgentLog().filter(Boolean));
  [...log.querySelectorAll('details')].forEach((d, i) => { if (opened[i]) d.open = true; });
  log.scrollTop = log.scrollHeight;
  bar.replaceChildren(AgentBar());
  if (was.running !== a.running) render();
}

const openDrawer = open;
open = function (type, more) {
  openDrawer(type, more);
  if (type === 'agent') { agentStatus(); agentPoll(true); }
};

setInterval(agentPoll, 800);
start().then(() => agentPoll(true));
