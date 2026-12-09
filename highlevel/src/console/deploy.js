// Deployments: the app on Laravel Cloud, deployed from this console.
//
// Highlevel drives Laravel Cloud's own CLI, `cloud`, as `highlevel deploy`
// does in a terminal: the CLI signs this computer in through the browser,
// makes the application from the repository, and deploys what the
// repository's remote holds. What each deployment was, its events, and the
// output of each build and deploy step, are kept in the project, in
// `.highlevel/deployments`, as it goes. This page shows them as they grow,
// and afterwards.

/// Where a deployment was started, as its record says.
const DEPLOY_FROM = {
  console: ['Monitor', t('This console'), t('Deployed from this console; its log is kept here')],
  terminal: ['Terminal', t('A terminal'), t('Deployed from a terminal; its log is kept here')],
  agent: ['Sparkles', t('An agent'), t('Deployed from an agent; its log is kept here')],
  elsewhere: ['Cloud', 'Laravel Cloud', t('Deployed from laravel cloud; its log is kept here')],
};

/// The section's state, a project's own: another project starts afresh.
function deployState() {
  if (!S.deploy || S.deploy.folder !== (S.folder || '')) {
    S.deploy = {
      folder: S.folder || '',
      local: null,
      cloud: null,
      asking: false,
      run: { run: null, next: 0, lines: [], running: false, ok: null, what: null, deployment: null, stopping: false },
      form: null,
      records: {},
      open: {},
      install: null,
      wanted: false,
      drawn: '',
    };
  }
  return S.deploy;
}

const deployDraw = () => { if (S.state && S.route.section === 'deploy') render(); };

// ---------------------------------------------------------------- asking

/// What this computer says (the CLI, the repository, the records kept), then
/// what Laravel Cloud says, unless something here stops a deploy first.
async function deployLoad() {
  const d = deployState();
  let local;
  try { local = await api('GET', '/api/deploy'); } catch (e) { local = { failed: true }; }
  if (deployState() !== d) return;
  d.local = local;
  if (!d.form && local.ship) d.form = { name: local.ship.name, region: local.ship.region, database: local.ship.database };
  if (local.blocked || local.failed) { d.cloud = null; deployDraw(); return; }
  await deployCloud();
}

async function deployCloud() {
  const d = deployState();
  d.asking = true;
  deployDraw();
  let cloud;
  try { cloud = await api('GET', '/api/deploy/cloud'); } catch (e) { cloud = { ok: false, message: t('The console did not answer.') }; }
  if (deployState() !== d) return;
  d.cloud = cloud;
  d.asking = false;
  deployDraw();
  if (d.wanted && cloud.application) { d.wanted = false; deployNow(); }
}

function deployRefresh() {
  const d = deployState();
  d.records = {};
  d.cloud = null;
  deployLoad();
}

/// A deployment's record: kept here, or completed from what Cloud says.
async function deployRecord(id) {
  const d = deployState();
  const was = d.records[id] || {};
  d.records[id] = { ...was, asking: true };
  let got;
  try { got = await api('GET', '/api/deploy/record?id=' + encodeURIComponent(id)); } catch (e) { got = { ok: false, text: t('The console did not answer.') }; }
  if (deployState() !== d) return;
  d.records[id] = got.ok ? { record: got.record, at: Date.now() } : { record: was.record, problem: got.text, at: Date.now() };
  deployDraw();
}

/// The record as it is kept now, of a deployment this console is following.
async function deployKept(id) {
  const d = deployState();
  let got;
  try { got = await api('GET', '/api/deploy/kept?id=' + encodeURIComponent(id)); } catch (e) { return; }
  if (deployState() === d && got.ok) d.records[id] = { record: got.record, at: Date.now() };
}

/// Follow a run's output from where this page has it to: `path` answers the
/// lines after a count, and which run they are of.
async function deployFollow(log, path, call) {
  const from = log.next;
  let got = await call('GET', path + '?after=' + from);
  if (!got || got.next === undefined || from !== log.next) return null;
  if (got.run !== log.run) {
    log.run = got.run; log.lines = []; log.next = 0;
    if (from) {
      got = await call('GET', path + '?after=0');
      if (log.next !== 0 || log.lines.length) return null;
    }
  }
  log.lines.push(...got.lines);
  log.next = got.next;
  return got;
}

/// The run under way, a sign-in, a deploy or a new application, and the
/// record of the deployment it started.
async function deployPoll(force) {
  const d = deployState();
  const run = d.run;
  if ((!force && !run.running) || deployPoll.busy) return;
  deployPoll.busy = true;
  try {
    const was = run.running;
    const got = await deployFollow(run, '/api/deploy/run', api);
    if (!got || deployState() !== d) return;
    Object.assign(run, { running: got.running, ok: got.ok, what: got.what, stopping: got.stopping, command: got.command });
    if (got.deployment && got.deployment !== run.deployment) {
      run.deployment = got.deployment;
      if (S.route.section === 'deploy' && S.route.item === 'now') location.replace(hashFor('deploy', got.deployment));
    }
    if (run.deployment && (run.running || was)) await deployKept(run.deployment);
    if (was && !run.running) { await deployEnded(); return; }
    const rec = run.deployment && d.records[run.deployment] && d.records[run.deployment].record;
    const drawn = run.run + ':' + run.next + ':' + run.running + ':' + (rec ? rec.kept + rec.status : '');
    if (drawn !== d.drawn || force) { d.drawn = drawn; deployDraw(); }
  } catch (e) {
    // The next tick asks again.
  } finally {
    deployPoll.busy = false;
  }
}

async function deployEnded() {
  const d = deployState();
  const run = d.run;
  if (run.what === 'auth') {
    Sound.play(run.ok ? 'done' : run.stopping ? 'click' : 'error');
    if (run.ok) toast(t('Signed in to Laravel Cloud.'));
    else if (!run.stopping) toast(t('The sign-in did not finish. Its lines say why.'), 'bad');
    await deployCloud();
    return;
  }
  if (run.deployment) await deployRecord(run.deployment);
  const rec = run.deployment && d.records[run.deployment] && d.records[run.deployment].record;
  const live = rec ? rec.state === 'ok' : run.ok;
  Sound.play(run.stopping || (rec && rec.state === 'cancelled') ? 'click' : live ? 'done' : 'error');
  if (run.stopping) toast(t('No longer followed here. Laravel Cloud carries on with the deployment.'), 'note');
  else if (live) toast(rec && rec.url ? t('Deployed: live at {address}', { address: rec.url.replace(/^https?:\/\//, '') }) : t('Deployed.'));
  else if (rec && rec.state === 'cancelled') toast(t('Cancelled on Laravel Cloud. What was live stays live.'), 'note');
  else toast(rec && rec.failure ? t('The deploy did not go live: {reason}', { reason: rec.failure }) : t('The deploy did not go live. Its log says why.'), 'bad');
  await deployLoad();
  if (S.state) render();
}

/// Install Laravel Cloud's CLI, as Setup installs a tool.
async function deployInstall() {
  const d = deployState();
  const r = await hubApi('POST', '/api/setup/install', { tool: 'cloud' });
  if (!r.ok) { toast(r.text, 'bad'); return; }
  d.install = { running: true, lines: [], next: 0, run: null, ok: null };
  deployDraw();
  deployInstallPoll();
}

async function deployInstallPoll() {
  const d = deployState();
  const log = d.install;
  if (!log || !log.running || deployInstallPoll.busy) return;
  deployInstallPoll.busy = true;
  try {
    const got = await deployFollow(log, '/api/setup/log', hubApi);
    if (!got) return;
    log.running = got.running;
    log.ok = got.ok;
    if (!log.running) {
      Sound.play(log.ok ? 'done' : 'error');
      if (log.ok) { toast(t('Laravel Cloud’s CLI is installed.')); d.install = null; }
      await deployLoad();
      return;
    }
    deployDraw();
  } catch (e) {
    // The next tick asks again.
  } finally {
    deployInstallPoll.busy = false;
  }
}

function deployTick() {
  const d = S.deploy;
  if (!d || !S.state || d.folder !== (S.folder || '')) return;
  if (d.run.running) deployPoll();
  if (d.install && d.install.running) deployInstallPoll();
  // A deployment under way that another started, a terminal or an agent, is asked after now and then.
  const id = S.route.section === 'deploy' && S.route.item && S.route.item !== 'now' ? S.route.item : null;
  const got = id && d.records[id];
  if (got && got.record && got.record.state === 'running' && !got.asking && !(d.run.running && d.run.deployment === id) && Date.now() - got.at > 3000) deployRecord(id);
  for (const el of document.querySelectorAll('.deploy-clock[data-since]')) el.textContent = deployTook(Date.now() / 1000 - Number(el.dataset.since));
}

setInterval(deployTick, 1000);

// ---------------------------------------------------------------- doing

/// Start a run: `auth`, `deploy`, or `ship` with the new application's name, region and database.
async function deployRun(what, more) {
  const d = deployState();
  const r = await api('POST', '/api/deploy/run', { what, ...(more || {}) });
  if (!r.ok) { Sound.play('error'); toast(r.text, 'bad'); return false; }
  Object.assign(d.run, { run: null, next: 0, lines: [], running: true, ok: null, what, deployment: null, stopping: false });
  if (what !== 'auth') navigate('deploy', 'now');
  else deployDraw();
  await deployPoll(true);
  return true;
}

/// Deploy, once it is said what the remote does not hold yet.
async function deployNow() {
  const d = deployState();
  const local = d.local || {};
  const env = d.cloud && d.cloud.environment;
  const notes = [deployLeftBehind(local), deployOtherBranch()].filter(Boolean).map((n) => n.replace(/`/g, ''));
  if (notes.length && !await ask(env ? t('Deploy what {branch} holds?', { branch: 'origin/' + env.branch }) : t('Deploy what the remote holds?'), { yes: t('Deploy'), danger: false, detail: notes.join(' ') })) return;
  await deployRun('deploy');
}

async function deployShip() {
  const d = deployState();
  const f = d.form;
  if (!f.name.trim()) { toast(t('Name the application first.'), 'bad'); return; }
  await deployRun('ship', { name: f.name.trim(), region: f.region, database: f.database });
}

async function deployStop() {
  S.deploy.run.stopping = true;
  await api('POST', '/api/deploy/stop');
  deployDraw();
}

/// Cancel a deployment while it builds. Laravel Cloud cancels one on its
/// dashboard alone, as its CLI and API cannot: this says so, and opens the
/// environment's page there. The record follows Cloud, so this page says
/// it is cancelled once Cloud has.
async function deployCancel(rec) {
  const d = deployState();
  const named = [rec.dashboard, d.cloud && d.cloud.dashboard].find((u) => typeof u === 'string' && /^https?:\/\//.test(u));
  const where = named || 'https://cloud.laravel.com';
  const yes = await ask(t('Cancel {deployment} on Laravel Cloud?', { deployment: rec.id }), {
    yes: [Icon('ExternalLink'), t('Open Laravel Cloud')], no: t('Keep it building'), danger: false,
    detail: t('Laravel Cloud cancels a deployment on its dashboard, not through its CLI, so Highlevel cannot cancel it from here. On the environment’s page, Cancel is beside the deployment while it builds. What is live stays live, and this page says once it is cancelled.'),
  });
  if (yes) window.open(where, '_blank', 'noopener');
}

/// The branch checked out is not the one Cloud deploys.
/// What a deploy would leave behind, in the console's language: what is not
/// committed, or not pushed. Laravel Cloud builds what `origin` holds.
function deployLeftBehind(local) {
  const git = (local && local.git) || {};
  if (!local || !local.left_behind) return null;
  const branch = git.branch || t('this branch');
  const said = [];
  if (git.changed > 0) said.push(t.n(git.changed, '{n} file changed not committed', '{n} files changed not committed'));
  if (git.ahead > 0) said.push(t.n(git.ahead, '{n} commit not pushed', '{n} commits not pushed'));
  else if (git.ahead == null && git.remote) said.push(t('`{branch}` not pushed to `origin` yet', { branch }));
  if (!said.length) return local.left_behind;
  const what = said.length > 1 ? t('{first}, and {second}', { first: said[0], second: said[1] }) : said[0];
  return t('{what}. Laravel Cloud deploys what `origin/{branch}` holds, without them.', { what: what.replace(/^./, (c) => c.toUpperCase()), branch });
}

function deployOtherBranch() {
  const d = S.deploy;
  const env = d.cloud && d.cloud.environment;
  const branch = d.local && d.local.git && d.local.git.branch;
  return env && env.branch && branch && env.branch !== branch
    ? t('This environment deploys `{deployed}`, and `{branch}` is checked out here.', { deployed: env.branch, branch })
    : null;
}

// ---------------------------------------------------------------- words

const deployCoded = (text) => String(text || '').split(/(`[^`]+`)/).map((part) => (/^`[^`]+`$/.test(part) ? code(part.slice(1, -1)) : part));

const deployLinked = (text) => String(text).split(/(https?:\/\/[^\s"'<>]+)/).map((part) => (/^https?:\/\//.test(part) ? h('a', { href: part, target: '_blank', rel: 'noreferrer' }, part) : part));

/// A line of the CLI's output in words: it answers in JSON.
function deploySaid(line) {
  let v;
  try { v = JSON.parse(line); } catch (e) { return line; }
  if (!v || typeof v !== 'object') return line;
  if (v.status === 'initiated' && v.deployment_id) return t('Deployment {id} started.', { id: v.deployment_id });
  if (v.status === 'failed') return v.failed_step && v.failed_step.description ? t('It failed at “{step}”: {reason}', { step: v.failed_step.description, reason: v.failure_reason || t('Cloud gave no reason') }) : t('It failed: {reason}', { reason: v.failure_reason || t('Cloud gave no reason') });
  if (v.url && v.duration) return t('Live in {duration}, at {address}', { duration: v.duration, address: v.url });
  return v.message || line;
}

const deploySecs = (iso) => {
  const at = Date.parse(iso || '');
  return Number.isNaN(at) ? null : Math.round(at / 1000);
};

function deployTook(secs) {
  if (secs == null || secs < 0) return '';
  const s = Math.round(secs);
  return s < 60 ? t('{seconds}s', { seconds: s }) : t('{minutes}m {seconds}s', { minutes: Math.floor(s / 60), seconds: String(s % 60).padStart(2, '0') });
}

const deployStepTook = (ms) => (ms == null ? '' : ms < 10000 ? t('{seconds}s', { seconds: (ms / 1000).toFixed(1) }) : deployTook(ms / 1000));

const deployStarted = (x) => deploySecs(x.started) || x.began || null;

const DeployDot = (state) => h('span', { class: 'dstate ' + (state || 'running'), 'aria-hidden': 'true' });

const DeployHead = (title, sub, actions, back) => h('header', { class: 'page-head slim' },
  h('div', { class: 'page-head-main' },
    back && h('a', { class: 'crumb', href: hashFor('deploy') }, Icon('ChevronRight', 'flip'), t('Deployments')),
    h('h1', {}, title), sub && h('p', { class: 'page-sub' }, sub)),
  h('div', { class: 'page-actions' }, actions));

const deployOpenApp = (url) => url && h('a', { class: 'btn small', href: url, target: '_blank', rel: 'noreferrer' }, Icon('ExternalLink'), t('Open the app'));

// ---------------------------------------------------------------- the page

function DeployMain() {
  const d = deployState();
  if (d.local === null) { d.local = false; deployLoad(); deployPoll(true); }
  if (S.route.item === 'now') return DeployRunPage();
  if (S.route.item) return DeployRecordPage(S.route.item);
  return DeployHome();
}

function DeployHome() {
  const d = S.deploy;
  const local = d.local;
  const cloud = d.cloud;
  const app = cloud && cloud.ok && cloud.application;
  const env = app && cloud.environment;
  const busy = d.run.running && d.run.what !== 'auth';
  const sub = app
    ? t('Ships {repository} to Laravel Cloud. Each deployment’s build log is kept with the project.', { repository: code(app.repository || t('this repository')) })
    : t('From this repository to Laravel Cloud, through Cloud’s own CLI. Each deployment’s build log is kept with the project.');
  let body;
  if (!local) body = DeploySkeleton(t('Looking at the app and its repository…'));
  else if (local.failed) body = DeployTrouble(t('The console did not answer.'), deployRefresh);
  else if (local.blocked) body = DeployReady(local);
  else if (!cloud) body = DeploySkeleton(t('Asking Laravel Cloud…'));
  else if (!cloud.ok) body = [DeployTrouble(cloud.message, deployCloud), DeployKeptHere(local.kept)];
  else if (!cloud.signed_in) body = [DeploySignIn(), DeployKeptHere(local.kept)];
  else if (!app) body = DeployShip(local, cloud);
  else {
    body = [
      busy && DeployUnderWay(),
      (local.left_behind || deployOtherBranch()) && h('div', { class: 'deploy-note warn' }, Icon('TriangleAlert'), h('p', { class: 'grow' }, deployCoded([deployLeftBehind(local), deployOtherBranch()].filter(Boolean).join(' '))), DeployGitActs(local)),
      DeployOverview(local, cloud),
      DeployHistory(cloud.deployments || [], cloud.trouble),
    ];
  }
  return h('main', { class: 'studio-page deploy-page' },
    DeployHead(t('Deployments'), sub, [
      button(Icon(d.asking ? 'LoaderCircle' : 'RefreshCw', d.asking ? 'spin' : ''), deployRefresh, 'small icon-only', { title: t('Ask again'), 'aria-label': t('Ask again'), disabled: d.asking }),
      env && deployOpenApp(env.url),
      app && button([Icon('Rocket'), busy ? t('Deploying…') : t('Deploy')], deployNow, 'primary small deploy-go', { disabled: busy || !env }),
    ]),
    h('div', { class: 'page-inner' }, body));
}

/// What is not committed, or not pushed, is a step away, in Git.
function DeployGitActs(local) {
  const git = local.git || {};
  const g = S.git;
  const busy = g && g.busy;
  if (!local.left_behind) return null;
  if (git.changed > 0) return h('div', { class: 'deploy-note-acts' }, button([Icon('GitCommitHorizontal'), t('Commit…')], () => navigate('git'), 'small deploy-commit'));
  return h('div', { class: 'deploy-note-acts' }, button(busy === 'push' ? [Icon('LoaderCircle', 'spin'), t('Pushing…')] : [Icon('ArrowUp'), t('Push')], async () => { gitState(); await gitPush(); }, 'small deploy-push', { disabled: !!busy }));
}

function DeploySkeleton(words) {
  return h('section', { class: 'card deploy-skeleton', 'aria-busy': 'true' },
    h('div', { class: 'deploy-skel-row' }, h('i'), h('span'), h('span')),
    h('div', { class: 'deploy-skel-row' }, h('i'), h('span'), h('span')),
    h('p', { class: 'muted' }, words));
}

function DeployTrouble(message, again) {
  return h('section', { class: 'card deploy-trouble' },
    h('div', { class: 'card-head' }, Icon('CircleAlert'), h('h3', {}, t('Laravel Cloud could not be asked')), button(t('Try again'), again, 'small')),
    h('p', { class: 'card-sub' }, deployCoded(message)));
}

/// What a deploy needs first, each part checked on its own.
function DeployReady(local) {
  const d = S.deploy;
  const git = local.git || {};
  const blocked = local.blocked || {};
  const why = (step, fallback) => (blocked.step === step ? t.sent(blocked.why) : fallback);
  const installing = d.install && d.install.running;
  const steps = [
    { key: 'app', ok: local.app, title: t('The app'), done: t('Made, in this folder'),
      why: why('app', t('Make the app first.')), act: button(t('Make the app'), () => navigate('home'), 'small primary') },
    { key: 'cli', ok: !!(local.cli && local.cli.version), title: t('Laravel Cloud’s CLI'), done: local.cli && local.cli.version && t('Version {version}', { version: local.cli.version }),
      why: why('cli', (local.cli && local.cli.problem && t.sent(local.cli.problem)) || t('Not installed.')),
      act: [button(installing ? [Icon('LoaderCircle', 'spin'), t('Installing…')] : [Icon('Download'), t('Install it')], deployInstall, 'small primary', { disabled: installing }),
        h('a', { class: 'btn small', href: local.cli && local.cli.docs, target: '_blank', rel: 'noreferrer' }, t('Its docs'))] },
    { key: 'repo', ok: git.repo && !!git.head, title: t('A git repository'), done: git.branch ? t('On {branch}', { branch: git.branch }) : t('Yes'),
      why: why('repo', t('This folder is not a git repository yet.')), act: button([Icon('GitBranch'), git.repo ? t('Commit it in Git') : t('Start it in Git')], () => navigate('git'), 'small primary') },
    { key: 'remote', ok: !!git.repository, title: t('Pushed to GitHub, GitLab or Bitbucket'), done: git.repository && git.provider + ' · ' + git.repository,
      why: why('remote', t('Its `origin` is not on GitHub, GitLab or Bitbucket.')), act: !git.remote && button([Icon('Cloud'), t('Add its origin in Git')], () => navigate('git'), 'small primary') },
  ];
  return h('section', { class: 'card flush deploy-ready' },
    h('header', { class: 'card-head' }, h('h3', {}, t('Before the first deploy')), button(t('Check again'), deployRefresh, 'small')),
    h('p', { class: 'card-sub pad slim' }, t('Laravel Cloud builds the app from its repository, so it deploys what is pushed. Each of these is checked on this computer.')),
    h('ol', { class: 'deploy-steps' }, steps.map((s, i) => h('li', { class: s.ok ? 'ok' : blocked.step === s.key ? 'now' : 'todo', 'data-step': s.key },
      h('i', { class: 'deploy-step-mark' }, s.ok ? Icon('Check') : String(i + 1)),
      h('div', { class: 'grow' },
        h('strong', {}, s.title),
        h('span', { class: 'muted' }, s.ok ? s.done : deployCoded(s.why)),
        !s.ok && blocked.step === s.key && s.act && h('div', { class: 'deploy-step-acts' }, s.act))))),
    d.install && h('div', { class: 'pad' }, DeployTerminal('npm install @laravel/cloud-cli', d.install.lines, installing, installing && (() => hubApi('POST', '/api/setup/stop')))));
}

function DeploySignIn() {
  const run = S.deploy.run;
  const signing = run.running && run.what === 'auth';
  const failed = !run.running && run.what === 'auth' && run.ok === false && !run.stopping;
  const url = run.what === 'auth' && (run.lines.join(' ').match(/https?:\/\/\S+/) || [])[0];
  return h('section', { class: 'card deploy-signin' },
    h('div', { class: 'deploy-hero' },
      h('span', { class: 'big-state ' + (signing ? 'now' : 'quiet') }, Icon(signing ? 'LoaderCircle' : 'Cloud', signing ? 'spin' : '')),
      h('div', { class: 'grow' },
        h('h2', {}, signing ? t('Waiting for the browser') : t('Sign in to Laravel Cloud')),
        h('p', { class: 'muted' }, signing
          ? [t('Finish signing in on the page that opened.'), ' ', url ? t('If none did, open {link}.', { link: h('a', { href: url, target: '_blank', rel: 'noreferrer' }, t('Laravel Cloud’s sign-in')) }) : '']
          : t('Cloud’s CLI signs this computer in through the browser and holds the token itself. Highlevel keeps none.'))),
      signing ? button(t('Cancel'), deployStop, 'small') : button([Icon('LogIn'), t('Sign in')], () => deployRun('auth'), 'primary deploy-signin-go')),
    failed && DeployTerminal('cloud auth', run.lines, false));
}

/// A new application on Cloud, for this repository, and its first deploy.
function DeployShip(local, cloud) {
  const d = S.deploy;
  const f = d.form;
  const git = local.git || {};
  const ship = local.ship;
  const conn = (appEntry().connections || {}).default || 'sqlite';
  const set = (key) => (value) => { f[key] = value; };
  // A Go or Rust app reaches only the databases its build has a driver for.
  const chosen = ship.databases.find((x) => x.key === f.database) || {};
  const built = {
    go: t('Cloud reads it as a Laravel Go app, from `go.mod`: it builds the assets and `./app`, runs it, and, with a database, runs `./app migrate --force` before each deploy goes live.'),
    rust: t('Cloud reads it as a Laravel Rust app, from `Cargo.toml`: it builds the assets and the app with `cargo build --release`, which has 15 minutes, runs it, and, with a database, migrates before each deploy goes live.'),
  }[local.lang];
  return h('section', { class: 'card deploy-ship' },
    h('div', { class: 'deploy-hero' },
      h('span', { class: 'big-state quiet' }, Icon('CloudUpload')),
      h('div', { class: 'grow' },
        h('h2', {}, t('Put it on Laravel Cloud')),
        h('p', { class: 'muted' }, deployCoded(t('Cloud makes an application from `{repository}`, with an environment that deploys `{branch}`, and deploys it once. Its plan, and what it costs, are your Cloud organization’s.', { repository: git.repository || t('this repository'), branch: git.branch || 'main' }))),
        built && h('p', { class: 'muted deploy-built' }, deployCoded(built)))),
    cloud.others > 0 && h('p', { class: 'deploy-note' }, Icon('Info'), h('span', {}, t.n(cloud.others, 'Your Cloud organization has {n} application; none deploys {repository}.', 'Your Cloud organization has {n} applications; none deploys {repository}.', { repository: code(git.repository || t('this repository')) }))),
    h('div', { class: 'deploy-form' },
      field(t('Name'), input(f.name, set('name'), { id: 'deploy-name', maxlength: '40' }), t('As Cloud lists it')),
      field(t('Region'), select(f.region, ship.regions.map((r) => [r.key, r.label]), set('region'), { id: 'deploy-region' }), t('Near the people who use it')),
      field(t('Database'), select(f.database, ship.databases.map((x) => [x.key, x.unusable ? t('{database}, not in its build', { database: x.label }) : x.label]), (value) => { f.database = value; render(); }, { id: 'deploy-database' }),
        conn === 'sqlite' ? t('The app uses SQLite here; Cloud serves MySQL or Postgres') : t('As the app uses here'))),
    chosen.unusable && h('p', { class: 'deploy-note warn deploy-unusable' }, Icon('TriangleAlert'), h('span', {}, deployCoded(chosen.unusable))),
    h('div', { class: 'deploy-form-foot' },
      h('span', { class: 'muted' }, t('Runs {command}, then follows the first deploy.', { command: code('cloud ship') })),
      button([Icon('Rocket'), t('Make it and deploy')], deployShip, 'primary deploy-ship-go', { disabled: d.run.running || !!chosen.unusable })));
}

/// The application, its environment, and where it lives.
function DeployOverview(local, cloud) {
  const app = cloud.application;
  const env = cloud.environment || {};
  const region = (local.ship.regions.find((r) => r.key === app.region) || {}).label || app.region;
  const latest = (cloud.deployments || [])[0];
  const live = (cloud.deployments || []).find((x) => x.live);
  const fact = (label, value) => value && h('div', { class: 'fact' }, h('span', { class: 'fact-label' }, label), h('span', { class: 'fact-value' }, value));
  return h('section', { class: 'card deploy-overview' },
    h('div', { class: 'deploy-app' },
      h('span', { class: 'deploy-app-mark' }, Icon('Cloud')),
      h('div', { class: 'grow' },
        h('h2', {}, app.name),
        env.url ? h('a', { class: 'deploy-url', href: env.url, target: '_blank', rel: 'noreferrer' }, env.url.replace(/^https?:\/\//, ''), Icon('ExternalLink')) : h('span', { class: 'muted' }, t('No address yet'))),
      live ? h('span', { class: 'pill ok' }, t('Live')) : latest && latest.state === 'running' ? h('span', { class: 'pill live' }, Icon('LoaderCircle', 'spin'), latest.words) : h('span', { class: 'pill quiet' }, latest ? t('Not live') : t('Not deployed yet'))),
    h('div', { class: 'deploy-facts' },
      fact(t('Environment'), [env.name || '—', env.branch ? [' · ', code(env.branch)] : '', env.status ? [' ', h('span', { class: 'tag' }, env.status)] : '']),
      fact(t('Region'), region),
      fact(t('Repository'), app.repository),
      fact(t('Organization'), app.organization),
      fact(t('Live now'), live && h('a', { href: hashFor('deploy', live.id) }, live.commit ? code(live.commit) : live.id, ' ', live.message || '')),
      fact(t('Environments'), (cloud.environments || []).length > 1 && t.join(cloud.environments.map((e) => e.name + (e.branch ? ' (' + e.branch + ')' : ''))))),
    app.several > 1 && h('p', { class: 'muted card-note' }, deployCoded(t.n(app.several, '{n} application deploys this repository. This one is linked in `.cloud/config.json`, or else is the first Cloud lists.', '{n} applications deploy this repository. This one is linked in `.cloud/config.json`, or else is the first Cloud lists.'))));
}

/// The deployment this console started, while it goes.
function DeployUnderWay() {
  const run = S.deploy.run;
  const rec = run.deployment && (S.deploy.records[run.deployment] || {}).record;
  const step = rec && deployCurrentStep(rec);
  return h('a', { class: 'card deploy-under-way', href: hashFor('deploy', run.deployment || 'now') },
    h('span', { class: 'big-state now' }, Icon('LoaderCircle', 'spin')),
    h('div', { class: 'grow' },
      h('strong', {}, run.what === 'ship' && !rec ? t('Making the application') : (rec && rec.words) || t('Starting the deploy')),
      h('span', { class: 'muted' }, rec ? [rec.commit ? code(rec.commit) : '', ' ', rec.message || '', step ? ' · ' + step : ''] : t('Laravel Cloud is starting it.'))),
    rec && rec.began && h('span', { class: 'deploy-clock', 'data-since': rec.began }, deployTook(Date.now() / 1000 - rec.began)),
    h('span', { class: 'btn small' }, t('Watch it'), Icon('ArrowRight')));
}

function deployCurrentStep(rec) {
  const steps = deploySteps(rec);
  const now = steps.find((s) => s.status === 'running') || steps[steps.length - 1];
  return now && now.description;
}

function DeployHistory(list, trouble) {
  return h('section', { class: 'card flush deploy-history' },
    h('header', { class: 'card-head' }, h('h3', {}, t('History')), list.length > 0 && h('span', { class: 'muted' }, t.n(list.length, 'The first deployment', 'The latest {n}'))),
    trouble && h('p', { class: 'card-sub pad bad' }, deployCoded(trouble)),
    list.length ? DeployTable(list) : !trouble && h('div', { class: 'deploy-empty' }, Icon('Rocket', 'huge'), h('p', {}, t('Nothing deployed yet.')), h('p', { class: 'muted' }, t('Deploy sends what the remote holds, and its build log streams here.'))));
}

/// Records kept on this computer, when Cloud cannot be asked.
function DeployKeptHere(kept) {
  if (!kept || !kept.length) return null;
  return h('section', { class: 'card flush deploy-history' },
    h('header', { class: 'card-head' }, h('h3', {}, t('Kept on this computer')), h('span', { class: 'muted' }, t.n(kept.length, '{n} deployment', '{n} deployments'))),
    DeployTable(kept.map((r) => ({ ...r, kept: true }))));
}

function DeployTable(list) {
  const open = (x) => navigate('deploy', x.id);
  return h('div', { class: 'grid-scroll' }, h('table', { class: 'grid deploy-grid' },
    h('thead', {}, h('tr', {}, h('th', {}, t('Status')), h('th', {}, t('Commit')), h('th', {}, t('From')), h('th', {}, t('Started')), h('th', { class: 'c-num' }, t('Took')), h('th', { class: 'c-act' }))),
    h('tbody', {}, list.map((x) => {
      const [icon, from, keptFrom] = x.kept ? DEPLOY_FROM[x.from] || DEPLOY_FROM.elsewhere : DEPLOY_FROM.elsewhere;
      const at = deployStarted(x);
      return h('tr', { tabindex: '0', 'data-id': x.id, onclick: () => open(x), onkeydown: (e) => { if (e.key === 'Enter') open(x); } },
        h('td', { class: 'c-status' }, DeployDot(x.state), h('span', {}, x.words || x.status), x.live && h('span', { class: 'tag ok' }, t('Live'))),
        h('td', { class: 'c-commit' }, x.commit && code(x.commit), h('span', { class: 'deploy-msg' }, x.message || ''), x.branch && h('span', { class: 'muted deploy-branch' }, Icon('GitBranch'), x.branch)),
        h('td', { class: 'c-from muted', title: x.kept ? keptFrom : t('Deployed outside Highlevel') }, Icon(icon), from),
        h('td', { class: 'muted', title: at ? new Date(at * 1000).toLocaleString(I18N.locale) : '' }, at ? ago(at) : '—'),
        h('td', { class: 'c-num muted' }, x.state === 'running' ? '…' : deployTook(x.seconds) || '—'),
        h('td', { class: 'c-act' }, h('span', { class: 'row-hint' }, Icon('ChevronRight'))));
    }))));
}

// ---------------------------------------------------------------- a run, before Cloud names its deployment

function DeployRunPage() {
  const run = S.deploy.run;
  if (run.deployment) { location.replace(hashFor('deploy', run.deployment)); return DeploySkeletonPage(); }
  const ship = run.what === 'ship';
  const done = !run.running;
  const failed = done && run.run !== null && run.ok === false;
  return h('main', { class: 'studio-page deploy-page deploy-run' },
    DeployHead(done ? (failed ? (ship ? t('The application was not made') : t('The deploy did not start')) : t('Nothing under way')) : ship ? t('Making the application') : t('Starting the deploy'),
      done ? (failed ? t('Laravel Cloud’s CLI said why, below.') : t('No deploy is under way from this console.')) : t('Running {command}. Its build log follows as soon as Cloud names the deployment.', { command: code(run.command || 'cloud') }),
      [done && button(t('Back to Deployments'), () => navigate('deploy'), 'small')], true),
    h('div', { class: 'page-inner' },
      h('div', { class: 'deploy-head-state' },
        h('span', { class: 'big-state ' + (failed ? 'bad' : done ? 'quiet' : 'now') }, Icon(failed ? 'CircleX' : done ? 'Info' : 'LoaderCircle', done ? '' : 'spin'))),
      run.lines.length > 0 && DeployTerminal(run.command || 'cloud', run.lines.map(deploySaid), run.running)));
}

function DeploySkeletonPage() {
  return h('main', { class: 'studio-page deploy-page' }, h('div', { class: 'page-inner' }, DeploySkeleton(t('Opening the deployment…'))));
}

function DeployTerminal(title, lines, running, stop) {
  return h('div', { class: 'terminal-frame deploy-terminal' },
    h('div', { class: 'terminal-bar' }, h('i'), h('i'), h('i'), h('span', {}, title), stop && h('button', { class: 'terminal-stop', onclick: stop }, t('Stop'))),
    h('pre', { class: 'make-log terminal deploy-out', 'data-key': 'terminal', 'aria-live': 'polite' }, lines.map((l) => [deployLinked(l), '\n']), running && h('span', { class: 'caret' })));
}

// ---------------------------------------------------------------- a deployment

/// Its steps, build then deploy, each with its phase.
function deploySteps(rec) {
  const logs = rec && rec.logs;
  if (!logs) return [];
  // A deployment cancelled stops each step that had not finished where it was.
  const stopped = (s) => rec.state === 'cancelled' && !['finished', 'succeeded', 'failed'].includes(s.status);
  return ['build', 'deploy'].flatMap((phase) => ((logs[phase] && logs[phase].steps) || []).map((s, i) => ({ ...s, status: stopped(s) ? 'cancelled' : s.status, phase, key: phase + '.' + (s.step || i) })));
}

function DeployRecordPage(id) {
  const d = S.deploy;
  const following = d.run.deployment === id && d.run.running;
  const got = d.records[id];
  if (!got && !following) deployRecord(id);
  const rec = got && got.record;
  if (!rec) {
    if (got && got.problem) return h('main', { class: 'studio-page deploy-page' }, DeployHead(t('Deployment {id}', { id }), null, [], true), h('div', { class: 'page-inner' }, DeployTrouble(got.problem, () => deployRecord(id))));
    return DeploySkeletonPage();
  }
  const state = rec.state || 'running';
  const running = state === 'running';
  const steps = deploySteps(rec);
  const failedStep = steps.find((s) => s.status === 'failed');
  const at = deployStarted(rec);
  const appUrl = rec.url || (rec.environment && rec.environment.url);
  const [fromIcon, fromWords] = DEPLOY_FROM[rec.from] || DEPLOY_FROM.elsewhere;
  const fact = (label, value) => value && [h('dt', {}, label), h('dd', {}, value)];
  const title = rec.words || (running ? t('Deploying') : rec.status);
  const mark = state === 'ok' ? ['ok', 'CircleCheck'] : state === 'failed' ? ['bad', 'CircleX'] : running ? ['now', 'LoaderCircle'] : state === 'cancelled' ? ['quiet', 'CircleStop'] : ['quiet', 'CircleAlert'];
  return h('main', { class: 'studio-page deploy-page deploy-record', 'data-state': state },
    DeployHead(h('span', { class: 'deploy-title' }, h('span', { class: 'big-state ' + mark[0] }, Icon(mark[1], running ? 'spin' : '')), title),
      [rec.commit ? code(rec.commit) : '', ' ', rec.message || '', rec.branch ? h('span', { class: 'muted' }, ' · ', rec.branch, ' → ', (rec.environment && rec.environment.name) || 'Cloud') : ''],
      [running && rec.began && h('span', { class: 'deploy-clock', 'data-since': rec.began }, deployTook(Date.now() / 1000 - rec.began)),
        running && rec.cancellable && button([Icon('CircleStop'), t('Cancel')], () => deployCancel(rec), 'small deploy-cancel'),
        state === 'ok' && deployOpenApp(appUrl),
        !running && d.cloud && d.cloud.application && button([Icon('Rocket'), t('Deploy again')], deployNow, 'small', { disabled: d.run.running })], true),
    h('div', { class: 'page-inner' },
      state === 'failed' && h('div', { class: 'deploy-note bad' }, Icon('CircleX'), h('div', {},
        h('strong', {}, rec.failure || t('It failed.')),
        failedStep && h('p', {}, t('At “{step}”. Its output is open below.', { step: failedStep.description })))),
      state === 'cancelled' && h('div', { class: 'deploy-note deploy-cancelled' }, Icon('CircleStop'), h('div', {},
        h('strong', {}, t('Cancelled on Laravel Cloud.')),
        h('p', {}, t('It stopped before it went live, so what was live stays live. Its log below runs to where it stopped.')))),
      h('div', { class: 'deploy-record-grid' },
        h('section', { class: 'card flush deploy-log' },
          h('header', { class: 'card-head' }, h('h3', {}, t('Build log')), h('span', { class: 'muted' }, steps.length ? t.n(steps.length, '{n} build step', '{n} build steps') : running ? t('Waiting for the first step') : t('No steps'))),
          steps.length ? ['build', 'deploy'].map((phase) => {
            const mine = steps.filter((s) => s.phase === phase);
            return mine.length > 0 && h('div', { class: 'deploy-phase' }, h('div', { class: 'deploy-phase-head' }, phase === 'build' ? t('Build') : t('Deploy')), mine.map((s) => DeployStep(id, s)));
          }) : h('p', { class: 'card-sub pad' }, running ? [Icon('LoaderCircle', 'spin'), ' ', t('Laravel Cloud is starting the build.')] : t('Laravel Cloud kept no log of this deployment’s steps.'))),
        h('aside', { class: 'deploy-side' },
          h('section', { class: 'card' },
            h('dl', { class: 'deploy-facts one' },
              fact(t('Application'), rec.application && rec.application.name),
              fact(t('Environment'), rec.environment && rec.environment.name),
              fact(t('Address'), appUrl && h('a', { href: appUrl, target: '_blank', rel: 'noreferrer' }, appUrl.replace(/^https?:\/\//, ''))),
              fact(t('Branch'), rec.branch && code(rec.branch)),
              fact(t('Commit'), rec.commit && (rec.author ? t('{commit} by {author}', { commit: code(rec.commit), author: rec.author }) : code(rec.commit))),
              fact(t('Started'), at && h('span', { title: new Date(at * 1000).toLocaleString(I18N.locale) }, ago(at))),
              fact(t('Took'), !running && deployTook(rec.seconds)),
              fact(t('Started by'), rec.by),
              fact(t('From'), [Icon(fromIcon), ' ', fromWords]),
              fact(t('Deployment'), code(rec.id)))),
          (rec.events || []).length > 0 && h('section', { class: 'card deploy-events' },
            h('header', { class: 'card-head' }, h('h3', {}, t('What Cloud said'))),
            h('ol', {}, rec.events.map((e) => h('li', {}, h('time', {}, new Date(e.at * 1000).toLocaleTimeString(I18N.locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' })), h('span', {}, deployLinked(e.text)))))),
          h('p', { class: 'muted deploy-kept' }, Icon('FileJson'), h('span', {}, t('Kept in {file}', { file: code('.highlevel/deployments/' + rec.id + '.json') })))))));
}

function DeployStep(id, s) {
  const d = S.deploy;
  const key = id + '/' + s.key;
  const shut = d.open[key] === undefined ? !(s.status === 'running' || s.status === 'failed' || (s.status === 'cancelled' && s.output)) : !d.open[key];
  const lines = String(s.output || '').split('\n');
  const mark = s.status === 'finished' || s.status === 'succeeded' ? ['ok', 'Check'] : s.status === 'failed' ? ['bad', 'X'] : s.status === 'running' ? ['now', 'LoaderCircle'] : s.status === 'cancelled' ? ['quiet', 'CircleStop'] : ['quiet', 'Clock'];
  return h('div', { class: 'deploy-step ' + mark[0] + (shut ? '' : ' open'), 'data-step': s.key },
    h('button', { class: 'deploy-step-head', 'aria-expanded': String(!shut), onclick: () => { d.open[key] = shut; deployDraw(); } },
      h('i', { class: 'deploy-step-mark' }, Icon(mark[1], s.status === 'running' ? 'spin' : '')),
      h('span', { class: 'grow' }, s.description || s.step),
      h('span', { class: 'muted deploy-step-took' }, s.status === 'cancelled' && !s.durationMs ? t('Cancelled') : deployStepTook(s.durationMs)),
      Icon('ChevronDown', 'chev')),
    !shut && h('pre', { class: 'deploy-out', 'data-key': key }, s.output ? lines.map((l, i) => h('span', { class: 'ln' }, h('em', {}, String(i + 1)), l + '\n')) : h('span', { class: 'muted' }, t('No output.'))));
}

// ---------------------------------------------------------------- staying put

/// Each log that was scrolled to its end stays there as lines come in, and
/// what was being typed keeps its place.
function keepDeploy() {
  const logs = {};
  for (const el of root.querySelectorAll('.deploy-page .deploy-out')) {
    logs[el.dataset.key] = { top: el.scrollTop, end: el.scrollTop + el.clientHeight >= el.scrollHeight - 16 };
  }
  const el = document.activeElement;
  const focus = el && el.id && el.closest && el.closest('.deploy-page') ? { id: el.id, at: el.selectionStart != null ? [el.selectionStart, el.selectionEnd] : null } : null;
  return { logs, focus };
}

function settleDeploy(kept) {
  for (const el of root.querySelectorAll('.deploy-page .deploy-out')) {
    const was = kept && kept.logs[el.dataset.key];
    el.scrollTop = !was || was.end ? el.scrollHeight : was.top;
  }
  if (kept && kept.focus) {
    const el = document.getElementById(kept.focus.id);
    if (el) {
      el.focus();
      if (kept.focus.at) try { el.setSelectionRange(...kept.focus.at); } catch (e) { /* not a text box */ }
    }
  }
}

addSection({
  id: 'deploy', label: t('Deployments'), icon: 'Rocket', order: 80, group: 'ship', keys: 'y',
  main: DeployMain, keep: keepDeploy, settle: settleDeploy,
  count: () => (S.deploy && S.deploy.folder === (S.folder || '') && S.deploy.run.running && S.deploy.run.what !== 'auth' ? Icon('LoaderCircle', 'spin') : null),
});

addCommand({ label: t('Deploy to Laravel Cloud'), icon: 'Rocket', run: () => {
  const d = deployState();
  navigate('deploy');
  if (d.cloud && d.cloud.application) deployNow();
  else d.wanted = true;
} });
