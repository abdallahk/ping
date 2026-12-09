// The work directory: where a person starts. Highlevel says what it is,
// asks what they will build with, installs what that needs while they
// watch, then lists their projects. Each project opens in the studio on
// its own page: an island, with its own entries, agent and app.
'use strict';

S.hub = null;
S.folder = null;
S.base = '';
S.ws = null;

const STACKS = {
  php: { sub: 'PHP · the real thing', about: 'Laravel itself, with React pages from its starter kit. Every package and tutorial still applies.' },
  go: { sub: 'Go · one binary', about: 'Models, policies, jobs and pages as you know them, compiled to one Go binary.' },
  rust: { sub: 'Rust · one binary, compiler-checked', about: 'The same shape in Rust. The compiler checks the app before it ever runs.' },
};

const DATABASES = [
  ['sqlite', 'SQLite', 'A file in the project: nothing else to run.'],
  ['pgsql', 'PostgreSQL', 'A server you run, or one in the cloud.'],
  ['mysql', 'MySQL', 'A server you run, or one in the cloud.'],
  ['mariadb', 'MariaDB', 'A server you run, or one in the cloud.'],
  ['sqlsrv', 'SQL Server', 'A server you run, or one in the cloud.'],
];

const chosenStack = () => localStorage.getItem('highlevel-stack') || 'php';
/// The agent chosen to build with: claude, opencode, grok, or no.
const chosenAgent = () => {
  const v = localStorage.getItem('highlevel-agent');
  return v === 'no' || v === 'opencode' || v === 'grok' ? v : 'claude';
};
const withAgent = () => chosenAgent() !== 'no';

// ---------------------------------------------------------------- starting

/// The page starts here: a project's console opens on the project; a work
/// directory's on its projects, or on the project its address names.
async function boot() {
  let hub = null;
  try { hub = await hubApi('GET', '/api/hub'); } catch (e) { hub = null; }
  S.hub = hub && hub.mode ? hub : { mode: 'project' };
  const m = location.hash.match(/^#\/p\/([^/]+)/);
  if (S.hub.mode === 'workspace' && m) {
    const folder = decodeURIComponent(m[1]);
    if ((S.hub.projects || []).some((p) => p.folder === folder)) {
      S.folder = folder;
      S.base = '/p/' + encodeURIComponent(folder);
      document.title = folder + ' · Highlevel';
      return openProject();
    }
    history.replaceState(null, '', '/#/');
    setTimeout(() => toast('There is no project called ' + folder + ' in ' + S.hub.folder + '.', 'bad'), 0);
  }
  if (S.hub.mode === 'workspace') return openWorkspace();
  return openProject();
}

async function openProject() {
  S.route = routeFrom(location.hash);
  const sec = currentSection();
  S.view = sec.view || sec.id;
  S.viewWas = S.view;
  await start();
  if (!S.state) return;
  // The agent is docked from the start: what it is, and what it said before this page.
  await agentStatus();
  agentPoll(true);
  // What was asked of the agent when the project was made: once the app is
  // made, the making page hands it over; with nothing to make, now.
  if (S.folder && sessionStorage.getItem('highlevel-describe:' + S.folder) && sessionStorage.getItem('highlevel-making') !== S.folder) afterMade();
}

/// The work directory's own pages.
function openWorkspace() {
  if (!S.ws) {
    S.ws = { setup: null, log: { run: null, lines: [], next: 0, running: false, ok: null, key: null }, queue: savedQueue(), form: null };
    // What is installing is read before the tools are drawn, so that a reload
    // mid-install draws it installing, not missing; then installs queued
    // before the reload carry on: after the one that runs, or now.
    setupPoll(true).then(loadSetup).then(() => nextInstall());
    setInterval(workspacePoll, 2500);
    setInterval(setupPoll, 700);
  }
  document.title = 'Highlevel';
  renderWorkspace();
}

window.addEventListener('hashchange', () => { if (S.ws && !S.state) renderWorkspace(); });

async function loadSetup() {
  S.ws.setup = null;
  try { S.ws.setup = await hubApi('GET', '/api/setup'); } catch (e) { S.ws.setup = { tools: [], stacks: [], failed: true }; }
  // The welcome shows nothing of it: it is not drawn again while it comes in.
  if (!S.state && workspaceScreen() !== 'welcome') renderWorkspace();
  if (S.ws.form && S.ws.drawForm && document.querySelector('.modal')) S.ws.drawForm();
}

/// Which of the work directory's pages the address is on.
function workspaceScreen() {
  const [first, second] = location.hash.replace(/^#\/?/, '').split('/');
  if (first === 'welcome') return 'welcome';
  if (first === 'setup') return second === 'tools' ? 'tools' : 'stack';
  if (first === 'new') return 'new';
  if (!localStorage.getItem('highlevel-welcomed') && !(S.hub.projects || []).length) return 'welcome';
  return 'projects';
}

function renderWorkspace() {
  const screen = workspaceScreen();
  root.className = 'ws ws-' + screen;
  const page = { welcome: Welcome, stack: StackStep, tools: ToolsStep, projects: ProjectsPage, new: ProjectsPage }[screen]();
  // A page comes in once; drawn again as things change, it stays still.
  if (S.ws.shown !== (screen === 'new' ? 'projects' : screen)) page.classList.add('enter');
  S.ws.shown = screen === 'new' ? 'projects' : screen;
  root.replaceChildren(WorkspaceTop(screen), page);
  // The level lines: full behind the welcome, quieter behind the steps, glowing in the stack chosen.
  const glow = STACK_GLOW[screen === 'tools' ? toolsStack() : chosenStack()];
  const field = { welcome: { strength: 1, mode: 0, tint: null }, stack: { strength: 0.8, mode: 1, tint: glow }, tools: { strength: 0.45, mode: 1, tint: glow } }[screen];
  if (field) Field.show(field); else Field.hide();
  if (screen === 'new') openNewProject(); else closeNewProject();
  const log = root.querySelector('.setup-log');
  if (log) log.scrollTop = log.scrollHeight;
}

function WorkspaceTop(screen) {
  const steps = screen === 'stack' || screen === 'tools';
  return h('header', { class: 'ws-top' },
    h('a', { class: 'ws-brand', href: '/#/' }, h('span', { class: 'mark' }), h('strong', {}, 'Highlevel'), h('span', { class: 'ws-version' }, S.hub.version || '')),
    steps && h('ol', { class: 'ws-steps' },
      [['stack', 'Your stack'], ['tools', 'Its tools'], ['projects', 'Your first project']].map(([key, label], i) => h('li', { class: key === screen ? 'on' : (key === 'stack' && screen === 'tools') ? 'done' : '' }, h('i', {}, (key === 'stack' && screen === 'tools') ? Icon('Check') : String(i + 1)), label))),
    h('div', { class: 'ws-top-end' },
      h('a', { class: 'btn ghost small', href: '/#/setup/tools', title: 'Tools on this computer' }, Icon('Box'), 'Tools'),
      GitHubStar(),
      SoundToggle(),
      h('div', { class: 'seg-control small', role: 'group', 'aria-label': 'Appearance' }, THEMES.map(([key, label, icon]) => h('button', { class: key === theme() ? 'on' : '', title: label, 'aria-label': label, onclick: () => { setTheme(key); renderWorkspace(); } }, Icon(icon))))));
}

// ---------------------------------------------------------------- welcome

/// One entry, as Highlevel keeps it, and what the plan for it says.
const SAMPLE_ENTRY = `{
  "kind": "model",
  "name": "Booking",
  "fields": [
    {"name": "member", "type": "belongs_to", "model": "Member"},
    {"name": "status", "type": "enum",
     "values": ["booked", "attended", "cancelled"]},
    {"name": "starts_at", "type": "datetime"}
  ]
}`;

const SAMPLE_PLAN = [
  ['+', 'app/Models/', 'Booking.php'],
  ['+', 'app/Policies/', 'BookingPolicy.php'],
  ['+', 'app/Http/Controllers/Api/V1/', 'BookingController.php'],
  ['+', 'app/Http/Resources/Api/V1/', 'BookingResource.php'],
  ['+', 'database/factories/', 'BookingFactory.php'],
  ['+', 'tests/Feature/Highlevel/Api/V1/', 'BookingTest.php'],
  ['~', 'create table ', 'bookings'],
  ['~', 'add ', 'GET POST PATCH DELETE /api/v1/bookings'],
];

/// JSON, its keys, strings and words told apart.
function jsonLines(text) {
  const out = [];
  const re = /("(?:[^"\\]|\\.)*")(\s*:)?|([{}[\],])|(\b(?:true|false|null)\b|-?\d+(?:\.\d+)?)/g;
  let at = 0;
  let m;
  while ((m = re.exec(text))) {
    if (m.index > at) out.push(text.slice(at, m.index));
    if (m[1]) out.push(h('span', { class: m[2] ? 'j-key' : 'j-str' }, m[1]), m[2] || '');
    else if (m[3]) out.push(h('span', { class: 'j-punct' }, m[3]));
    else out.push(h('span', { class: 'j-word' }, m[4]));
    at = re.lastIndex;
  }
  out.push(text.slice(at));
  return out;
}

function Welcome() {
  const go = () => { localStorage.setItem('highlevel-welcomed', 'yes'); location.hash = '#/setup'; };
  const point = (n, head, text) => h('li', {}, h('span', { class: 'point-n' }, n), h('div', {}, h('strong', {}, head), h('p', {}, text)));
  return h('main', { class: 'ws-page welcome', onkeydown: (e) => { if (e.key === 'Enter' && e.target === document.body) go(); } },
    h('div', { class: 'welcome-inner' },
      h('div', { class: 'welcome-copy' },
        h('h1', {}, 'Describe it high level.', h('br'), h('span', { class: 'h1-low' }, 'Get plain Laravel.')),
        h('p', { class: 'lead' }, 'Write your models, rules and pages as short JSON entries. Highlevel generates the app you would have written by hand, and keeps it in step as the entries change.'),
        h('ol', { class: 'points' },
          point('01', 'Short entries in', 'Write them, build them in the console, or tell the agent in a sentence.'),
          point('02', 'Ordinary code out', 'Laravel in PHP, or Laravel’s shape as one Go or Rust binary. It is yours to read and change.'),
          point('03', 'A plan in between', 'Every change is checked and shown before it is written.')),
        h('div', { class: 'welcome-actions' },
          button(['Choose a stack', Icon('ArrowRight')], go, 'primary big'),
          h('a', { class: 'btn ghost big', href: '/#/', onclick: () => localStorage.setItem('highlevel-welcomed', 'yes') }, 'Open my projects')),
        h('p', { class: 'welcome-where' }, 'Projects live in ', h('code', {}, S.hub.root))),
      h('figure', { class: 'welcome-sample', 'aria-label': 'An entry, and what Highlevel writes from it' },
        h('div', { class: 'sample-pane sample-entry' },
          h('div', { class: 'sample-tab' }, h('span', { class: 'muted' }, 'highlevel/models/'), 'Booking.json'),
          h('pre', {}, jsonLines(SAMPLE_ENTRY))),
        h('div', { class: 'sample-join', 'aria-hidden': 'true' }, h('i'), h('span', {}, 'plans to write'), h('i')),
        h('div', { class: 'sample-pane sample-plan' },
          h('div', { class: 'sample-tab' }, h('span', { class: 'prompt' }, '$'), 'highlevel plan'),
          h('ul', {}, SAMPLE_PLAN.map(([sign, dir, name], i) => h('li', { class: sign === '+' ? 'add' : 'db', style: '--i:' + i },
            h('b', {}, sign === '+' ? '+' : '·'), h('span', { class: 'muted' }, dir), name)))),
        h('figcaption', {}, 'A Booking entry, and the plan for it. Nothing is written until you apply.'))));
}

// ---------------------------------------------------------------- your stack

function stackInfo(key) {
  const setup = S.ws.setup;
  return setup && (setup.stacks || []).find((s) => s.key === key);
}

/// What a stack still needs, by name: nothing when all is installed.
function missingFor(keys) {
  const setup = S.ws.setup;
  if (!setup || !setup.tools) return null;
  const wanted = new Set((setup.stacks || []).filter((s) => keys.includes(s.key)).flatMap((s) => s.needs));
  return setup.tools.filter((t) => wanted.has(t.key) && !t.ok);
}

/// The colour each stack lights the page in.
const STACK_GLOW = { php: '#8a8fe0', go: '#00add8', rust: '#f05a24' };
const STACK_RUNS = { php: 'php artisan serve', go: 'one Go binary', rust: 'one Rust binary' };

/// A card is lit, faintly, where the pointer is. Its style changes a frame
/// later: changed in the move itself, a click that follows at once would go
/// to the grid behind it.
function lightCard(e) {
  const el = e.currentTarget;
  const { clientX, clientY } = e;
  if (el.lightAsked) return;
  el.lightAsked = true;
  requestAnimationFrame(() => {
    el.lightAsked = false;
    const r = el.getBoundingClientRect();
    el.style.setProperty('--mx', ((clientX - r.left) / r.width * 100).toFixed(1) + '%');
    el.style.setProperty('--my', ((clientY - r.top) / r.height * 100).toFixed(1) + '%');
  });
}

function StackStep() {
  const stack = chosenStack();
  const pick = (key, e) => {
    localStorage.setItem('highlevel-stack', key);
    const r = e && e.currentTarget.getBoundingClientRect();
    if (r) Field.ring(r.left + r.width / 2, r.top + r.height / 2, 1.8);
    Field.tint(STACK_GLOW[key]);
    renderWorkspace();
  };
  const needs = (key) => {
    const info = stackInfo(key);
    const setup = S.ws.setup;
    if (!info || !setup) return '…';
    return info.needs.map((n) => (setup.tools.find((t) => t.key === n) || { name: n }).name).join(', ');
  };
  const state = (keys) => {
    const missing = missingFor(keys);
    if (!missing) return h('span', { class: 'stack-state muted' }, Icon('LoaderCircle', 'spin'), 'Checking this computer');
    return missing.length
      ? h('span', { class: 'stack-state warn' }, h('i', { class: 'dot' }), 'Needs ' + missing.map((t) => t.name).join(', '))
      : h('span', { class: 'stack-state ok' }, h('i', { class: 'dot' }), 'Ready on this computer');
  };
  return h('main', { class: 'ws-page step' },
    h('div', { class: 'step-inner wide' },
      h('h1', {}, 'Pick where your first app runs.'),
      h('p', { class: 'lead' }, 'The same entries build all three, and a conformance suite holds them to the same behaviour. This sets your default, and each project can choose its own.'),
      h('div', { class: 'stack-cards', role: 'radiogroup', 'aria-label': 'Language' }, ['php', 'go', 'rust'].map((key, i) => {
        const l = LANGS[key];
        const on = key === stack;
        return h('button', { class: 'stack-card' + (on ? ' on' : ''), role: 'radio', 'aria-checked': String(on), style: '--glow:' + STACK_GLOW[key] + ';--n:' + i, 'data-stack': key,
          onclick: (e) => pick(key, e), onpointermove: lightCard },
          h('span', { class: 'stack-shine', 'aria-hidden': 'true' }),
          Mark(key, 'stack-ghost'),
          h('div', { class: 'stack-top' },
            h('span', { class: 'stack-logo' }, Mark(key)),
            h('span', { class: 'stack-check', 'aria-hidden': 'true' }, Icon('Check'))),
          h('strong', { class: 'stack-name' }, l.framework),
          h('span', { class: 'stack-sub' }, STACKS[key].sub),
          h('p', {}, STACKS[key].about),
          h('dl', { class: 'stack-facts' },
            h('div', {}, h('dt', {}, 'Runs as'), h('dd', {}, STACK_RUNS[key])),
            h('div', {}, h('dt', {}, 'Needs'), h('dd', {}, needs(key)))),
          state([key]));
      })),
      AgentPick(),
      h('div', { class: 'step-actions' },
        h('a', { class: 'btn ghost', href: '/#/welcome' }, 'Back'),
        button(['Continue', Icon('ArrowRight')], () => { location.hash = '#/setup/tools'; }, 'primary'))));
}

/// The agents to build with: each one's mark, and the setup stack that installs it.
const AGENTS = [
  ['claude', 'Claude Code', 'Signs in with your Claude account.', 'agent'],
  ['opencode', 'OpenCode', 'Open source, with the model provider you choose.', 'agent-opencode'],
  ['grok', 'Grok Build', 'xAI’s agent, with Cursor’s harness underneath. Signs in with your Grok account.', 'agent-grok'],
];

/// An agent's mark, where there is one drawn free to use, or a terminal's.
const agentMark = (key) => (MARKS[key] ? Mark(key) : Icon('Terminal', 'agent-term'));

/// The agent to build with: optional, and installed with the rest of the stack.
function AgentPick() {
  const chosen = chosenAgent();
  const choose = (key) => { localStorage.setItem('highlevel-agent', key); renderWorkspace(); };
  const offered = (stack) => !S.ws.setup || (S.ws.setup.stacks || []).some((s) => s.key === stack);
  const state = (stack) => {
    const missing = missingFor([stack]);
    if (!missing) return '';
    return missing.length ? h('span', { class: 'stack-state warn' }, h('i', { class: 'dot' }), 'Installed next') : h('span', { class: 'stack-state ok' }, h('i', { class: 'dot' }), 'Ready');
  };
  return h('section', { class: 'agent-pick' },
    h('header', { class: 'agent-pick-head' },
      h('h2', {}, 'Add an agent'), h('span', { class: 'rec' }, 'Optional, recommended'),
      h('p', {}, 'It works through Highlevel’s checked operations. Each run comes back as a change set you can apply or undo.')),
    h('div', { class: 'agent-options', role: 'radiogroup', 'aria-label': 'Agent' },
      AGENTS.map(([key, name, line, stack]) => {
        const soon = !offered(stack);
        const on = !soon && chosen === key;
        return h('button', { type: 'button', role: 'radio', 'aria-checked': String(on), class: 'agent-option' + (on ? ' on' : '') + (soon ? ' soon' : ''), disabled: soon, onclick: () => choose(key) },
          h('span', { class: 'agent-option-mark' }, agentMark(key)),
          h('span', { class: 'agent-option-text' }, h('strong', {}, name, soon && h('span', { class: 'soon-tag' }, 'Soon')), h('span', {}, line)),
          !soon && state(stack));
      }),
      h('button', { type: 'button', role: 'radio', 'aria-checked': String(chosen === 'no'), class: 'agent-option none' + (chosen === 'no' ? ' on' : ''), onclick: () => choose('no') },
        h('span', { class: 'agent-option-mark' }, Icon('X')),
        h('span', { class: 'agent-option-text' }, h('strong', {}, 'Skip for now'), h('span', {}, 'No agent. The console and CLI do the same work by hand, and you can add one later.')))));
}

// ---------------------------------------------------------------- its tools

/// Setup opened for a project, from its making page: its language, and its folder to go back to.
function setupFor() {
  const [first, second, lang, folder] = location.hash.replace(/^#\/?/, '').split('/');
  return first === 'setup' && second === 'tools' && LANGS[lang] ? { lang, folder: folder ? decodeURIComponent(folder) : '' } : null;
}
const toolsStack = () => (setupFor() || {}).lang || chosenStack();
const stackKeys = () => [toolsStack(), ...(withAgent() ? [(AGENTS.find((a) => a[0] === chosenAgent()) || AGENTS[0])[3]] : [])];

function ToolsStep() {
  const setup = S.ws.setup;
  const log = S.ws.log;
  const keys = stackKeys();
  const missing = missingFor(keys);
  const busy = log.running || S.ws.queue.length > 0;
  const installable = (missing || []).filter((t) => t.install);
  const l = LANGS[toolsStack()];
  const done = missing && !missing.length;
  const back = setupFor() && setupFor().folder;
  const project = back && ((S.hub.projects || []).find((p) => p.folder === back) || { name: back });
  const head = !setup ? 'Checking this machine…'
    : done ? l.framework + ' is ready on this machine'
      : 'Install what ' + l.framework + ' needs';
  return h('main', { class: 'ws-page step tools-step' },
    h('div', { class: 'step-inner wide' },
      h('h1', {}, head),
      h('p', { class: 'lead' }, !setup ? 'Looking for each tool and its version.' : done ? 'Every tool it needs is installed. Your first project is next.'
        : setup.os === 'windows' ? 'Each tool comes from its official installer, and every line is shown as it runs. Some install with winget, and Windows asks to allow them: if an install seems to wait, look for its prompt behind this window.'
          : 'Each tool comes from its official installer and goes in your home folder, with no administrator password, and every line is shown as it runs.'),
      !setup ? h('div', { class: 'tools-card loading' }, [0, 1, 2, 3].map(() => h('div', { class: 'tool-row skeleton' }, h('i'), h('span'), h('span'))))
        : h('div', { class: 'tools-card' },
          h('div', { class: 'tools-card-head' },
            h('span', { class: 'muted' }, setup.os ? 'On ' + ({ macos: 'macOS', linux: 'Linux', windows: 'Windows' }[setup.os] || setup.os) : ''),
            h('div', { class: 'grow' }),
            button([Icon('RefreshCw'), 'Check again'], () => loadSetup(), 'small ghost', { disabled: busy }),
            installable.length > 0 && button(busy ? [Icon('LoaderCircle', 'spin'), 'Installing…'] : [Icon('Download'), installable.length === 1 ? 'Install it' : 'Install all ' + installable.length], () => installTools(installable.map((t) => t.key)), 'primary small', { disabled: busy })),
          h('ul', { class: 'tool-rows' }, setup.tools.filter((t) => (setup.stacks || []).some((s) => keys.includes(s.key) && s.needs.includes(t.key))).map((t) => ToolRowWs(t, busy)))),
      (log.running || log.lines.length > 0) && SetupLog(),
      h('div', { class: 'step-actions' },
        back
          ? button([Icon('ArrowLeft'), 'Back to ' + projectTitle(project.name || back)], () => location.assign('/#/p/' + encodeURIComponent(back)), done ? 'primary' : 'ghost')
          : [h('a', { class: 'btn ghost', href: '/#/setup' }, 'Back'),
            button(done ? ['On to projects', Icon('ArrowRight')] : 'Continue without them', () => { localStorage.setItem('highlevel-welcomed', 'yes'); location.hash = '#/'; }, done ? 'primary' : 'ghost')])));
}

function ToolRowWs(t, busy) {
  const now = S.ws.log.running && S.ws.log.key === t.key;
  const queued = S.ws.queue.includes(t.key);
  return h('li', { class: 'tool-row ' + (t.ok ? 'ok' : now ? 'now' : 'missing') },
    h('i', { class: 'tool-state' }, t.ok ? Icon('Check') : now ? Icon('LoaderCircle', 'spin') : queued ? Icon('Clock') : Icon('X')),
    h('div', { class: 'grow' },
      h('div', { class: 'tool-name' }, h('strong', {}, t.name), t.need && h('span', { class: 'muted' }, t.need + ' or later')),
      h('span', { class: 'muted' }, t.about),
      !t.ok && t.problem && h('p', { class: 'tool-problem' }, About(t.problem)),
      !t.ok && t.install && h('details', { class: 'tool-script' }, h('summary', {}, 'What runs'), h('pre', { class: 'code' }, t.install.script), t.install.note && h('p', { class: 'muted' }, t.install.note))),
    h('span', { class: 'tool-version' }, t.ok ? t.version : now ? 'Installing' : queued ? 'Waiting' : (t.version || 'Not installed')),
    !t.ok && (t.install
      ? button('Install', () => installTools([t.key]), 'small', { disabled: busy })
      : h('a', { class: 'btn small', href: t.link, target: '_blank', rel: 'noreferrer' }, 'How to', Icon('ExternalLink'))));
}

function SetupLog() {
  const log = S.ws.log;
  const tool = S.ws.setup && S.ws.setup.tools.find((t) => t.key === log.key);
  const label = tool ? tool.name : 'Setup';
  return h('div', { class: 'terminal-frame setup-frame' },
    h('div', { class: 'terminal-bar' }, h('i'), h('i'), h('i'),
      h('span', {}, log.running ? 'Installing ' + label : log.ok ? label + ' installed' : log.ok === false ? label + ' was not installed' : label),
      log.running && h('button', { class: 'terminal-stop', onclick: () => hubApi('POST', '/api/setup/stop') }, 'Stop')),
    h('pre', { class: 'make-log terminal setup-log', 'aria-live': 'polite' }, SetupLines()),
    !log.running && log.still && h('div', { class: 'make-trouble setup-still', role: 'note' }, Icon('CircleAlert'), h('div', { class: 'grow' }, h('strong', {}, label + ' is still not ready'), h('p', {}, About(log.still)))));
}

const SetupLines = () => S.ws.log.lines.map((line) => (/^(==> |\$ )/.test(line) ? h('strong', {}, line + '\n') : line + '\n'));

/// Install tools one after the other: each waits for the one before, and
/// one that another's installer brought along is not installed twice.
function installTools(keys) {
  setQueue(keys.slice());
  nextInstall();
}

/// The installs still to come, kept for this tab: a reload carries on with them.
function setQueue(keys) {
  S.ws.queue = keys;
  if (keys.length) sessionStorage.setItem('highlevel-install-queue', JSON.stringify(keys));
  else sessionStorage.removeItem('highlevel-install-queue');
}

function savedQueue() {
  try {
    const keys = JSON.parse(sessionStorage.getItem('highlevel-install-queue') || '[]');
    return Array.isArray(keys) ? keys.filter((k) => typeof k === 'string') : [];
  } catch (e) {
    return [];
  }
}

async function nextInstall() {
  // One install at a time: none while one runs, or while the next is being started.
  if (S.ws.log.running || S.ws.starting) return;
  S.ws.starting = true;
  try {
    while (S.ws.queue.length) {
      const key = S.ws.queue[0];
      const tool = S.ws.setup && S.ws.setup.tools.find((t) => t.key === key);
      if (tool && tool.ok) { setQueue(S.ws.queue.slice(1)); continue; }
      let r;
      try { r = await hubApi('POST', '/api/setup/install', { tool: key }); } catch (e) { r = { ok: false, text: 'The console did not answer, so ' + (tool ? tool.name : key) + ' was not installed.' }; }
      if (!r.ok) { setQueue([]); toast(r.text, 'bad'); renderWorkspace(); return; }
      setQueue(S.ws.queue.slice(1));
      S.ws.log.running = true;
      S.ws.log.key = key;
      renderWorkspace();
      setupPoll(true);
      return;
    }
    renderWorkspace();
  } finally {
    S.ws.starting = false;
  }
}

async function setupPoll(force) {
  const log = S.ws && S.ws.log;
  if (!log || (!force && !log.running)) return;
  const from = log.next;
  let got;
  try { got = await hubApi('GET', '/api/setup/log?after=' + from); } catch (e) { return; }
  if (!got || got.next === undefined || from !== log.next) return;
  if (got.run !== log.run) {
    log.run = got.run; log.lines = []; log.next = 0;
    try { got = await hubApi('GET', '/api/setup/log?after=0'); } catch (e) { return; }
    if (log.next !== 0 || log.lines.length) return;
  }
  const was = log.running;
  log.lines.push(...got.lines);
  log.next = got.next;
  log.running = got.running;
  log.ok = got.ok;
  log.still = got.still || null;
  log.key = got.key || log.key;
  if (was && !log.running) {
    Sound.play(log.ok ? 'done' : 'error');
    await loadSetup();
    if (log.ok && S.ws.queue.length) nextInstall();
    else {
      if (!log.ok) setQueue([]);
      if (!S.state) renderWorkspace();
    }
    return;
  }
  if (was !== log.running) { if (!S.state) renderWorkspace(); return; }
  const el = document.querySelector('.setup-log');
  if (el) {
    const atEnd = el.scrollTop + el.clientHeight >= el.scrollHeight - 12;
    el.replaceChildren(...SetupLines());
    if (atEnd) el.scrollTop = el.scrollHeight;
  }
}

// ---------------------------------------------------------------- projects

/// A time, as long ago as it was.
function ago(secs) {
  if (!secs) return '';
  const s = Math.max(0, Math.round(Date.now() / 1000 - secs));
  if (s < 60) return 'just now';
  if (s < 3600) return Math.floor(s / 60) + ' min ago';
  if (s < 86400) return Math.floor(s / 3600) + ' h ago';
  if (s < 86400 * 30) return Math.floor(s / 86400) + (s < 86400 * 2 ? ' day ago' : ' days ago');
  return new Date(secs * 1000).toLocaleDateString();
}

/// A project's name as a person reads it: `yoga_studio` is Yoga Studio.
const projectTitle = (name) => String(name || '').split('_').filter(Boolean).map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(' ');

const DB_NAMES = Object.fromEntries(DATABASES.map(([key, name]) => [key, name]));

function ProjectsPage() {
  const list = S.hub.projects || [];
  const missing = missingFor(stackKeys());
  return h('main', { class: 'ws-page projects-page' },
    h('div', { class: 'projects-inner' },
      h('header', { class: 'projects-head' },
        h('div', {}, h('h1', {}, 'Projects'), h('p', { class: 'muted' }, Icon('FolderOpen'), h('code', {}, S.hub.root))),
        button([Icon('Plus'), 'New project'], () => { location.hash = '#/new'; }, 'primary')),
      missing && missing.length > 0 && h('div', { class: 'banner warn' }, Icon('TriangleAlert'),
        h('div', { class: 'grow' }, h('strong', {}, 'Not everything ' + LANGS[chosenStack()].framework + ' needs is installed'), h('span', {}, 'Missing: ' + missing.map((t) => t.name).join(', ') + '.')),
        h('a', { class: 'btn small', href: '/#/setup/tools' }, 'Install them')),
      list.length
        ? h('div', { class: 'project-grid' }, list.map(ProjectCard), h('button', { class: 'project-card add', onclick: () => { location.hash = '#/new'; } }, Icon('Plus'), h('span', {}, 'New project')))
        : h('div', { class: 'projects-empty' },
          h('div', { class: 'empty-art' }, Icon('FolderPlus')),
          h('h2', {}, 'No projects yet'),
          h('p', { class: 'muted' }, 'A project is one app in one folder, with its own entries, code, database and agent. Nothing is shared between projects.'),
          button([Icon('Plus'), 'New project'], () => { location.hash = '#/new'; }, 'primary big'))));
}

function ProjectCard(p) {
  const kinds = p.kinds || {};
  const l = LANGS[p.lang] || LANGS.php;
  const n = (count, one, many) => count + ' ' + (count === 1 ? one : many);
  return h('a', { class: 'project-card', href: '/#/p/' + encodeURIComponent(p.folder) },
    h('div', { class: 'project-card-top' },
      h('span', { class: 'proj-lang lang-' + p.lang }, Mark(p.lang), l.name),
      p.making ? h('span', { class: 'pstate now' }, Icon('LoaderCircle', 'spin'), 'Making') : p.agent ? h('span', { class: 'pstate now' }, h('i', { class: 'spark working' }), 'Agent working')
        : p.made ? h('span', { class: 'pstate ok' }, h('i', { class: 'dot' }), 'Made')
        : p.unfinished ? h('span', { class: 'pstate warn', title: p.unfinished.done + ' of ' + p.unfinished.total + ' steps done' }, h('i', { class: 'dot' }), 'Not finished')
        : h('span', { class: 'pstate' }, 'Not made yet')),
    h('strong', { class: 'project-name' }, projectTitle(p.name || p.folder)),
    h('span', { class: 'project-meta' }, l.framework, h('span', { class: 'dot-sep' }), DB_NAMES[p.database] || p.database),
    h('div', { class: 'project-counts' },
      h('span', {}, Icon('Database'), n(kinds.model || 0, 'model', 'models')),
      h('span', {}, Icon('AppWindow'), n(kinds.page || 0, 'page', 'pages')),
      h('span', {}, Icon('Clock'), n(kinds.job || 0, 'job', 'jobs'))),
    h('span', { class: 'project-when muted' }, p.folder, h('span', { class: 'dot-sep' }), ago(p.modified)));
}

/// The projects as they are now: making, the agent at work, and new ones.
async function workspacePoll() {
  if (!S.ws || S.state || document.hidden) return;
  const screen = workspaceScreen();
  if (screen !== 'projects' && screen !== 'new') return;
  let hub;
  try { hub = await hubApi('GET', '/api/hub'); } catch (e) { return; }
  if (JSON.stringify(hub.projects) === JSON.stringify(S.hub.projects)) return;
  S.hub = hub;
  const grid = root.querySelector('.projects-page');
  if (grid) grid.replaceWith(ProjectsPage());
}

// ---------------------------------------------------------------- a new project

/// What the folder of a project with this name is called, as the server
/// makes it (`wizard::app_name`): accents taken off, a run of capitals one
/// word (CRM is crm, HTTPServer is http_server).
const projectFolder = (name) => String(name).trim()
  .normalize('NFKD').replace(/[\u0300-\u036f]/g, '').replace(/ß/g, 'ss').replace(/æ/g, 'ae').replace(/Æ/g, 'Ae').replace(/œ/g, 'oe').replace(/Œ/g, 'Oe').replace(/[øØłŁđĐı]/g, (c) => ({ ø: 'o', Ø: 'O', ł: 'l', Ł: 'L', đ: 'd', Đ: 'D', ı: 'i' })[c])
  .replace(/([a-z0-9])([A-Z])/g, '$1 $2').replace(/([A-Z])([A-Z][a-z])/g, '$1 $2')
  .toLowerCase().split(/[^a-z0-9]+/).filter(Boolean).join('_');

function openNewProject() {
  if (document.querySelector('.modal-shade')) return;
  const missing = (lang) => missingFor([lang]) || [];
  // Until Setup has looked, no stack is said to be ready, and Generate is not ticked for one that is not.
  const checked = () => !!(S.ws.setup && !S.ws.setup.failed);
  if (!S.ws.form) {
    const lang = chosenStack();
    S.ws.form = { name: '', lang, database: 'sqlite', pages: true, admin: '', describe: '', make: checked() ? !missing(lang).length : null, error: null, busy: false };
  }
  const f = S.ws.form;
  const close = () => { location.hash = '#/'; };
  const draw = () => {
    // Its insides only: the dialog itself stays, and does not come in again.
    const box = document.querySelector('.modal');
    if (box) box.replaceChildren(...Modal().childNodes);
  };
  const submit = async () => {
    if (f.busy) return;
    const folder = projectFolder(f.name);
    if (!folder || !/^[a-z]/.test(folder)) { f.error = 'Give the project a name that begins with a letter (a to z), then letters, digits and spaces: its folder and the app’s code are named after it.'; draw(); return; }
    if (folder === 'highlevel') { f.error = 'Call it something other than Highlevel: its folder would be named highlevel/, which is where a project keeps its entries.'; draw(); return; }
    if (f.admin.trim() && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(f.admin.trim())) { f.error = '`' + f.admin.trim() + '` is not an email address.'; draw(); return; }
    f.busy = true; f.error = null; draw();
    let r;
    try { r = await hubApi('POST', '/api/projects', { name: f.name.trim(), lang: f.lang, database: f.database, pages: f.pages, admin: f.admin.trim(), make: !!f.make }); } catch (e) { r = { ok: false, text: 'The console is not answering.' }; }
    f.busy = false;
    if (!r.ok) { f.error = r.text; draw(); return; }
    if (f.describe.trim()) sessionStorage.setItem('highlevel-describe:' + r.folder, f.describe.trim());
    if (r.making) sessionStorage.setItem('highlevel-making', r.folder);
    S.ws.form = null;
    location.assign('/#/p/' + encodeURIComponent(r.folder));
  };
  const Modal = () => {
    if (f.make === null && checked()) f.make = !missing(f.lang).length;
    const needs = missing(f.lang);
    const folder = projectFolder(f.name);
    return h('div', { class: 'modal', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'new-project-title' },
      h('header', { class: 'modal-head' },
        h('div', {}, h('h2', { id: 'new-project-title' }, 'New project'), h('p', { class: 'muted' }, 'A name and a few choices. All of it can change later.')),
        h('button', { class: 'icon-btn', title: 'Close', 'aria-label': 'Close', onclick: close }, Icon('X'))),
      h('div', { class: 'modal-body' },
        h('label', { class: 'field big' }, h('span', { class: 'field-label' }, 'Name'),
          h('input', { type: 'text', class: 'name-input', value: f.name, placeholder: 'Yoga Studio', spellcheck: 'false', autocomplete: 'off', maxlength: '64',
            oninput: (e) => { f.name = e.target.value; const hint = document.querySelector('.folder-hint'); if (hint) hint.replaceChildren(...FolderHint(projectFolder(f.name))); },
            onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); submit(); } } }),
          h('span', { class: 'hint folder-hint' }, FolderHint(folder))),
        h('div', { class: 'field' }, h('span', { class: 'field-label' }, 'Stack'),
          h('div', { class: 'choice-row', role: 'radiogroup' }, ['php', 'go', 'rust'].map((key) => {
            const short = missing(key);
            return h('button', { type: 'button', role: 'radio', 'aria-checked': String(f.lang === key), class: 'choice' + (f.lang === key ? ' on' : ''),
              onclick: () => { f.lang = key; f.make = checked() ? !missing(key).length : null; draw(); } },
            h('span', { class: 'proj-lang lang-' + key }, Mark(key), LANGS[key].name), h('span', { class: 'choice-name' }, LANGS[key].framework),
            !checked() ? h('span', { class: 'choice-state' }, 'Checking…') : h('span', { class: 'choice-state ' + (short.length ? 'warn' : 'ok') }, short.length ? 'Needs tools' : 'Ready'));
          }))),
        h('div', { class: 'row2' },
          h('label', { class: 'field' }, h('span', { class: 'field-label' }, 'Database'),
            select(f.database, DATABASES.map(([key, name]) => [key, name]), (v) => { f.database = v; draw(); }),
            h('span', { class: 'hint' }, (DATABASES.find((d) => d[0] === f.database) || [])[2])),
          h('div', { class: 'field' }, h('span', { class: 'field-label' }, 'Pages'),
            h('div', { class: 'seg-control' },
              h('button', { type: 'button', class: f.pages ? 'on' : '', onclick: () => { f.pages = true; draw(); } }, Icon('AppWindow'), 'With pages'),
              h('button', { type: 'button', class: f.pages ? '' : 'on', onclick: () => { f.pages = false; draw(); } }, Icon('Webhook'), 'API only')),
            h('span', { class: 'hint' }, f.pages ? 'React pages from the starter kit: tables, forms and a dashboard.' : 'Endpoints only, for another front end or for apps.'))),
        // With no agent chosen, nobody would read it.
        withAgent() && h('label', { class: 'field' }, h('span', { class: 'field-label' }, 'Describe the app', h('span', { class: 'optional' }, 'optional')),
          h('textarea', { rows: '3', value: f.describe, placeholder: 'A booking system for a climbing gym. Members book sessions, staff approve them.',
            oninput: (e) => { f.describe = e.target.value; } }),
          h('span', { class: 'hint' }, 'The agent drafts models, policies and pages from this once the project opens. You review the change set first.')),
        h('label', { class: 'field' }, h('span', { class: 'field-label' }, 'Your email', h('span', { class: 'optional' }, 'optional')),
          h('input', { type: 'email', value: f.admin, placeholder: 'you@example.com', autocomplete: 'email', oninput: (e) => { f.admin = e.target.value; } }),
          h('span', { class: 'hint' }, 'Becomes your first login to the app, with a password shown once when it is made.')),
        h('label', { class: 'make-now' + (needs.length || !checked() ? ' off' : '') },
          h('input', { type: 'checkbox', checked: !!f.make, disabled: !checked(), onchange: (e) => { f.make = e.target.checked; } }),
          h('div', {}, h('strong', {}, 'Generate the app now'),
            h('span', { class: 'muted' }, !checked()
              ? 'Checking which tools are installed…'
              : needs.length
              ? ['It needs ' + needs.map((t) => t.name).join(', ') + ' first. ', h('a', { href: '/#/setup/tools/' + f.lang }, 'Install them'), ', or generate it later from the project.']
              : 'The ' + LANGS[f.lang].framework + ' app, its packages and database, in a few minutes. Leave it off to start with entries only.'))),
        f.error && h('div', { class: 'refused' }, h('p', {}, 'Not made, and nothing was changed:'), h('ul', { class: 'problems' }, h('li', {}, h('strong', {}, f.error))))),
      h('footer', { class: 'modal-foot' },
        button('Cancel', close, 'ghost'),
        button(f.busy ? [Icon('LoaderCircle', 'spin'), 'Creating…'] : ['Create project', Icon('ArrowRight')], submit, 'primary', { disabled: f.busy })));
  };
  // Drawn again once Setup's check comes in.
  S.ws.drawForm = draw;
  const shade = h('div', { class: 'modal-shade', onmousedown: (e) => { if (e.target === shade) close(); } }, Modal());
  shade.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.preventDefault(); close(); } });
  document.body.append(shade);
  requestAnimationFrame(() => { const box = shade.querySelector('.name-input'); if (box) box.focus(); });
}

function FolderHint(folder) {
  return folder ? ['In ', h('code', {}, S.hub.root.replace(/[\\/]$/, '') + (S.hub.root.includes('\\') ? '\\' : '/') + folder)] : ['Its folder is named after it, in ', h('code', {}, S.hub.root), '.'];
}

function closeNewProject() {
  const shade = document.querySelector('.modal-shade');
  if (shade) shade.remove();
  if (S.ws) S.ws.form = null;
}

boot();
