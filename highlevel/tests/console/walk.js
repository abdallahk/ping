// Drives the console in a real browser: the wizard from an empty folder, then
// the storyboards of the example app. Needs Node with Playwright and Chromium.
//
//   node tests/console/walk.js            (the binary is target/debug/highlevel)
//   SHOTS=/some/folder node tests/console/walk.js    also saves screenshots
'use strict';

const { chromium } = require('playwright');
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const repo = path.resolve(__dirname, '..', '..');
const bin = process.env.HIGHLEVEL || path.join(repo, 'target', 'debug', 'highlevel');
const shots = process.env.SHOTS;
const started = [];

function check(what, ok) {
  if (!ok) throw new Error('not so: ' + what);
  console.log('  ok  ' + what);
}

/// Start `highlevel console` in a folder and give back its address.
function consoleIn(dir, env) {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, ['console', '--port', '0'], { cwd: dir, env: { ...process.env, HIGHLEVEL_OFFLINE: '1', ...(env || {}) } });
    started.push(child);
    let said = '';
    child.stdout.on('data', (data) => {
      said += data;
      const found = said.match(/http:\/\/\S+/);
      if (found) resolve(found[0]);
    });
    child.on('exit', () => reject(new Error('the console stopped: ' + said)));
  });
}

/// Start `highlevel dev` in a folder and give back its console's address,
/// and what it has said so far.
function devIn(dir, env) {
  return new Promise((resolve, reject) => {
    const args = ['dev', '--port', '18765', '--console-port', '0', '--no-queue', '--no-schedule'];
    const child = spawn(bin, args, { cwd: dir, env: { ...process.env, HIGHLEVEL_OFFLINE: '1', ...(env || {}) } });
    started.push(child);
    let said = '';
    child.stderr.on('data', (data) => { said += data; });
    child.stdout.on('data', (data) => {
      said += data;
      const found = said.match(/Console\s+(http:\/\/\S+)/);
      // Stopped as Ctrl-C stops it, which stops what it started too.
      const stop = () => new Promise((done) => { child.once('exit', done); child.kill('SIGINT'); });
      if (found) resolve({ url: found[1], said: () => said, stop });
    });
    child.on('exit', () => reject(new Error('dev stopped: ' + said)));
  });
}

/// Start `highlevel dev` in a folder with no project: a work directory of
/// projects. Gives back its console's address, and a way to stop it.
function workspaceIn(dir, env) {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, ['dev', '--console-port', '0'], { cwd: dir, env: { ...process.env, HIGHLEVEL_OFFLINE: '1', ...(env || {}) } });
    started.push(child);
    let said = '';
    child.stderr.on('data', (data) => { said += data; });
    child.stdout.on('data', (data) => {
      said += data;
      const found = said.match(/Highlevel console: (http:\/\/\S+)/);
      const stop = () => new Promise((done) => { child.once('exit', done); child.kill('SIGINT'); });
      if (found) resolve({ url: found[1], said: () => said, stop });
    });
    child.on('exit', () => reject(new Error('dev stopped: ' + said)));
  });
}

const entry = (dir, file) => JSON.parse(fs.readFileSync(path.join(dir, 'highlevel', file), 'utf8'));
const has = (dir, file) => fs.existsSync(path.join(dir, 'highlevel', file));

async function main() {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'highlevel-console-'));
  const empty = path.join(work, 'bookshop');
  const shop = path.join(work, 'shop');
  fs.mkdirSync(empty);
  fs.cpSync(path.join(repo, 'examples', 'shop'), shop, { recursive: true });
  // The folder stands for a Laravel app: a first apply writes code only into one.
  fs.writeFileSync(path.join(shop, 'artisan'), '');

  // A stand-in for Claude Code: signed in, and it answers one request by
  // calling Highlevel's tools over MCP, as the real one does.
  const fake = path.join(work, 'claude');
  fs.writeFileSync(fake, fs.readFileSync(path.join(__dirname, 'fake-claude.js'), 'utf8'), { mode: 0o755 });
  // And one for OpenCode: signed in to a provider, and it calls Highlevel's tools as OpenCode does.
  const fakeOpenCode = path.join(work, 'opencode');
  fs.writeFileSync(fakeOpenCode, fs.readFileSync(path.join(__dirname, 'fake-opencode.js'), 'utf8'), { mode: 0o755 });

  // Stand-ins for what `highlevel new` runs to make a Go app: the Laravel
  // CLI cannot reach the network, so making the app stops at its first step.
  const tools = path.join(work, 'tools');
  fs.mkdirSync(tools);
  const tool = (name, body) => fs.writeFileSync(path.join(tools, name), '#!/bin/sh\n' + body + '\n', { mode: 0o755 });
  tool('laravel', 'case "$1" in --version) echo "Laravel CLI 1.0.0";; new) echo "Creating a Laravel for Go app: $2"; echo "could not reach the network" >&2; exit 1;; esac');
  for (const name of ['go', 'npm', 'npx']) tool(name, 'exit 0');

  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: shots ? 2 : 1 });
  global.failedPage = page;
  // WALK_SLOW=4 runs the page four times slower, as a busy CI runner may: a check that races shows itself.
  if (process.env.WALK_SLOW) await (await page.context().newCDPSession(page)).send('Emulation.setCPUThrottlingRate', { rate: Number(process.env.WALK_SLOW) });
  page.setDefaultTimeout(8000);
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(e.message));
  // The console asks in a dialog of its own; the browser's is never used.
  page.on('dialog', (d) => { errors.push('the browser’s own dialog: ' + d.message()); d.accept(); });
  const shot = async (name) => { if (shots) await page.screenshot({ path: path.join(shots, name + '.png') }); };
  const press = (label) => page.click('button:has-text("' + label + '")');
  const labelled = (label) => '.drawer .field:has(.field-label:text-is("' + label + '"))';
  const settled = () => page.waitForFunction(() => !document.body.classList.contains('busy'));
  // A section of the studio, from the bar down the side.
  const go = (section) => page.click('.nav-item[data-section="' + section + '"]');

  console.log('A work directory: highlevel dev in a folder with no project');
  // A home of its own, where the stand-in for the Laravel CLI's installer puts it.
  const home = path.join(work, 'home');
  const projects = path.join(work, 'projects');
  const laravelAt = path.join(home, '.laravel', 'bin', 'laravel');
  fs.mkdirSync(path.dirname(laravelAt), { recursive: true });
  fs.mkdirSync(projects);
  const asked = [];
  page.on('request', (r) => asked.push(r.url()));
  const ws = await workspaceIn(projects, {
    HOME: home,
    HIGHLEVEL_CLAUDE: fake,
    HIGHLEVEL_SETUP_LARAVEL: `echo "==> Installing the Laravel CLI"; printf '#!/bin/sh\\necho "Laravel CLI 5.20.0"\\n' > '${laravelAt}'; chmod +x '${laravelAt}'; echo "Installed."`,
  });
  check('dev says where the projects are kept', ws.said().includes('Your projects are kept in ' + fs.realpathSync(projects)));
  await page.goto(ws.url);
  await page.waitForSelector('.welcome');
  check('the first visit greets, and says what Highlevel is', (await page.innerText('.welcome h1')).includes('Describe it high level.') && (await page.innerText('.welcome .lead')).includes('Highlevel generates the app'));
  check('and where the projects are kept', (await page.innerText('.welcome')).includes(fs.realpathSync(projects)));
  check('the level lines are drawn behind it', await page.isVisible('canvas.field') || !(await page.evaluate(() => !!document.createElement('canvas').getContext('webgl'))));
  await shot('ws-1-welcome');
  const sounding = () => page.getAttribute('.ws-top .sound-toggle', 'aria-pressed');
  check('sounds are on until turned off', (await sounding()) === 'true');
  await page.click('.ws-top .sound-toggle');
  check('the switch turns them off, and they stay off', (await sounding()) === 'false' && (await page.evaluate(() => localStorage.getItem('highlevel-sound'))) === 'off');
  await page.click('.ws-top .sound-toggle');
  check('and on again', (await sounding()) === 'true');
  check('the header links to the repository to star it', (await page.getAttribute('.ws-top .gh-star', 'href')) === 'https://github.com/hlorg/highlevel');
  check('and, offline, never asks GitHub for its count', !asked.some((u) => u.includes('api.github.com')) && (await page.innerText('.ws-top .gh-count')) === '');

  await press('Choose a stack');
  await page.waitForSelector('.stack-state.ok, .stack-state.warn', { timeout: 30000 });
  check('it asks which stack to build in: PHP, Go or Rust', (await page.$$eval('.stack-card', (cards) => cards.map((c) => c.dataset.stack))).join() === 'php,go,rust');
  check('each with its mark', (await page.locator('.stack-card .stack-logo svg.brand-mark').count()) === 3);
  await page.click('.stack-card[data-stack="go"]');
  check('a stack picked is the one kept', await page.isVisible('.stack-card[data-stack="go"].on') && (await page.evaluate(() => localStorage.getItem('highlevel-stack'))) === 'go');
  check('an agent is offered, optional and recommended, Claude Code first', (await page.innerText('.agent-pick .rec')) === 'Optional, recommended' && (await page.getAttribute('.agent-option:has-text("Claude Code")', 'aria-checked')) === 'true');
  check('and it can be skipped', await page.isVisible('.agent-option.none:has-text("Skip for now")'));
  check('Claude Code, OpenCode and Grok Build are each offered', (await page.$$eval('.agent-option:not(.none):not(.soon) strong', (els) => els.map((e) => e.textContent))).join() === 'Claude Code,OpenCode,Grok Build');
  await page.click('.agent-option:has-text("Grok Build")');
  check('Grok Build chosen is the one kept, and Setup installs it', (await page.evaluate(() => localStorage.getItem('highlevel-agent'))) === 'grok');
  await page.click('.agent-option:has-text("Claude Code")');
  await shot('ws-2-stack');
  await press('Continue');
  await page.waitForSelector('.tool-row:not(.skeleton)', { timeout: 30000 });
  check('then the tools Laravel for Go needs, with the one missing to install', (await page.innerText('.tools-step h1')) === 'Install what Laravel for Go needs' && await page.isVisible('.tool-row.missing:has-text("Laravel CLI")'));
  check('and the agent’s, already here', await page.isVisible('.tool-row.ok:has-text("Claude Code")'));
  await shot('ws-3-tools');
  await page.click('.tool-row.missing:has-text("Laravel CLI") button:has-text("Install")');
  await page.waitForSelector('.tools-step h1:text-is("Laravel for Go is ready on this machine")', { timeout: 30000 });
  const installed = await page.innerText('.setup-log');
  check('installing shows what the installer says, as it says it', installed.includes('==> Installing the Laravel CLI') && installed.includes('Installed.'));
  check('and the tool is found once it is in', fs.existsSync(laravelAt) && await page.isVisible('.tool-row.ok:has-text("Laravel CLI")') && (await page.locator('.tool-row.missing').count()) === 0);
  await shot('ws-3-installed');
  await press('On to projects');
  await page.waitForSelector('.projects-empty');
  check('the projects are listed, none yet, with a way to make the first', (await page.innerText('.projects-empty')).includes('A project is one app in one folder'));
  await shot('ws-4-projects');

  await page.click('.projects-empty .btn');
  await page.waitForSelector('.modal');
  check('a new project asks for a name, in the stack chosen', (await page.getAttribute('.modal .choice:has-text("Laravel for Go")', 'aria-checked')) === 'true');
  await page.fill('.modal .name-input', '9 lives');
  await press('Create project');
  check('a name that cannot be a folder is refused before anything is made', (await page.innerText('.modal .refused')).includes('begins with a letter') && fs.readdirSync(projects).length === 0);
  await page.fill('.modal .name-input', 'Yoga Studio');
  check('the folder it goes in is shown as the name is typed', (await page.innerText('.modal .folder-hint')).includes('yoga_studio'));
  await page.fill('.modal textarea', 'A booking app for a yoga studio');
  if (await page.isChecked('.modal .make-now input')) await page.uncheck('.modal .make-now input');
  await shot('ws-5-new');
  await press('Create project');
  await page.waitForSelector('.studio .home', { timeout: 30000 });
  const made = JSON.parse(fs.readFileSync(path.join(projects, 'yoga_studio', 'highlevel', 'app.json'), 'utf8'));
  check('created, its entries are written in a folder of its own, for Go', made.name === 'yoga_studio' && JSON.stringify(made.targets) === '["go"]');
  check('and without making the app, as asked', !fs.existsSync(path.join(projects, 'yoga_studio', 'go.mod')));
  check('the project opens at its own address, at its home', page.url().endsWith('/#/p/yoga_studio') || page.url().includes('/p/yoga_studio'));
  check('with the agent first', await page.isVisible('.home .ask-hero'));
  await page.waitForSelector('.dock .msg.you:has-text("A booking app for a yoga studio")', { timeout: 20000 });
  check('which is asked at once what the app is, as it was described', true);
  await page.waitForSelector('.dock .turn-end, .dock .msg.note.bad', { timeout: 30000 });
  await shot('ws-6-project');
  await page.click('.project-switch');
  // The menu opens at once, and reads the work directory's projects as it does.
  await page.waitForSelector('.project-menu .menu-item:has-text("Yoga Studio")');
  check('the switcher lists the work directory’s projects, by name', (await page.innerText('.project-menu')).includes('Yoga Studio'));
  await page.keyboard.press('Escape');
  await page.goto(ws.url.replace(/\/?$/, '/') + '#/');
  await page.waitForSelector('.project-card:not(.add)');
  check('and the project is listed in the work directory', (await page.locator('.project-card:not(.add)').count()) === 1 && /Yoga Studio/i.test(await page.innerText('.project-card:not(.add)')));
  await shot('ws-7-projects');
  await page.goto('about:blank');
  await ws.stop();

  console.log('Setup installs one tool after another, and a reload does not lose the rest');
  // A PATH of the system's own commands and stand-ins only, so that Go and the
  // Laravel CLI are missing whatever this machine has; each installer takes a moment.
  const qHome = path.join(work, 'queue-home');
  const qBin = path.join(work, 'queue-bin');
  for (const dir of [qHome, qBin]) fs.mkdirSync(dir, { recursive: true });
  for (const name of ['sh', 'bash', 'cat', 'chmod', 'mkdir', 'sleep', 'sed', 'grep', 'uname', 'env', 'head', 'tr', 'cut', 'ls', 'rm', 'mv', 'cp', 'touch', 'dirname', 'basename', 'id', 'awk']) {
    const at = require('child_process').execFileSync('sh', ['-c', 'command -v ' + name + ' || true']).toString().trim();
    if (at.startsWith('/')) fs.symlinkSync(at, path.join(qBin, name));
  }
  fs.writeFileSync(path.join(qBin, 'node'), '#!/bin/sh\necho v22.11.0\n', { mode: 0o755 });
  fs.writeFileSync(path.join(qBin, 'npm'), '#!/bin/sh\necho 10.9.0\n', { mode: 0o755 });
  const goAt = path.join(qHome, '.local', 'go', 'bin', 'go');
  const laravelBin = path.join(qHome, '.laravel', 'bin', 'laravel');
  // QUEUE_SLEEP shortens the installs, to see a reload that comes after the first has ended.
  const installer = (said, at, version) => `echo "==> ${said}"; sleep ${process.env.QUEUE_SLEEP || 5}; mkdir -p '${path.dirname(at)}'; printf '#!/bin/sh\\necho "${version}"\\n' > '${at}'; chmod +x '${at}'; echo "Installed."`;
  const qWs = await workspaceIn((fs.mkdirSync(path.join(work, 'queue-projects')), path.join(work, 'queue-projects')), {
    HOME: qHome,
    PATH: qBin,
    HIGHLEVEL_SETUP_GO: installer('Installing Go', goAt, 'go version go1.27.0 linux/amd64'),
    HIGHLEVEL_SETUP_LARAVEL: installer('Installing the Laravel CLI', laravelBin, 'Laravel CLI 1.0.0'),
  }).catch((e) => { throw e; });
  await page.goto(qWs.url);
  await page.evaluate(() => { localStorage.setItem('highlevel-welcomed', 'yes'); localStorage.setItem('highlevel-stack', 'go'); localStorage.setItem('highlevel-agent', 'no'); });
  await page.goto(qWs.url.replace(/\/?$/, '/') + '#/setup/tools');
  await page.waitForSelector('.tool-row:not(.skeleton)', { timeout: 30000 });
  const missing = await page.$$eval('.tool-row.missing', (rows) => rows.map((r) => r.textContent));
  check('with Go and the Laravel CLI missing, Setup offers to install both', missing.length === 2 && missing.some((t) => t.includes('Go')) && missing.some((t) => t.includes('Laravel CLI')) && await page.isVisible('button:has-text("Install all 2")'));
  await press('Install all 2');
  await page.waitForSelector('.tool-version:text-is("Waiting")');
  check('one installs while the other waits its turn', (await page.locator('.tool-version:text-is("Installing")').count()) === 1);
  await page.reload();
  await page.waitForSelector('.tool-row:not(.skeleton)', { timeout: 30000 });
  // However far the installs got before the reload, it draws each tool as done, installing or waiting: none is dropped.
  const states = await page.$$eval('.tool-row', (rows) => rows.map((r) => (r.classList.contains('ok') ? 'done' : r.classList.contains('now') ? 'installing' : r.querySelector('.tool-version').textContent)));
  check('reloaded, the one still to come is still waiting, or installing: ' + states.join(', '), states.every((s) => ['done', 'installing', 'Waiting'].includes(s)));
  await page.waitForSelector('.tools-step h1:text-is("Laravel for Go is ready on this machine")', { timeout: 30000 });
  check('and both are installed, one after the other', fs.existsSync(goAt) && fs.existsSync(laravelBin) && (await page.locator('.tool-row.missing').count()) === 0);
  check('with nothing left queued, and no install refused', (await page.evaluate(() => sessionStorage.getItem('highlevel-install-queue'))) === null && !(await page.isVisible('.toast.bad')));
  await page.goto('about:blank');
  await qWs.stop();

  console.log('Making a Go app from the work directory, start to finish, with no agent');
  // Stand-ins for every program `highlevel new` runs for Go: the Laravel CLI
  // writes the go-react kit's files that matter here, Go answers each command
  // as Laravel for Go does, and a file in the home folder makes one step fail.
  const kitHome = path.join(work, 'kit-home');
  const kitTools = path.join(work, 'kit-tools');
  const kitProjects = path.join(work, 'kit-projects');
  for (const dir of [kitHome, kitTools, kitProjects]) fs.mkdirSync(dir, { recursive: true });
  const kitTool = (name, body) => fs.writeFileSync(path.join(kitTools, name), '#!/bin/sh\n' + body + '\n', { mode: 0o755 });
  kitTool('laravel', [
    'case "$1" in',
    '  --version) echo "Laravel CLI 1.0.0";;',
    '  new) echo "Creating a Laravel for Go app: $2"',
    '    if [ -f "$HOME/offline" ]; then echo "curl error 28 while downloading https://github.com/laravel/go-react-starter-kit: Operation timed out" >&2; exit 1; fi',
    '    mkdir -p "$2/resources/js"',
    '    printf "module app\\n\\ngo 1.27\\n\\nrequire go.laravel.com v0.2.0\\n" > "$2/go.mod"',
    '    printf \'{"dependencies": {"@ui-sdk/react": "^0.1.0"}}\' > "$2/package.json"',
    '    printf "createInertiaApp({});\\n" > "$2/resources/js/app.tsx"',
    '    printf "APP_KEY=\\nAPP_URL=http://localhost:8000\\nDATABASE_URL=postgres://postgres@127.0.0.1/laravel\\n" > "$2/.env.example"',
    '    echo "Done.";;',
    'esac',
  ].join('\n'));
  kitTool('npx', 'echo "npx $*"');
  kitTool('npm', 'case "$1" in --version) echo 10.9.0;; install) mkdir -p node_modules; echo "added 1 package";; run) if [ "$2" = build ]; then mkdir -p public/build; echo "{}" > public/build/manifest.json; fi; echo "npm $*";; *) echo "npm $*";; esac');
  kitTool('node', 'echo v22.11.0');
  kitTool('go', [
    'case "$1 $2" in',
    '  "version"*) echo "go version go1.27.0 linux/amd64";;',
    '  "env GOVERSION") echo go1.27.0;;',
    '  "env GOTOOLCHAIN") echo auto;;',
    '  "mod tidy") if [ -f "$HOME/no-modules" ]; then echo "go: go.laravel.com@v0.2.0: dial tcp: lookup proxy.golang.org: no such host" >&2; exit 1; fi; printf "\nrequire modernc.org/sqlite v1.40.0\n" >> go.mod; echo "go: tidied";;',
    '  "run .") case "$3" in',
    '      key:generate) sed -i "s/^APP_KEY=.*/APP_KEY=base64:c3RhbmQtaW4ta2V5LWZvci10aGUtd2Fsay10ZXN0cw==/" .env; echo "Application key set.";;',
    '      migrate) mkdir -p database; touch database/database.sqlite; echo "Migrated.";;',
    '      migrate:status) echo "2026_01_01_000000_create_users_table ... ran";;',
    '      highlevel:user) echo "Made the user $4."; echo "Its password, made at random: Xy7-secret-42"; echo "It is shown this once. Run the command again with --password to set another.";;',
    '    esac;;',
    'esac',
  ].join('\n'));
  const kitWs = await workspaceIn(kitProjects, { HOME: kitHome, PATH: kitTools + path.delimiter + process.env.PATH });
  const kitBase = kitWs.url.replace(/\/?$/, '/');
  await page.goto(kitWs.url);
  await page.evaluate(() => {
    localStorage.clear();
    localStorage.setItem('highlevel-welcomed', 'yes');
    localStorage.setItem('highlevel-stack', 'go');
    localStorage.setItem('highlevel-agent', 'no');
  });
  await page.goto(kitBase + '#/new');
  await page.waitForSelector('.modal');
  check('with the agent skipped, a new project asks no description for it', !(await page.isVisible('.modal textarea')));
  await page.waitForFunction(() => ![...document.querySelectorAll('.modal .choice-state')].some((e) => /Checking/.test(e.textContent)), null, { timeout: 30000 });
  check('once its tools are checked, the app is made with the project', await page.isChecked('.modal .make-now input') && !(await page.isDisabled('.modal .make-now input')));
  await page.fill('.modal .name-input', 'Yoga Studio');
  await page.fill('.modal input[type=email]', 'ada@example.com');
  await press('Create project');
  await page.waitForSelector('.making', { timeout: 30000 });
  check('the making page names the project as it is set up', /Setting up Yoga Studio|Yoga Studio is ready/.test(await page.innerText('.making-head')));
  await page.waitForSelector('.making-head h1:has-text("Yoga Studio is ready")', { timeout: 60000 });
  const steps = await page.$$eval('.make-steps li', (items) => items.map((i) => i.className + ' ' + i.textContent));
  check('every step it took is listed, and done', steps.length >= 6 && steps.every((s) => /^ok /.test(s)));
  const notes = await page.innerText('.made-notes');
  check('made, it says how to sign in, with the email given', notes.includes('Sign in to the app') && notes.includes('ada@example.com'));
  check('and the password made for it, shown this once, with a way to copy it',
    (await page.innerText('.made-notes code.secret')) === 'Xy7-secret-42' && notes.includes('Shown this once') && await page.isVisible('.made-notes button[aria-label="Copy the password"]'));
  check('and how to run it, from the project’s folder', (await page.innerText('.made-notes .run-commands')).trim() === 'cd ' + path.join(kitProjects, 'yoga_studio') + '\nhighlevel dev');
  const logBox = await page.evaluate(() => { const l = document.querySelector('.make-log'); return l ? l.scrollHeight - l.clientHeight - l.scrollTop : 0; });
  check('the log is kept scrolled to its end', logBox < 4);
  await shot('ob-1-made');
  await press('Open the project');
  await page.waitForSelector('.studio .home', { timeout: 15000 });
  check('the project opens at its home, made', !(await page.isVisible('.home .make-card')));
  check('with no agent: the home starts with the data, not a question to an agent', (await page.innerText('.ask-hero')).includes('Start with the data') && await page.isVisible('.ask-hero button:has-text("Add the first model")'));
  check('and the agent’s dock is closed, with a way to add one', !(await page.isVisible('.dock .dock-body')) && await page.isVisible('.ask-hero button:has-text("Add an agent")'));
  await shot('ob-2-home');

  // A download that does not get through: the page says so in words, and keeps what was typed.
  fs.writeFileSync(path.join(kitHome, 'offline'), '');
  await page.goto(kitBase + '#/new');
  await page.waitForSelector('.modal');
  await page.waitForFunction(() => ![...document.querySelectorAll('.modal .choice-state')].some((e) => /Checking/.test(e.textContent)), null, { timeout: 30000 });
  await page.fill('.modal .name-input', 'Rock Gym');
  await page.fill('.modal input[type=email]', 'bo@example.com');
  await press('Create project');
  await page.waitForSelector('.making button:has-text("Make it again")', { timeout: 30000 });
  check('a failed make says it was not finished', (await page.innerText('.making-head h1')) === 'The app was not finished');
  const trouble = await page.innerText('.make-trouble');
  check('and names the cause in words, with what to do', trouble.includes('A download did not get through'));
  check('with nothing made, it says making it again starts afresh, not that it carries on', (await page.innerText('.making-head p')).includes('Nothing was made, so making it again starts afresh') && !trouble.includes('carries on'));
  check('and with no app yet, applying is not the way on that the top bar puts first', !(await page.isVisible('header.top .btn.primary')));
  await shot('ob-3-failed');
  await press('Open the project');
  await page.waitForSelector('.home .make-card');
  check('the project’s home offers to make it again, with the email given kept', (await page.inputValue('.make-card input[type=email]')) === 'bo@example.com' && await page.isVisible('.make-card button:has-text("Make the app again")'));
  fs.rmSync(path.join(kitHome, 'offline'));

  // Stopped part-way: the project says so, and making it again carries on.
  fs.writeFileSync(path.join(kitHome, 'no-modules'), '');
  await page.goto(kitBase + '#/new');
  await page.waitForSelector('.modal');
  await page.waitForFunction(() => ![...document.querySelectorAll('.modal .choice-state')].some((e) => /Checking/.test(e.textContent)), null, { timeout: 30000 });
  await page.fill('.modal .name-input', 'Tea Room');
  await press('Create project');
  await page.waitForSelector('.making button:has-text("Make it again")', { timeout: 60000 });
  check('a make that stops part-way names the step', (await page.innerText('.make-log')).includes('go mod tidy'));
  await page.goto(kitBase + '#/');
  await page.waitForSelector('.project-card:has-text("Tea Room")');
  check('the work directory marks it as not finished, not as made', (await page.innerText('.project-card:has-text("Tea Room") .pstate')).includes('Not finished'));
  check('and the one made as made', !(await page.isVisible('.project-card:has-text("Yoga Studio") .pstate.warn')));
  await shot('ob-4-unfinished');
  await page.click('.project-card:has-text("Tea Room")');
  await page.waitForSelector('.making, .home');
  check('opened again from this tab, it shows how its make ended, without the home drawn first', await page.isVisible('.making-head h1:has-text("The app was not finished")'));
  check('and with steps done, that making it again carries on from the one that stopped', (await page.innerText('.making-head p')).includes('carries on from the step that stopped'));
  await press('Open the project');
  await page.waitForSelector('.home .make-card');
  const card = await page.innerText('.make-card');
  check('its home says how far making it got, and what is next', card.includes('Finish making the app') && /\d+ of \d+ steps are done/.test(card) && card.includes('go mod tidy'));
  fs.rmSync(path.join(kitHome, 'no-modules'));
  await page.click('.make-card button:has-text("Finish making the app")');
  await page.waitForSelector('.making', { timeout: 15000 });
  await page.waitForSelector('.making-head h1:has-text("Tea Room is ready"), .making-head h1:has-text("The app was not finished")', { timeout: 60000 });
  check('finishing it carries on from that step, and makes it', await page.isVisible('.making-head h1:has-text("Tea Room is ready")'));

  // Setup, opened from a project, leads back to it.
  await page.goto(kitBase + '#/setup/tools/go/yoga_studio');
  await page.waitForSelector('.tool-row:not(.skeleton)', { timeout: 30000 });
  check('Setup opened from a project checks that project’s stack', (await page.innerText('.tools-step h1')).includes('Laravel for Go'));
  await page.click('button:has-text("Back to Yoga Studio")');
  await page.waitForSelector('.studio .home', { timeout: 15000 });
  check('and leads back to it', page.url().includes('yoga_studio'));

  // The console stopped under an open page: the page says so, and how to start it again.
  const beforeStop = errors.length;
  await kitWs.stop();
  await page.waitForSelector('.gone-bar', { timeout: 20000 });
  check('a page whose console has stopped says so, with the command that starts it', (await page.innerText('.gone-bar')).includes('highlevel dev') && await page.isVisible('.gone-bar button:has-text("Reload")'));
  await shot('ob-5-gone');

  // `highlevel dev` in a project with no app serves its console alone, to make it.
  const gym = path.join(kitProjects, 'rock_gym');
  const alone = await workspaceIn(gym, { HOME: kitHome, PATH: kitTools + path.delimiter + process.env.PATH });
  check('dev in a project with no app says so, and serves its console alone', alone.said().includes('There is no app here to run yet') && alone.said().includes('the console is served alone'));
  await page.goto(alone.url);
  // While its console was stopped, the page's polls were refused: that, and nothing else, is expected.
  errors.splice(beforeStop, Infinity, ...errors.slice(beforeStop).filter((e) => !/^Failed to load resource: net::ERR_(EMPTY_RESPONSE|CONNECTION_REFUSED|CONNECTION_RESET)$/.test(e)));
  await page.waitForSelector('.home .make-card');
  check('whose home makes the app', await page.isVisible('.make-card button:has-text("Make the app")'));
  await page.goto('about:blank');
  await alone.stop();

  console.log('The wizard, from an empty folder');
  await page.goto(await consoleIn(empty, { PATH: tools + path.delimiter + process.env.PATH }));
  await page.waitForSelector('.wizard');
  await shot('wizard-1-app');
  check('the wizard asks which language the app is for', (await page.locator('.choice input[name=lang]').count()) === 3 && await page.isChecked('.choice:has-text("PHP") input'));
  await page.fill('.wizard-card input[type=text]', 'Book Shop');
  await press('Continue');
  check('a name that is not lowercase is refused', await page.isVisible('.refused'));
  await page.fill('.wizard-card input[type=text]', 'bookshop');
  await page.check('.choice:has-text("Go") input');
  check('and says the folder is not that app yet', (await page.innerText('.where')).includes('not a Laravel for Go app yet'));
  await press('Continue');
  await page.selectOption('.prim:has-text("Mail") select', 'log');
  await shot('wizard-2-runs-on');
  await press('Continue');
  await page.check('text=Anyone may register an account');
  await shot('wizard-3-api');
  await press('Continue');
  await page.click('.templates >> text=Shop');
  await shot('wizard-4-entities');
  await press('Continue');
  await page.selectOption('.access-row:has-text("Customer") select', 'admins');
  check('it asks whether the app has pages', await page.isChecked('.choice:has-text("With pages") input'));
  await shot('wizard-5-access');
  await press('Continue');
  check('each step shows the command that does the same', (await page.locator('.plan .plan-cmd').allInnerTexts()).includes('highlevel add policy Customer list,show=authenticated create,update,delete=role:admin'));
  check('starting the project names the language', (await page.locator('.plan .plan-cmd').allInnerTexts()).includes('highlevel init --name bookshop --lang go'));
  await press('Create the app');
  await page.waitForSelector('button:has-text("Open the project")');
  await shot('wizard-6-create');
  const app = entry(empty, 'app.json');
  check('the app entry has the name, the language, the mail service and the API', app.name === 'bookshop' && app.targets[0] === 'go' && app.primitives.mail === 'log' && app.apis[0].register === true);
  check('and the language chosen is its one target: no php left from starting the project', JSON.stringify(app.targets) === '["go"]');
  check('the models are written', entry(empty, 'models/Order.json').fields.length === 5 && has(empty, 'models/Customer.json'));
  check('the policy chosen is written', entry(empty, 'policies/CustomerPolicy.json').rules.delete[0] === 'role:admin');
  check('each model is in the API', has(empty, 'controllers/v1/OrderController.json') && has(empty, 'requests/v1/StoreOrderRequest.json'));
  check('the pages are on', entry(empty, 'ui.json').api === 'v1');
  const making = await page.innerText('.make-app');
  check('and it ends with a button that makes the app around them, in this folder, from its kit',
    await page.isVisible('.make-app button:has-text("Make the app")') && making.includes('Laravel for Go app in this folder from the go-react kit') && making.includes('the Laravel CLI'));
  await page.click('.make-app summary:has-text("Or in a terminal")');
  check('or the same command, in a terminal in this folder', (await page.innerText('.make-app pre.commands')).trim() === 'highlevel new');
  await page.fill('.make-app input[type=email]', 'not an email');
  await press('Make the app');
  check('an email that is not one is refused before anything runs', (await page.innerText('.toast')).includes('is not an email address') && !(await page.isVisible('.make-log')));
  await page.fill('.make-app input[type=email]', '');
  await press('Make the app');
  await page.waitForSelector('.make-app button:has-text("Make the app again")', { timeout: 20000 });
  const log = await page.innerText('.make-log');
  check('pressed, it runs `highlevel new` here and shows what each step says', log.includes('$ highlevel new') && log.includes('==> laravel new bookshop --go') && log.includes('could not reach the network'));
  check('and when the kit cannot be made, the folder is as it was', log.includes('Nothing was made: this folder is as it was.') && fs.readdirSync(empty).join() === 'highlevel');
  check('a step that fails for another reason than a missing program sends nobody to Setup', !(await page.isVisible('.make-app button:has-text("Install it with Setup")')));
  await shot('wizard-7-make-failed');
  await press('Open the project');
  await page.waitForSelector('.home .make-card');
  const makeCard = await page.innerText('.make-card');
  check('the project opens at its home, which says the app was not made, why, and how to make it again',
    (await page.innerText('.home h1')) === 'Bookshop' && makeCard.includes('Did not finish') && makeCard.includes('could not reach the network') && await page.isVisible('.make-card button:has-text("Make the app again")'));
  check('and asks the agent first', await page.isVisible('.home .ask-hero'));
  await shot('wizard-7-home');
  await go('storyboard');
  await page.waitForSelector('#lane-Order');
  check('the storyboard shows a lane for each model', (await page.locator('.lane').count()) === 2);
  // Nothing is wrong yet: the header says there is no app, once, and in no colour of a problem.
  const top = async () => (await page.innerText('.top-mid')) + ' | ' + (await page.innerText('.top-end'));
  check('the header says “No app yet”, as no problem', (await page.innerText('.top-mid .pill.noapp')) === 'No app yet' && !(await page.isVisible('.top-mid .pill.bad')));
  check('and neither it nor the storyboard says the apply is blocked', !/Blocked|blocked/.test(await top()) && !/blocked/i.test(await page.innerText('.stage')));
  await shot('wizard-7-storyboard');

  // Not an app yet: apply is refused, says why and how on, and goes ahead once told to.
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review');
  check('the review says the folder is not an app yet', (await page.innerText('.drawer-review')).includes('This folder is not a Laravel for Go app yet'));
  check('once, with the consent, and not as a blocked apply', !/Apply is blocked/.test(await page.innerText('.drawer-review')) && await page.isVisible('.drawer-review label.check:has-text("Write the code here all the same")'));
  await page.click('.drawer-foot button');
  await page.waitForSelector('.refused');
  check('apply is refused there, with the way to make the app', (await page.innerText('.refused')).includes('Make the app') && !has(empty, 'state/app.json'));
  check('and the consent says what it costs', (await page.innerText('.drawer-review .consent-cost')).includes('only while its files are left as Highlevel wrote them'));
  await shot('review-no-app');
  await page.check('.drawer-review label.check:has-text("Write the code here all the same") input');
  await page.click('.drawer-foot button');
  await settled();
  check('and writes the code once told to', has(empty, 'state/app.json'));
  const noAppDone = await page.innerText('.drawer-review');
  check('then says what it wrote, and that `highlevel new` makes the app around it',
    /\d+ files written\./.test(noAppDone) && noAppDone.includes('There is no app here to run it yet') && noAppDone.includes('Make the app'));
  check('with no steps for an app that is not there', !/conform|highlevel\.css|npm run|migrate/.test(noAppDone));
  check('and the header still says there is no app, not that all is well', (await page.innerText('.top-mid .pill.noapp')) === 'No app yet' && !/No problems/.test(await top()));
  await shot('review-no-app-written');
  await page.keyboard.press('Escape');

  console.log('The storyboards of the example app');
  await page.goto(await consoleIn(shop, { HIGHLEVEL_CLAUDE: fake, HIGHLEVEL_OPENCODE: fakeOpenCode }));
  await page.waitForSelector('.home');
  check('a project opens at its home', (await page.innerText('.home h1')) === 'Shop' && await page.isVisible('.nav-item.on[data-section="home"]'));
  await go('storyboard');
  await page.waitForSelector('#lane-Order');
  check('a section has an address of its own', (await page.evaluate(() => location.hash)) === '#/storyboard');
  check('five models and two jobs are drawn', (await page.locator('.lane:not(.flow)').count()) === 5 && (await page.locator('.lane.job-lane').count()) === 2);
  check('the actions and the notifications have lanes of their own', (await page.locator('.lane.action-lane').count()) === 5 && (await page.locator('.lane.note-lane').count()) === 2);
  check('the table is drawn from the resource', (await page.locator('#lane-Order .rows th').allInnerTexts()).join(' ').toUpperCase().includes('NUMBER'));
  await shot('board');

  // A model: add a field, which also joins the table and the forms.
  await page.click('#lane-Order .frame >> nth=0');
  await press('+ Field');
  await page.fill('.field-form input >> nth=0', 'gift_note');
  await page.selectOption('.field-form select >> nth=0', 'longtext');
  await page.check('.field-form >> text=May be empty');
  await shot('entity-add-field');
  await press('Add field');
  await settled();
  const order = () => entry(shop, 'domains/sales/models/Order.json');
  check('the field is in the model', order().fields.some((f) => f.name === 'gift_note' && f.type === 'longtext' && f.optional));
  check('and in the table and both forms', entry(shop, 'domains/sales/resources/v1/OrderResource.json').fields.includes('gift_note')
    && entry(shop, 'domains/sales/requests/v1/StoreOrderRequest.json').fields.includes('gift_note')
    && entry(shop, 'domains/sales/requests/v1/UpdateOrderRequest.json').fields.includes('gift_note'));

  // A change the app would not be valid with is refused, and says why.
  await page.click('.pick-row:has-text("gift_note")');
  await page.selectOption('.field-form select >> nth=0', 'belongs_to');
  await press('Save field');
  await page.waitForSelector('.refused');
  check('a relation to nothing is refused and nothing is written', order().fields.find((f) => f.name === 'gift_note').type === 'longtext');
  await shot('entity-refused');
  await press('Cancel');

  // Rename through the same form: the operation that renames it everywhere.
  await page.click('.pick-row:has-text("gift_note")');
  await page.fill('.field-form input >> nth=0', 'gift_message');
  await press('Save field');
  await settled();
  check('a renamed field is renamed in the forms too', order().fields.some((f) => f.name === 'gift_message')
    && entry(shop, 'domains/sales/requests/v1/StoreOrderRequest.json').fields.includes('gift_message'));

  // A value of an enum is renamed from its field, wherever it is named, and back.
  await page.click('.pick-row:has-text("status")');
  await page.selectOption('[data-rename-value] select', 'shipped');
  await page.fill('[data-rename-value] input', 'sent');
  await shot('entity-rename-value');
  await page.click('[data-rename-value] button');
  await settled();
  const status = () => order().fields.find((f) => f.name === 'status');
  check('a value is renamed in the field, the steps and the forms', JSON.stringify(status().values) === '["draft","paid","sent"]'
    && entry(shop, 'domains/sales/actions/ShipPaidOrders.json').steps[1].do[0].set.status === 'sent'
    && JSON.stringify(entry(shop, 'domains/sales/forms/Order.json').sections[2].fields[0].when.status) === '["paid","sent"]');
  await page.fill('[data-rename-value] input', 'shipped');
  await page.click('[data-rename-value] button');
  await settled();
  await press('Cancel');

  // Table: a filter and the order of columns.
  await page.click('#lane-Order .frame >> nth=1');
  await page.check('.sec:has-text("Filters") >> text=number');
  await settled();
  check('a filter ticked is in the controller', entry(shop, 'domains/sales/controllers/v1/OrderController.json').filters.includes('number'));
  await page.click('.ordered li:has-text("gift_message") button[title="Remove"]');
  await settled();
  check('a column removed leaves the resource', !entry(shop, 'domains/sales/resources/v1/OrderResource.json').fields.includes('gift_message'));
  await shot('table');

  // Forms.
  await page.click('#lane-Order .frame >> nth=2');
  await page.click('.ordered li:has-text("owner") button[title="Remove"]');
  await settled();
  check('an input removed leaves the request', !entry(shop, 'domains/sales/requests/v1/StoreOrderRequest.json').fields.includes('owner'));
  await shot('form');

  // Access.
  await page.click('#lane-Order .frame >> nth=4');
  await page.selectOption('.access-edit tr:has-text("delete") select', 'role');
  await page.fill('.access-edit tr:has-text("delete") input', 'manager');
  await page.click('.access-edit tr:has-text("delete") button:has-text("Add")');
  await settled();
  check('a role added is in the policy', entry(shop, 'domains/sales/policies/OrderPolicy.json').rules.delete.includes('role:manager'));
  await shot('access');

  // Hooks.
  await page.click('#lane-Order .frame >> nth=5');
  await page.selectOption('.drawer .inline select >> nth=0', 'updated');
  await page.click('.drawer .inline button:has-text("Add")');
  await settled();
  check('a hook added becomes an event and a listener', has(shop, 'domains/sales/events/OrderUpdated.json') && has(shop, 'domains/sales/listeners/SendReceiptOnOrderUpdated.json'));
  await shot('hooks');

  // A job: add a step that uses an earlier result, and a schedule.
  await page.click('#job-PruneDrafts .frame >> nth=0');
  await press('+ Step');
  await page.selectOption('.step-form select.fn', 'log.warning');
  await page.fill('.step-form input >> nth=0', '$message');
  await page.fill('.step-form input >> nth=-1', '$any_removed');
  await shot('job-add-step');
  await press('Add step');
  await settled();
  const prune = () => entry(shop, 'domains/sales/jobs/PruneDrafts.json');
  check('the step is written as a call', JSON.stringify(prune().steps[4]) === JSON.stringify({ call: 'log.warning', args: ['$message'], when: '$any_removed' }));
  await page.fill('.drawer input[list="cadences"]', 'every 5 minutes');
  await press('Schedule');
  await settled();
  check('the schedule is added', JSON.stringify(entry(shop, 'schedules.json')).includes('every 5 minutes'));
  check('the job is drawn with its steps', (await page.locator('#job-PruneDrafts .frame').count()) === 7);
  await shot('job');

  // Actions: steps of every kind, blocks inside blocks, and the endpoints that run them.
  await page.keyboard.press('Escape');
  await page.locator('#action-ShipPaidOrders').scrollIntoViewIfNeeded();
  check('an action is drawn with what calls it and its steps', (await page.locator('#action-PayOrder .frame').count()) === 9);
  await shot('action-lanes');
  await page.click('#action-ShipPaidOrders .frame >> nth=0');
  await shot('action');
  await page.click('.drawer .block button:has-text("+ Step")');
  await page.selectOption('.step-form select.kind', 'dispatch');
  await page.selectOption(labelled('Job') + ' select', 'SendReceipt');
  await page.fill(labelled('Order (Order)') + ' input', '$order');
  await page.fill('.step-form .cond input >> nth=0', '$order.total');
  await page.selectOption('.step-form .cond select', 'is.at_least');
  await page.fill('.step-form .cond input >> nth=1', '100');
  await shot('action-add-step');
  await press('Add step');
  await settled();
  const ship = () => entry(shop, 'domains/sales/actions/ShipPaidOrders.json');
  check('a step is added inside the loop, with its condition', JSON.stringify(ship().steps[1].do[2]) === JSON.stringify({ dispatch: 'SendReceipt', args: ['$order'], when: { call: 'is.at_least', args: ['$order.total', 100] } }));
  await page.click('.drawer .pick-row:has(.step-line) >> nth=0');
  await page.fill(labelled('At most') + ' input', '50');
  await shot('action-edit-query');
  await press('Save step');
  await settled();
  check('a query is changed in its form and keeps the rest', ship().steps[0].limit === 50 && ship().steps[0].where.status === 'paid' && ship().steps[0].sort === 'created_at');

  await page.click('#lane-Order .f-endpoints a.jobref >> nth=0');
  check('an action named on the board is a link to its lane, and the section stays', (await page.evaluate(() => location.hash)) === '#/storyboard' && await page.isVisible('#lane-Order'));
  // A frame opens from its caption: the rows below it link to the lanes they name.
  await page.click('#lane-Order .frame.f-endpoints .cap');
  await page.fill(labelled('Called') + ' input', 'settle');
  await page.selectOption(labelled('Runs') + ' select', 'PayOrder');
  await page.selectOption(labelled('Who may') + ' select', 'role:admin');
  await shot('endpoints');
  await page.click('.drawer .actions button:text-is("Add")');
  await settled();
  check('an endpoint is added with who may call it', entry(shop, 'domains/sales/controllers/v1/OrderController.json').endpoints.some((e) => e.name === 'settle' && e.action === 'PayOrder')
    && JSON.stringify(entry(shop, 'domains/sales/policies/OrderPolicy.json').rules.settle) === '["role:admin"]');
  check('and is drawn on the model', (await page.locator('#lane-Order .endpoints li').count()) === 6);
  await page.selectOption('[data-rename-endpoint] select', 'settle');
  await page.fill('[data-rename-endpoint] input', 'settle_up');
  await page.click('[data-rename-endpoint] button');
  await settled();
  check('an endpoint is renamed with its rule', entry(shop, 'domains/sales/controllers/v1/OrderController.json').endpoints.some((e) => e.name === 'settle_up')
    && JSON.stringify(entry(shop, 'domains/sales/policies/OrderPolicy.json').rules.settle_up) === '["role:admin"]' && !entry(shop, 'domains/sales/policies/OrderPolicy.json').rules.settle);
  await page.fill('[data-rename-endpoint] input', 'settle');
  await page.click('[data-rename-endpoint] button');
  await settled();

  await page.click('.rail-head:has-text("Actions") .add');
  await page.fill('.drawer input >> nth=0', 'ReopenOrder');
  await page.selectOption(labelled('Is given') + ' select', 'Order');
  await page.selectOption('.step-form select.kind', 'update');
  await page.fill(labelled('The record') + ' input', '$order');
  await press('+ Field');
  await page.selectOption('.step-form .field-row select', 'status');
  await page.fill('.step-form .field-row input', 'draft');
  await shot('new-action');
  await press('Create action');
  await settled();
  check('an action is created in its domain, changing the record it is given', JSON.stringify(entry(shop, 'domains/sales/actions/ReopenOrder.json').steps[0]) === JSON.stringify({ update: '$order', set: { status: 'draft' } }));

  await page.click('#note-OrderPaid .frame >> nth=0');
  await page.fill(labelled('Subject') + ' input', 'Thank you for order {order.number}');
  await page.check('.drawer >> text=kept in the app');
  await press('+ Value');
  const keptRow = '.drawer .field-row:has(input[placeholder="a value, or $name"]) input';
  await page.fill(keptRow + ' >> nth=0', 'order_id');
  await page.fill(keptRow + ' >> nth=1', '$order.id');
  await page.fill(labelled('Title') + ' input', 'Paid: {order.number}');
  await page.selectOption(labelled('Tone') + ' select', 'success');
  await shot('notification');
  await page.click('.drawer .actions button:text-is("Save")');
  await settled();
  const paid = entry(shop, 'domains/sales/notifications/OrderPaid.json');
  check('a notification is changed: what it says and how it goes out', paid.subject === 'Thank you for order {order.number}' && paid.via.includes('database') && paid.via.includes('mail') && paid.data.order_id === '$order.id');
  check('and what the bell shows of it', JSON.stringify(paid.notice) === JSON.stringify({ title: 'Paid: {order.number}', tone: 'success' }));
  await page.locator('#note-OrderPaid').scrollIntoViewIfNeeded();
  await shot('notification-lane');

  // A new job and a new model.
  await page.click('.rail-head:has-text("Jobs") .add');
  await page.fill('.drawer input >> nth=0', 'Welcome');
  await page.selectOption('.drawer .field:has-text("Is given") select', 'Customer');
  await page.fill('.step-form input >> nth=0', '$customer.name');
  await press('Create job');
  await settled();
  check('a job is created with its parameter', entry(shop, 'jobs/Welcome.json').params[0].type === 'Customer');
  await page.click('.rail-head:has-text("Models") .add');
  await page.fill('.drawer input >> nth=0', 'Coupon');
  await page.fill('.drawer .field-row input >> nth=0', 'code');
  await press('Create model');
  await settled();
  check('a model is created with its policy and its resource in the API', has(shop, 'models/Coupon.json') && has(shop, 'policies/CouponPolicy.json') && has(shop, 'controllers/v1/CouponController.json'));

  // The art board: zoomed with its tools and keys, panned by dragging, with a map of the whole.
  console.log('The art board and the entry points');
  await page.click('.drawer .close').catch(() => {});
  const zoom = () => page.evaluate(() => Number(document.querySelector('.canvas').style.zoom || 1));
  const at = () => page.evaluate(() => { const b = document.querySelector('.board'); return [b.scrollLeft, b.scrollTop]; });
  await page.keyboard.press('0');
  check('the board is at its actual size', (await zoom()) === 1 && (await page.innerText('.stage-tools .pct')) === '100%');
  await page.click('.stage-tools button >> nth=0');
  check('the tools zoom out', (await zoom()) === 0.8 && (await page.innerText('.stage-tools .pct')) === '80%');
  await page.keyboard.press('f');
  const fitted = await page.evaluate(() => { const b = document.querySelector('.board'); return [b.scrollWidth - b.clientWidth, Number(document.querySelector('.canvas').style.zoom)]; });
  check('fit brings the whole width into view', fitted[0] <= 4 && fitted[1] < 0.8);
  await page.keyboard.press('0');
  check('the map shows every lane', !(await page.isHidden('.minimap')) && (await page.locator('.minimap .mm').count()) === (await page.locator('.lane[data-map]').count()));
  await page.click('.rail a:has-text("PayOrder")');
  await page.waitForFunction(() => document.querySelector('.board').scrollTop > 400);
  const still = async () => { let was; do { was = await at(); await page.waitForTimeout(120); } while (String(was) !== String(await at())); };
  await still();
  const before = await at();
  const box = await page.locator('.board').boundingBox();
  await page.mouse.move(box.x + 700, box.y + 500);
  await page.mouse.down();
  await page.mouse.move(box.x + 540, box.y + 380, { steps: 6 });
  await page.mouse.up();
  const after = await at();
  check('dragging pans the board', after[0] - before[0] === 160 && after[1] - before[1] === 120);
  check('and a drag is not a click', !(await page.isVisible('.drawer')));
  await page.mouse.click(box.x + box.width - 60, box.y + box.height - 120);
  check('the map moves the view', (await at())[0] !== after[0] || (await at())[1] !== after[1]);
  await shot('artboard');

  // Entry points: every way in, and what happens then.
  await go('entry');
  await page.waitForSelector('.wf');
  const ways = await page.locator('.wf').count();
  check('every entry point is listed and drawn', ways > 30 && ways === (await page.locator('.ep-link').count()) && String(ways) === (await page.innerText('.nav-item[data-section="entry"] .nav-n')).trim());
  const kinds = await page.evaluate(() => ['http', 'schedule', 'command', 'event'].map((k) => document.querySelectorAll('.wf-' + k).length));
  check('by what lets them in: the API, the clock, the terminal, a record', String(kinds) === '37,3,1,2' && ways === 43);
  const pay = '#ep-post-api-v1-orders-id-pay';
  await page.click('.ep-link:has-text("/orders/{id}/pay")');
  await page.waitForFunction((id) => { const r = document.querySelector(id).getBoundingClientRect(); return r.left > 200 && r.left < 400; }, pay);
  check('an endpoint is drawn from who gets in to what comes back',
    (await page.locator(pay + ' .node-gate .exit').allInnerTexts()).join(' ') === '401 404 403'
    && (await page.innerText(pay + ' .region-action > .region-head')).includes('PayOrder')
    && (await page.innerText(pay + ' .node-answer >> nth=-1')).startsWith('200'));
  check('with what its steps refuse', (await page.locator(pay + ' .node-fail .exit').allInnerTexts()).join(' ') === '409 422');
  check('and what it sets off: a notification and a job, drawn beside it',
    (await page.locator(pay + ' .wf-spawns .node-note').count()) === 1 && (await page.innerText(pay + ' .wf-spawns .region-job > .region-head')).includes('SendReceipt'));
  await shot('entry-pay');
  await page.click(pay + ' .node-write');
  await page.waitForSelector('.drawer .step-form');
  check('a step opens in its action', (await page.innerText('.drawer-head')).includes('PayOrder') && (await page.locator(pay + ' .node-write.on').count()) === 1);
  await page.click(pay + ' .node-gate:has-text("Allowed")');
  await page.waitForSelector('.drawer h3:has-text("Order")').catch(() => {});
  check('and a check opens where it is decided: the policy', (await page.innerText('.drawer-head')).toLowerCase().includes('policy'));
  await page.click('.drawer .close');
  check('a schedule runs its job', (await page.innerText('.wf-schedule >> nth=0')).includes('PruneDrafts') && (await page.locator('.wf-schedule >> nth=0').locator('.node-step').count()) >= 4);
  check('a record changing starts what listens', (await page.innerText('.wf-event >> nth=0')).includes('SendReceipt'));

  // The play button: a dry run of an entry point, played back over its cards.
  const played = (id) => page.waitForSelector(id + '[data-played=done]');
  const ended = (status) => page.waitForFunction((want) => { const el = document.querySelector('.drawer-play .outcome-status'); return el && el.textContent === want; }, status);
  const ran = (sel) => page.locator(sel).evaluateAll((els) => els.map((el) => el.dataset.ran || '-').join(','));
  const allRan = async (sel, state) => (await ran(sel)).split(',').every((got) => got === state);
  check('every entry point has a play button', (await page.locator('.wf .play').count()) === ways);
  await page.click(pay + ' .play');
  await ended('200');
  await played(pay);
  check('play runs it dry and shows the answer it would give',
    (await page.innerText(pay + ' .ran-chip')) === '200' && (await page.innerText('.outcome pre')).includes('"status": "paid"') && (await page.innerText('.outcome-asked')).includes('/api/v1/orders/1/pay'));
  check('each card says what happened there',
    (await ran(pay + ' .node-gate')) === 'done,done,done'
    && (await page.innerText(pay + ' .node-gate >> nth=0')).includes('is signed in')
    && (await ran(pay + ' .node-fail')) === 'skipped,skipped'
    && (await page.innerText(pay + ' .node-write .ran')).includes('“draft” → “paid”')
    && (await ran(pay + ' .node-answer >> nth=-1')) === 'done');
  check('and what it set off: the notification sent, the job run from the queue',
    (await ran(pay + ' .wf-spawns .node-note')) === 'sent' && (await allRan(pay + ' .wf-spawns .region-job', 'done'))
    && (await page.locator(pay + ' .wf-spawns .region-job > .region-head .ran').allInnerTexts()).some((said) => said.includes('on a queue worker')));
  check('the drawer lists what it would do, and what stands in for code written by hand',
    (await page.locator('.fx-write').count()) === 1 && (await page.innerText('.fx-tell')).includes('Tells Ada Lovelace') && (await page.innerText('.fx-tell .mail')).includes('order A-1001')
    && (await page.innerText('.fx-start >> nth=0')).includes('SendReceipt') && (await page.locator('[data-pretend=send_receipt]').count()) === 1
    && (await page.locator('.trace-row').count()) > 10);
  await shot('play');
  await page.selectOption('[data-scenario=as]', 'guest');
  await page.click('.play-again');
  await ended('401');
  await played(pay);
  check('played again as nobody, it stops at the door',
    (await ran(pay + ' .node-gate')) === 'refused,-,-' && (await page.locator(pay + ' .node-write[data-ran]').count()) === 0 && (await page.innerText(pay + ' .ran-chip')) === '401'
    && (await page.innerText('.drawer-play .sec >> nth=0')).includes('Nothing is written'));
  await page.selectOption('[data-scenario=as]', '1');
  await page.selectOption('[data-scenario=id]', '2');
  await page.click('.play-again');
  await ended('409');
  await played(pay);
  check('on an order that is not a draft, a step refuses and the action is undone',
    (await ran(pay + ' .node-fail')) === 'refused,-' && (await ran(pay + ' .region-action')) === 'undone' && (await page.innerText('.outcome pre')).includes('is not a draft'));
  await shot('play-refused');
  await page.selectOption('[data-scenario=id]', '0');
  await page.click('.play-again');
  await ended('404');
  await played(pay);
  check('and a record that does not exist is not found', (await ran(pay + ' .node-gate')) === 'done,refused,-');
  // By now the form for a new order no longer asks for its owner, which the database needs: a dry run finds that out.
  const broken = '#ep-post-api-v1-orders';
  await page.evaluate((id) => focusId(id.slice(1)), broken);
  await page.click(broken + ' .play');
  await ended('500');
  await played(broken);
  check('a request the code would choke on says why', (await page.innerText('.outcome-broke')).includes('owner would be left empty') && (await ran(broken + ' .node-write')) === 'failed' && (await page.innerText(broken + ' .ran-chip')) === '500');
  const create = '#ep-post-api-v1-customers';
  await page.evaluate((id) => focusId(id.slice(1)), create);
  await page.click(create + ' .play');
  await ended('201');
  await played(create);
  check('creating a record is played with values that fit', (await ran(create + ' .node-write')) === 'done' && (await page.inputValue('[data-input=name]')) !== '' && (await page.locator('.fx-write').count()) === 1);
  await page.fill('[data-input=name]', '');
  await page.click('.play-again');
  await ended('422');
  await played(create);
  check('what is sent can be changed: without a name it does not fit', (await ran(create + ' .node-input')) === 'refused' && (await page.innerText('.outcome pre')).includes('name field is required') && (await page.locator('.fx-write').count()) === 0);
  const shipped = '#ep-post-api-v1-orders-ship-paid';
  await page.evaluate((id) => focusId(id.slice(1)), shipped);
  await page.click(shipped + ' .play');
  await ended('200');
  await played(shipped);
  check('a loop and a called action are played through',
    (await ran(shipped + ' .region-each')) === 'done' && (await page.innerText(shipped + ' .region-each .node-write .ran')).includes('“shipped”')
    && (await page.innerText(shipped + ' .region-action .region-action > .region-head .ran')).includes('revenue ='));
  const nightly = await page.locator('.wf-schedule:has-text("PruneDrafts") >> nth=0').getAttribute('id');
  await page.evaluate((id) => focusId(id), nightly);
  await page.click('#' + nightly + ' .play');
  await ended('Due');
  check('a schedule is played as the scheduler, at the next minute it is due', /^\d{4}-\d\d-\d\d \d\d:\d\d$/.test(await page.inputValue('[data-scenario=now]')) && (await page.innerText('.outcome-asked')).startsWith('The scheduler, at'));
  await page.fill('[data-pretend=prune_drafts]', '4');
  await page.click('.play-again');
  await page.waitForFunction(() => { const el = document.querySelector('.drawer-play .fx-log'); return el && el.textContent.includes('removed: 4'); });
  await played('#' + nightly);
  check('its job is played, with what its hand-written code is said to return', (await allRan('#' + nightly + ' .region-job', 'done')) && (await page.innerText('#' + nightly + ' .ran-chip')) === 'due');
  await page.fill('[data-scenario=now]', '2026-01-01 00:01');
  await page.click('.play-again');
  await ended('Nothing due');
  check('at a minute it is not due, it says so', (await page.innerText('#' + nightly + ' .ran-chip')) === 'nothing due');
  const command = '#' + await page.locator('.wf-command >> nth=0').getAttribute('id');
  await page.evaluate((id) => focusId(id.slice(1)), command);
  await page.click(command + ' .play');
  await ended('Exit 0');
  check('a command is played as it is run', (await page.innerText('.outcome-asked')).includes('php artisan job:prune-drafts') && (await page.innerText('.outcome pre')).includes('PruneDrafts ran'));
  await page.selectOption('[data-scenario=queue]', 'queue');
  await page.click('.play-again');
  await page.waitForFunction(() => document.querySelector('.drawer-play .outcome pre').textContent.includes('handed to the queue'));
  check('and with --queue, its job is handed to a queue worker', (await page.innerText('.outcome-asked')).includes('--queue') && (await page.innerText(command + ' .ran-chip')) === 'exit 0');
  const happened = await page.locator('.wf-event >> nth=0').getAttribute('id');
  await page.evaluate((id) => focusId(id), happened);
  await page.click('#' + happened + ' .play');
  await ended('Done');
  await played('#' + happened);
  check('and so is a record changing', (await ran('#' + happened + ' .node-trigger')) === 'done' && (await ran('#' + happened + ' .region-job >> nth=0')) === 'done');
  await page.click(pay + ' .ran-clear');
  check('a dry run is cleared from the board', (await page.locator(pay + ' [data-ran]').count()) === 0 && (await page.locator(pay + ' .ran-chip').count()) === 0 && (await page.locator(shipped + ' [data-ran]').count()) > 5);
  await page.keyboard.press('Escape');
  await page.fill('.rail-filter', 'settle');
  check('the list is narrowed by what is typed', (await page.locator('.ep-link:visible').count()) === 1 && (await page.locator('.wf:visible').count()) === 1);
  await page.fill('.rail-filter', '');
  check('and comes back', (await page.locator('.wf:visible').count()) === ways);
  await page.fill('.rail-filter', 'no such thing');
  check('or says that nothing matches', await page.isVisible('.ep-none'));
  await page.fill('.rail-filter', '');
  await page.keyboard.press('Escape');
  await shot('entry');

  // Composing: a new way in is made with its work, and its steps are added on the workflow.
  await page.click('.new-entry');
  await page.selectOption('[data-new=model]', 'Order');
  await page.fill('[data-new=name]', 'cancel');
  check('a new endpoint names its action and shows its address', (await page.inputValue('[data-new=work]')) === 'CancelOrder' && (await page.innerText('.new-address')) === 'POST /api/v1/orders/{id}/cancel');
  await page.selectOption('[data-new=allow]', 'role:admin');
  await page.fill('[data-new=about]', 'Cancels an order that was not paid.');
  await page.selectOption('.step-form select.kind', 'update');
  await page.fill(labelled('The record') + ' input', '$order');
  await press('+ Field');
  await page.selectOption('.step-form .field-row select', 'note');
  await page.fill('.step-form .field-row input', 'cancelled');
  await shot('compose');
  await press('Create it');
  await settled();
  const cancel = '#ep-post-api-v1-orders-id-cancel';
  await page.waitForSelector(cancel);
  const cancelled = () => entry(shop, 'domains/sales/actions/CancelOrder.json');
  check('one form makes the endpoint, its action and its rule',
    JSON.stringify(cancelled().params) === '[{"name":"order","type":"Order"}]' && JSON.stringify(cancelled().steps) === '[{"update":"$order","set":{"note":"cancelled"}}]'
    && entry(shop, 'domains/sales/controllers/v1/OrderController.json').endpoints.some((e) => e.name === 'cancel' && e.action === 'CancelOrder')
    && JSON.stringify(entry(shop, 'domains/sales/policies/OrderPolicy.json').rules.cancel) === '["role:admin"]'
    && entry(shop, 'glossary.json').terms.CancelOrder === 'Cancels an order that was not paid.');
  check('and leaves it open for its next step', (await page.innerText('.drawer-head')).includes('CancelOrder') && (await page.locator('.drawer .step-form').count()) === 1
    && (await page.locator(cancel + ' .add-last .add-point.on').count()) === 1);
  await page.selectOption('.step-form select.fn', 'log.info');
  await page.fill('.step-form input >> nth=0', '$order.number');
  await press('Add step');
  await settled();
  check('the next step is added at the end', cancelled().steps.length === 2 && cancelled().steps[1].call === 'log.info');
  await page.hover(cancel + ' .region-action');
  await page.click(cancel + ' .region-action .stem > .add-point');
  await page.waitForSelector('.drawer .editing .step-form');
  await page.selectOption('.step-form select.kind', 'fail');
  await page.fill('.step-form input >> nth=0', 'A paid order cannot be cancelled.');
  await page.fill('.step-form .cond input >> nth=0', '$order.status');
  await page.selectOption('.step-form .cond select', 'is.equal');
  await page.fill('.step-form .cond input >> nth=1', 'paid');
  await shot('compose-step');
  await press('Add step');
  await settled();
  check('a plus on the line puts a step in between', cancelled().steps.length === 3 && cancelled().steps[1].fail === 'A paid order cannot be cancelled.' && cancelled().steps[2].call === 'log.info');
  await page.click(cancel + ' .add-first .add-point');
  await page.waitForSelector('.drawer .editing .step-form');
  await page.selectOption('.step-form select.fn', 'log.warning');
  await page.fill('.step-form input >> nth=0', 'cancelling');
  await press('Add step');
  await settled();
  check('or before the first', cancelled().steps.length === 4 && cancelled().steps[0].call === 'log.warning' && 'update' in cancelled().steps[1]);
  await page.keyboard.press('Escape');
  await page.click(cancel + ' .play');
  await ended('204');
  await played(cancel);
  check('what was composed is played at once', (await ran(cancel + ' .node-write')) === 'done' && (await ran(cancel + ' .node-fail')) === 'skipped' && (await page.innerText('.fx-write')).includes('cancelled'));
  await page.selectOption('[data-scenario=id]', '2');
  await page.click('.play-again');
  await ended('422');
  await played(cancel);
  check('and its refusal undoes the write before it', (await ran(cancel + ' .region-action')) === 'undone' && (await page.locator('.fx-write.undone').count()) === 1);
  await page.keyboard.press('Escape');
  const had = await page.evaluate(() => ['schedule', 'event'].map((k) => document.querySelectorAll('.wf-' + k).length));
  await page.click('.new-entry');
  await page.selectOption('[data-new=how]', 'schedule');
  await page.fill('[data-new=cadence]', 'hourly');
  await page.fill('[data-new=work]', 'Tidy');
  await page.fill('.step-form input >> nth=0', 'tidying');
  await press('Create it');
  await settled();
  check('a schedule is composed with its job', entry(shop, 'jobs/Tidy.json').steps[0].call === 'log.info' && JSON.stringify(entry(shop, 'schedules.json')).includes('"Tidy"')
    && (await page.locator('.wf-schedule').count()) === had[0] + 1);
  await page.click('.new-entry');
  await page.selectOption('[data-new=how]', 'record');
  await page.selectOption('[data-new=model]', 'Customer');
  await page.selectOption('[data-new=moment]', 'deleted');
  await page.fill('[data-new=work]', 'ForgetCustomer');
  await page.fill('.step-form input >> nth=0', '$customer.name');
  await press('Create it');
  await settled();
  check('and a record changing with the job that listens', JSON.stringify(entry(shop, 'domains/sales/jobs/ForgetCustomer.json').params) === '[{"name":"customer","type":"Customer"}]'
    && (await page.locator('.wf-event').count()) === had[1] + 1 && (await page.innerText('.wf-event:has-text("Customer deleted")')).includes('ForgetCustomer'));
  await page.click('.new-entry');
  await page.selectOption('[data-new=model]', 'Order');
  await page.fill('[data-new=name]', 'cancel');
  await press('Create it');
  check('a name that is taken is refused, and nothing is made', (await page.innerText('.drawer .refused')).includes('already is an action called CancelOrder'));
  await page.keyboard.press('Escape');
  await go('storyboard');
  await page.waitForSelector('#lane-Order');
  check('the storyboard is where it was left', (await at())[1] > 400);

  // The function library: every function a step can call, called with arguments, and the tests of the app's own.
  await page.click('.rail-foot >> text=Function library');
  await page.waitForSelector('.library');
  const shelf = async (kind) => page.locator('.fn-card.fn-' + kind).count();
  check('the library lists the actions, the native functions and the standard ones', (await shelf('action')) === (await page.evaluate(() => actions().length)) && (await shelf('native')) === 2 && (await shelf('standard')) > 50);
  await page.waitForSelector('.tests-sum:not([data-passed=""])');
  const sum = async () => page.evaluate(() => { const el = document.querySelector('.tests-sum'); return [Number(el.dataset.passed), Number(el.dataset.failed)]; });
  const first = await sum();
  check('the tests of the actions are played as the library opens', first[0] + first[1] === 10 && (await page.locator('.test-chip.is-ok, .test-chip.is-bad').count()) === 5);
  // Further up, a second trigger was added that starts SendReceipt when an order changes. A test of PayOrder expects it once.
  check('and one of them has caught what an earlier edit changed', first[1] === 1 && (await page.innerText('#fn-PayOrder .test-chip')).includes('1 of 3 fails'));
  await page.click('#fn-PayOrder');
  await page.waitForSelector('.test-row.is-bad .test-problems');
  check('saying what happened in place of what was expected', (await page.innerText('.test-row.is-bad .test-problems')) === 'it started SendReceipt, SendReceipt, where SendReceipt was expected');
  await page.fill('.rail-filter', 'slug');
  check('the library is filtered as it is typed in', (await page.locator('.fn-card:visible').count()) === 1);
  await page.click('#fn-str\\.slug');
  await page.fill('[data-arg=text]', 'Hello World');
  await page.click('[data-call]');
  await page.waitForSelector('.fn-result');
  check('a standard function is called with arguments', (await page.innerText('.fn-result .fn-value')) === '"hello-world"');
  await shot('function-call');
  await page.fill('.rail-filter', '');
  await page.click('#fn-prune_drafts');
  await page.fill('[data-arg=older_than_days]', '30');
  await page.fill('[data-arg-pretend]', '7');
  await page.click('[data-call]');
  await page.waitForSelector('.fn-result .fx-note');
  check('a native function answers with what it is taken to return, and says it was not run', (await page.innerText('.fn-result .fn-value')) === '7' && (await page.innerText('.fn-result .fx-note')).includes('was not run'));

  // A test for an action of the app: tried, kept as what is expected, and played.
  const reopen = () => entry(shop, 'domains/sales/actions/ReopenOrder.json');
  const row = (name, state) => '.test-row[data-test="' + name + '"]' + (state ? '[data-state=' + state + ']' : '');
  check('an action with no test says so', (await page.innerText('#fn-ReopenOrder .test-chip')) === 'no tests');
  await page.click('#fn-ReopenOrder');
  await page.click('[data-test-new]');
  await page.fill('[data-test-field=name]', 'a paid order is a draft again');
  await page.fill('[data-given=order]', '1');
  await page.fill('[data-test-field=records]', '{"Order": [{"id": 1, "status": "paid"}]}');
  await page.click('[data-test-try]');
  await page.waitForSelector('.test-tried .outcome');
  check('a test is tried as a dry run before it is kept', (await page.innerText('.test-tried')).includes('status paid → draft'));
  await page.click('[data-test-keep]');
  check('what it did becomes what is expected', (await page.inputValue('[data-test-field=expect]')) === 'works'
    && JSON.parse(await page.inputValue('[data-test-field=leaves]')).Order[0].status === 'draft' && (await page.inputValue('[data-test-field=tells]')) === 'none');
  await shot('test-form');
  await page.click('[data-test-save]');
  await page.waitForSelector(row('a paid order is a draft again', 'ok'));
  const kept = reopen().tests[0];
  check('the test is written with the action, and passes', kept.given.order === 1 && kept.records.Order[0].status === 'paid' && kept.expect.returns === undefined && kept.expect.records.Order[0].status === 'draft' && kept.expect.tells.length === 0
    && (await page.innerText('#fn-ReopenOrder .test-chip')).includes('1 test passes'));

  // A test that does not hold says what happened in its place.
  await page.click('[data-test-new]');
  await page.fill('[data-test-field=name]', 'a draft is refused');
  await page.fill('[data-given=order]', '1');
  await page.fill('[data-test-field=records]', '{"Order": [{"id": 1, "status": "draft"}]}');
  await page.selectOption('[data-test-field=expect]', 'fails');
  await page.fill('[data-test-field=fails]', 'It is a draft already.');
  await page.click('[data-test-save]');
  await page.waitForSelector(row('a draft is refused', 'bad'));
  check('a failing test says what happened instead', (await page.innerText(row('a draft is refused') + ' .test-problems')).includes('it did not refuse') && (await page.innerText('#fn-ReopenOrder .test-chip')).includes('1 of 2 fails')
    && (await sum())[1] === first[1] + 1 && (await page.getAttribute('.tests-sum', 'class')).includes('is-bad'));
  await shot('test-failing');
  // The action is made to do what the test says: a step that refuses a draft, put in first.
  const action = entry(shop, 'domains/sales/actions/ReopenOrder.json');
  action.steps.unshift({ fail: 'It is a draft already.', when: { call: 'is.equal', args: ['$order.status', 'draft'] } });
  fs.writeFileSync(path.join(shop, 'highlevel', 'domains/sales/actions/ReopenOrder.json'), JSON.stringify(action, null, 2));
  await page.waitForSelector(row('a draft is refused', 'ok'), { timeout: 15000 });
  check('the tests are played again when the steps change, wherever they are changed', (await page.innerText('#fn-ReopenOrder .test-chip')).includes('2 tests pass') && (await sum())[1] === first[1]);
  await page.click(row('a draft is refused'));
  await page.fill('[data-test-field=name]', 'a draft stays as it is');
  await page.click('[data-test-save]');
  await page.waitForSelector(row('a draft stays as it is', 'ok'));
  check('a test is changed and renamed in place', reopen().tests.map((t) => t.name).join('|') === 'a paid order is a draft again|a draft stays as it is');
  await page.click(row('a draft stays as it is') + ' .x');
  await page.click('.ask button:has-text("Remove it")');
  await settled();
  check('and removed', reopen().tests.length === 1 && (await page.locator('.test-row').count()) === 1);
  await shot('library');

  // Native functions, settings, the raw entry.
  await page.click('.rail-foot >> text=Declare a native function');
  check('the native functions are listed as written', (await page.locator('.drawer .tag.ok').count()) === 2);
  await shot('functions');
  await page.click('.rail-foot >> text=Storyboard');
  await page.waitForSelector('#lane-Order');
  await page.click('.rail-foot >> text=App settings');
  await page.fill('.drawer input >> nth=1', 'Europe/London');
  await press('Save settings');
  await settled();
  check('the settings are saved', entry(shop, 'app.json').timezone === 'Europe/London');
  await press('Edit as JSON');
  await page.fill('.json', '{ "kind": "app" }');
  await press('Save');
  await page.waitForSelector('.refused');
  check('a raw entry the app is not valid with is refused', entry(shop, 'app.json').name === 'shop');

  // Design: the look of the app's own pages, as tokens over the kit's, seen in light and dark.
  await go('design');
  await page.waitForSelector('.design .dz-preview.dz-dark');
  const ui = () => entry(shop, 'ui.json');
  const previewVar = (mode, name) => page.evaluate(([m, n]) => getComputedStyle(document.querySelector('.dz-preview.dz-' + m)).getPropertyValue('--t-' + n).trim(), [mode, name]);
  check('the pages are listed with their paths', (await page.locator('.dz-pages tbody tr').count()) === (await page.evaluate(() => S.state.ui.screens.length)) && (await page.innerText('.dz-pages')).includes('/coupons') && (await page.innerText('.dz-pages')).includes('/orders'));
  check('the previews start from the app’s tokens', (await previewVar('light', 'primary')) === ui().tokens.light.primary && (await previewVar('dark', 'background')) === 'oklch(0.145 0 0)');
  await page.click('.dz-preset:has-text("Rose")');
  check('a preset is seen at once in both modes, before it is saved', (await previewVar('light', 'primary')) === 'oklch(0.586 0.253 17.585)' && (await previewVar('dark', 'primary')) === 'oklch(0.712 0.194 13.428)' && !ui().tokens.light.primary.includes('17.585'));
  await page.locator('#dz-shape .dz-option:has-text("Corners") .dz-slider').fill('0.875');
  check('the corners are seen as the slider moves', (await previewVar('light', 'radius')) === '0.875rem' && (await page.innerText('#dz-shape .dz-slider-value')).includes('14px'));
  await page.click('.dz-pane:not(.on)');
  await page.locator('.dz-row[data-token="dark:background"] .dz-value').fill('oklch(0.2 0.02 260)');
  await page.locator('.dz-row[data-token="dark:card"] .dz-value').fill('oklch(0.145 0 0)');
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('the tokens are saved, and what says the same as the kit is left out', ui().tokens.light.radius === '0.875rem' && ui().tokens.dark.background === 'oklch(0.2 0.02 260)' && ui().tokens.light.primary === 'oklch(0.586 0.253 17.585)' && !('card' in ui().tokens.dark) && ui().icons.Order === 'Receipt');
  await page.click('.rail-foot >> text=Import a shadcn theme');
  await page.fill('.dz-paste', ':root {\n  --radius: 0.5rem;\n  --primary: oklch(0.541 0.281 293.009);\n  --font-sans: Inter, sans-serif;\n}\n.dark {\n  --primary: 263.4 70% 50.4%;\n}\n@theme inline {\n  --color-primary: var(--primary);\n}');
  await page.click('.drawer-foot .btn.primary');
  check('a theme pasted as CSS comes into the draft', (await previewVar('dark', 'primary')) === 'hsl(263.4 70% 50.4%)' && (await previewVar('light', 'font-sans')) === 'Inter, sans-serif');
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('and takes the place of the tokens there were', JSON.stringify(ui().tokens) === JSON.stringify({ theme: { 'font-sans': 'Inter, sans-serif' }, light: { primary: 'oklch(0.541 0.281 293.009)', radius: '0.5rem' }, dark: { primary: '263.4 70% 50.4%' } }));
  await page.click('.rail-foot >> text=Export as a registry item');
  await page.waitForSelector('.dz-export');
  const item = JSON.parse(await page.innerText('.dz-export'));
  check('the tokens go out as a shadcn registry item, whole', item.type === 'registry:theme' && item.cssVars.dark.primary === 'hsl(263.4 70% 50.4%)' && item.cssVars.light.background === 'oklch(1 0 0)');
  await shot('design');
  await page.click('.drawer-foot >> text=Close');
  // The app's shell: the sidebar or the header, and light and dark.
  check('the previews draw the page in the kit’s sidebar, with a heading for each domain', (await page.locator('.dz-preview.dz-light .sh-side.v-inset .sh-label:text-is("Sales")').count()) === 1);
  await page.waitForSelector('.dz-preview.dz-light .sh-label:text-is("Sales") svg[data-icon="BadgeDollarSign"]');
  check('and the domain’s icon beside its heading, as the app draws it', (await page.locator('.dz-preview.dz-light .sh-label:text-is("Analytics") svg[data-icon="ChartLine"]').count()) === 1);
  await page.click('.dz-pane.on .sh-trigger');
  check('its button closes it to its icons', (await page.locator('.dz-preview.dz-light .sh-side.shut-icon').count()) + (await page.locator('.dz-preview.dz-dark .sh-side.shut-icon').count()) === 1);
  check('the bar above the page has a rule after its button, then the bell, the light/dark button and the account menu at its right',
    (await page.locator('.dz-preview.dz-light .sh-topbar .sh-trigger + .sh-rule').count()) === 1
    && (await page.locator('.dz-preview.dz-light .sh-topbar .sh-buttons > *').evaluateAll((els) => els.map((e) => e.className.split(' ').pop()))).join(' ') === 'sh-bell sh-toggle sh-account'
    && (await page.locator('.dz-preview.dz-light .sh-toggle[aria-label="Switch to dark mode"]').count()) === 1 && (await page.locator('.dz-preview.dz-dark .sh-toggle[aria-label="Switch to light mode"]').count()) === 1);
  check('and the sidebar has neither a light and dark row nor the user at its foot',
    (await page.locator('.dz-preview .sh-bar .sh-avatar').count()) === 0 && !(await page.innerText('.dz-preview.dz-light .sh-bar')).includes('Appearance'));
  const editing = await page.evaluate(() => S.design.mode);
  const other = editing === 'light' ? 'dark' : 'light';
  await page.click(`.dz-preview.dz-${editing} .sh-toggle`);
  check('the light/dark button turns the preview to the other mode', (await page.evaluate(() => S.design.mode)) === other);
  await page.click(`.dz-preview.dz-${other} .sh-toggle`);
  await page.click('.dz-layout:has-text("Header")');
  check('the header’s tabs give way before they reach its buttons', await page.evaluate(() => [...document.querySelectorAll('.dz-preview .sh-head')].every((head) => {
    const tabs = [...head.querySelectorAll('.sh-tab')].map((t) => t.getBoundingClientRect().right);
    return Math.max(...tabs) <= head.querySelector('.sh-buttons').getBoundingClientRect().left + 0.5;
  })));
  await page.click('.dz-preview.dz-light .sh-menu button');
  check('the header has a menu for a domain of more than one page, opened in one preview only', (await page.locator('.dz-preview.dz-light .sh-drop .sh-drop-link').count()) >= 2 && (await page.locator('.dz-preview.dz-dark .sh-drop').count()) === 0);
  await page.click('#dz-look .dz-option:has-text("Dark mode") .pg-switch');
  check('without a dark mode, the dark preview is set aside and the light/dark button cannot be had', (await page.locator('.dz-pane.unused').count()) === 1 && await page.isDisabled('#dz-look .dz-option:has-text("A light/dark button") .pg-switch') && (await page.locator('.dz-preview .sh-toggle').count()) === 0);
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('the navigation and the modes are saved, as far as they differ from the kit', JSON.stringify(ui().nav) === '{"layout":"header"}' && JSON.stringify(ui().appearance) === '{"dark":false}');
  await page.click('.dz-layout:has-text("Sidebar")');
  await page.click('#dz-look .dz-option:has-text("Dark mode") .pg-switch');
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('and the kit’s are left out', !('nav' in ui()) && !('appearance' in ui()));
  // Links at the top of the sidebar, or at its foot.
  await page.click('.dz-place.domain[data-key="domain:Analytics"] button:has-text("Bottom")');
  check('a domain moved to the bottom is drawn at the foot of the sidebar, smaller, in both previews, before it is saved',
    (await page.locator('.dz-preview .sh-bar > .sh-bottom:last-child .sh-link.small:has-text("Page views")').count()) === 2
    && (await page.locator('.dz-preview .sh-label:text-is("Analytics")').count()) === 0 && !('nav' in ui()));
  check('and a page of it is at the foot with it, until the domain comes back', await page.isDisabled('.dz-place[data-key="PageView"] button:has-text("Top")'));
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('saved, the entry names the domain at the bottom', JSON.stringify(ui().nav) === '{"bottom":["domain:Analytics"]}');
  await page.click('.dz-place.domain[data-key="domain:Analytics"] button:has-text("Top")');
  check('moved back, it is under its heading again, and the foot is empty', (await page.locator('.dz-preview .sh-bottom').count()) === 0 && (await page.locator('.dz-preview.dz-light .sh-label:text-is("Analytics")').count()) === 1);
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('and the entry says nothing of it', !('nav' in ui()));
  // The mark and the name beside it, and the shape.
  await page.click('#dz-mark .pg-seg button:has-text("Letters")');
  await page.fill('.dz-letters', 'Sh');
  check('letters are drawn as the mark as they are typed, in both previews', (await page.locator('.dz-preview .sh-logo.m-letters:has-text("Sh")').count()) === 2);
  await page.click('#dz-mark .pg-seg button:has-text("Icon")');
  await page.fill('#dz-mark .ip-search', 'ShoppingBag');
  await page.click('#dz-mark .dz-icon-pick[data-icon-name="ShoppingBag"]');
  await page.click('#dz-mark .dz-option:has-text("Name beside it") button:has-text("Its own")');
  await page.fill('.dz-brand-name', 'Northwind');
  check('the name is drawn beside the mark, and in the browser’s tab', (await page.innerText('.dz-preview.dz-light .sh-brand')).includes('Northwind') && (await page.innerText('.dz-tab-light')).includes('Northwind'));
  await page.click('#dz-shape .pg-seg button:has-text("Compact")');
  await page.click('#dz-shape .dz-shadow:has-text("Flat")');
  check('density and shadows are seen at once', (await page.evaluate(() => getComputedStyle(document.querySelector('.dz-preview.dz-light')).getPropertyValue('--d').trim())) === '0.9' && (await previewVar('light', 'shadow-sm')) === '0 0 #0000');
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('the brand and the shape are saved', JSON.stringify(ui().brand) === '{"name":"Northwind","icon":"ShoppingBag"}' && ui().tokens.theme.spacing === '0.225rem' && ui().tokens.light['shadow-sm'] === '0 0 #0000' && !('shadow-md' in ui().tokens.light));
  await page.click('#dz-mark .pg-seg button:has-text("Kit")');
  await page.click('#dz-mark .dz-option:has-text("Name beside it") button:has-text("The app’s")');
  await page.click('#dz-shape .pg-seg button:has-text("Default")');
  await page.click('#dz-shape .dz-shadow:has-text("Kit")');
  await page.click('.dz-actions .btn.primary');
  await settled();
  check('and the kit’s again leaves nothing of them', !('brand' in ui()) && !('spacing' in (ui().tokens.theme || {})) && !Object.keys(ui().tokens.light).some((n) => n.startsWith('shadow-')));
  // Icons: what marks each thing on the pages, lucide's or the app's own, each saved as it is chosen.
  await page.click('.rail-link[href="#dz-icons"]');
  const slotHow = (slot) => page.innerText(`.dz-slot[data-slot="${slot}"] .dz-slot-how`);
  const slotIcon = (slot) => page.innerText(`.dz-slot[data-slot="${slot}"] .dz-slot-icon`);
  const icons = () => ui().icons || {};
  check('every icon is listed, model by model, then the domains and the notifications, with where it comes from',
    (await slotHow('Order')) === 'set' && (await slotIcon('Order')) === 'Receipt' && (await slotHow('Order.pay')) === 'by default' && (await slotIcon('Order.pay')) === 'CreditCard'
    && (await page.locator('.dz-slot-group[data-group="model:Order"] .dz-slot[data-slot^="Order.status="]').count()) === 3
    && (await page.locator('.dz-slot-group[data-group="domains"] .dz-slot').count()) >= 1 && (await page.locator('.dz-slot-group[data-group="notifications"] .dz-slot').count()) >= 1);
  await page.click('.dz-slot[data-slot="Order.pay"]');
  await page.fill('.dz-slot-pick .ip-search', 'wallet');
  await page.click('.dz-slot-pick .dz-icon-pick[data-icon-name="Wallet"]');
  await settled();
  check('an icon picked for an endpoint is written at once, and shown as set', icons()['Order.pay'] === 'Wallet' && (await slotHow('Order.pay')) === 'set' && (await slotIcon('Order.pay')) === 'Wallet' && (await page.locator('.dz-slot-pick').count()) === 0);
  await page.click('.dz-slot[data-slot="Order.pay"]');
  await page.fill('.dz-slot-pick .ip-search', 'Recipt');
  await page.press('.dz-slot-pick .ip-search', 'Enter');
  await page.waitForSelector('.ip-refused');
  check('a name that is no icon is refused, with the nearest', (await page.innerText('.ip-refused')).includes('Did you mean `Receipt`?') && icons()['Order.pay'] === 'Wallet');
  await page.click('.ip-near:has-text("Use Receipt")');
  await settled();
  check('which is taken at a click', icons()['Order.pay'] === 'Receipt');
  await page.click('.dz-slot[data-slot="Order.pay"]');
  await page.click('.dz-slot-pick button:has-text("Use the default")');
  await settled();
  check('“Use the default” gives it back the icon of its name', !('Order.pay' in icons()) && (await slotHow('Order.pay')) === 'by default' && (await slotIcon('Order.pay')) === 'CreditCard');
  await page.click('.dz-slot.fixed[data-action="create"]');
  const standard = await page.evaluate(() => tool('ui_icon', { slot: 'Order.create', icon: 'Star' }));
  check('a standard action’s icon is shown as fixed, and cannot be changed', (await page.innerText('.dz-slot.fixed[data-action="create"] .dz-slot-how')) === 'fixed'
    && (await page.locator('.dz-slot-pick').count()) === 0 && !standard.ok && JSON.stringify(standard).includes('is a standard action') && !('Order.create' in icons()));
  // An icon of the app's own: an SVG brought in, named like lucide's.
  const svgs = (name, body) => { const file = path.join(work, name); fs.writeFileSync(file, '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">' + body + '</svg>'); return file; };
  await page.click('.dz-slot[data-slot="Order.ship_paid"]');
  await page.setInputFiles('.dz-slot-pick .ip-file', svgs('unsafe.svg', '<script>alert(1)</script><path d="M3 7h18"/>'));
  await page.click('.ip-adding .btn.primary');
  await page.waitForSelector('.ip-refused');
  check('an SVG with a script in it is refused, and says why', (await page.innerText('.ip-refused')).includes('holds a script') && !has(shop, 'icons/Unsafe.svg'));
  await page.setInputFiles('.dz-slot-pick .ip-file', svgs('crate.svg', '<path d="M3 7l9-4 9 4-9 4z"/><path d="M3 7v10l9 4 9-4V7"/>'));
  await page.waitForSelector('.ip-adding .hint:has-text("crate.svg")');
  check('an SVG chosen is named from its file', (await page.inputValue('.ip-name')) === 'Crate' && (await page.locator('.ip-refused').count()) === 0);
  await page.fill('.ip-name', 'Receipt');
  await page.click('.ip-adding .btn.primary');
  await page.waitForSelector('.ip-refused');
  check('a name lucide has is refused, with one that is free', await page.isVisible('.ip-near:has-text("Name it")') && !has(shop, 'icons/Receipt.svg'));
  await page.fill('.ip-name', 'Crate');
  await page.click('.ip-adding .btn.primary');
  await page.waitForSelector('.dz-slot-pick .dz-icon-pick[data-icon-name="Crate"]');
  check('an SVG added is kept in highlevel/icons/, and is there to pick', has(shop, 'icons/Crate.svg') && (await page.locator('.ip-adding').count()) === 0);
  await page.click('.dz-slot-pick .dz-icon-pick[data-icon-name="Crate"]');
  await settled();
  check('and is picked like lucide’s', icons()['Order.ship_paid'] === 'Crate' && (await slotIcon('Order.ship_paid')) === 'Crate, yours');
  await page.click('.ip-current[data-model="Customer"]');
  await page.fill('.dz-pick-row .ip-search', 'UserRound');
  await page.click('.dz-pick-row .dz-icon-pick[data-icon-name="UserRound"]');
  await settled();
  check('the pages’ table picks a model’s icon the same way', icons().Customer === 'UserRound' && (await page.innerText('.ip-current[data-model="Customer"]')).includes('UserRound'));
  await page.click('.ip-current[data-model="Customer"]');
  await page.fill('.dz-pick-row .ip-search', 'Users');
  await page.click('.dz-pick-row .dz-icon-pick[data-icon-name="Users"]');
  await settled();
  await page.click('.rail-foot >> text=Storyboard');
  await page.waitForSelector('#lane-Order');

  // Pages: each page as its blocks, set from the catalog's props, drawn with what they read from sample records.
  await go('pages');
  await page.waitForSelector('.pv-page .is-stat .pv-big');
  const overview = () => entry(shop, 'pages/Overview.json');
  const findBlock = (blocks, id) => {
    for (const b of blocks || []) {
      if (b.id === id) return b;
      const inner = findBlock(b.blocks, id) || (b.tabs || []).map((t) => findBlock(t.blocks, id)).find(Boolean);
      if (inner) return inner;
    }
    return null;
  };
  // Grids are named by where they are (grid, grid_2, …), not in the entry.
  const thirdGrid = () => overview().blocks.filter((b) => b.type === 'grid')[2];
  // A page open to anyone: the layout those pages share, as a visitor sees it and as a user does.
  await page.click('.pg-link[data-page="Catalog"]');
  await page.waitForSelector('.sh-open .pv-block[data-block="products"] .pv-big');
  check('a page open to anyone says so, and is drawn in the layout of those pages, with no sidebar',
    (await page.innerText('.pg-top .pg-title')).includes('Opens for anyone, signed in or not')
    && (await page.innerText('.sh-open .sh-open-link.on')) === 'Catalog' && (await page.locator('.pg-frame .sh-side').count()) === 0);
  check('a visitor is offered the way in, and reads only what anyone may list',
    (await page.inputValue('.pg-as select')) === 'guest' && (await page.innerText('.sh-open .sh-way')) === 'Log in'
    && /\d/.test(await page.innerText('.pv-block[data-block="products"] .pv-big'))
    && (await page.innerText('.pv-block[data-block="orders"]')).includes('nobody signed in may not list Order'));
  await page.selectOption('.pg-as select', '1');
  await page.waitForFunction(() => document.querySelector('.sh-open .sh-way').textContent === 'Dashboard');
  await page.waitForSelector('.pv-block[data-block="orders"] .pv-big');
  check('a user signed in is offered the dashboard, and reads what they may list',
    /^Ada Lovelace/.test(await page.innerText('.pv-who')) && /\d/.test(await page.innerText('.pv-block[data-block="orders"] .pv-big')));
  await page.click('button:has-text("Add a block")');
  await page.waitForSelector('.pg-palette');
  const offered = await page.locator('.pg-tile b').allInnerTexts();
  check('it only shows: no form and no action is offered for it', offered.includes('Table') && offered.includes('Chart') && !offered.includes('Form') && !offered.includes('Action'));
  await page.click('.drawer button:has-text("Cancel")');
  await page.click('.pg-link[data-page="Overview"]');
  await page.waitForSelector('.pv-block[data-block="revenue"] .pv-big');
  check('a page of its own opens with its blocks, and what they read', (await page.locator('.pg-row').count()) === 15 && /\d/.test(await page.innerText('.pv-block[data-block="revenue"] .pv-big')));
  await page.click('.pv-block[data-block="sales"]');
  check('a block chosen in the page is chosen in the outline', await page.isVisible('.pg-row.on[data-id="sales"]'));
  await page.click('.pg-prop[data-prop="kind"] button:has-text("Area")');
  await page.locator('.pg-prop[data-prop="title"] input').fill('Orders, day by day');
  await page.click('.pg-prop[data-prop="icon"] .ip-current');
  await page.fill('.pg-prop[data-prop="icon"] .ip-search', 'ChartColumn');
  await page.click('.pg-prop[data-prop="icon"] .dz-icon-pick[data-icon-name="ChartColumn"]');
  await page.click('.pg-commit');
  await settled();
  check('props set in the inspector are written to the page', findBlock(overview().blocks, 'sales').kind === 'area' && findBlock(overview().blocks, 'sales').title === 'Orders, day by day');
  // The page is read again once it is saved: wait for the block to be drawn anew.
  await page.waitForSelector('.pv-block[data-block="sales"] .pv-titled svg[data-icon="ChartColumn"]');
  check('a block’s own icon is drawn beside its title, as the page will draw it', findBlock(overview().blocks, 'sales').icon === 'ChartColumn'
    && (await page.innerText('.pv-block[data-block="sales"] .pv-titled')).includes('Orders, day by day'));
  await page.click('.pv-seg.live button:has-text("90D")');
  await page.waitForFunction(() => S.pg.data && S.pg.data.range === '90d');
  check('the range above the page reads the blocks again', (await page.innerText('.pv-block[data-block="revenue"]')).includes('90 days before'));
  await page.click('.pv-url');
  check('clicking the page outside a block lets the block go', (await page.locator('.pg-row.on').count()) === 0);
  await page.locator('.pg-row[data-id="goal"]').dragTo(page.locator('.pg-row[data-id="grid"]'), { targetPosition: { x: 40, y: 3 } });
  await settled();
  check('a block dragged in the outline moves there', overview().blocks[1].id === 'goal');
  await page.click('.pg-add:has-text("Add into grid_3")');
  await page.click('.pg-tile:has-text("Callout")');
  await page.fill('.drawer .pg-prop[data-prop="title"] input', 'Large orders are checked by hand');
  await page.click('.drawer-foot .btn.primary');
  await settled();
  await page.waitForSelector('.pg-row.on .pg-type:text-is("callout")');
  check('a block is added from the palette, where it was asked for, and chosen', thirdGrid().blocks.some((b) => b.type === 'callout'));
  await page.click('.pg-inspect button:has-text("Remove")');
  await page.click('.pg-inspect button:has-text("Remove it")');
  await settled();
  check('and taken out again', !thirdGrid().blocks.some((b) => b.type === 'callout'));
  await page.click('.pg-frame .sh-link:has-text("Orders")');
  await page.waitForSelector('.pg-frame .sh-link.on:has-text("Orders")');
  check('the page is drawn in the app’s sidebar, whose links open other pages', await page.evaluate(() => S.pg.name === 'Order.list'));
  await page.waitForSelector('.pv-header h4 svg[data-icon="Receipt"]');
  // The rows come a moment after the header: wait for them, then look.
  await page.waitForSelector('.pv-badge[data-slot="Order.status=paid"] svg[data-icon="CircleCheck"]', { timeout: 10000 }).catch(() => {});
  check('it draws the icons the pages will: the model’s in its header, an endpoint’s on its button, a value’s on its badge',
    await page.isVisible('.pv-header .pv-btn:has-text("Ship paid") svg[data-icon="Crate"]') && (await page.locator('.pv-badge[data-slot="Order.status=paid"] svg[data-icon="CircleCheck"]').count()) > 0);
  // The customer an order is for is shown by name, linked to the customer's page: clicked, the preview opens it.
  await page.waitForSelector('.pv-page .pv-tr .pv-link', { timeout: 10000 }).catch(() => {});
  const related = page.locator('.pv-page .pv-tr .pv-link').first();
  const relatedTo = (await related.count()) ? await related.getAttribute('title') : '';
  await shot('relation-link');
  if (relatedTo) await related.click();
  check('a relation shown by its record’s name links to that record’s page, which it opens',
    /^\/customers\/\d+$/.test(relatedTo) && await page.evaluate((id) => S.pg.name === 'Customer.record' && S.pg.record === id, Number(relatedTo.split('/').pop())));
  await page.waitForFunction(() => { const c = document.querySelector('.pg-frame .sh-crumbs'); return c && !c.innerText.includes('{'); }, null, { timeout: 5000 }).catch(() => {});
  check('the bar above it says where it is, as the app does: the list, then the record by its name',
    /^Customers\s*\/\s*[^{}/]+$/.test((await page.innerText('.pg-frame .sh-crumbs')).trim()));
  await page.click('.pg-nav-switch');
  check('and it can be drawn alone', (await page.locator('.pg-frame .sh').count()) === 0);
  await page.click('.pg-nav-switch');
  // Fields that hold more than a word: tags as chips, files as links, pairs and formatted text in their own controls.
  await page.click('.pg-link[data-page="Product.list"]');
  await page.waitForSelector('.pv-page .pv-tag');
  check('a table shows tags as chips, a picture as a thumbnail, a file by its name, and formatted text as words',
    (await page.locator('.pv-page .pv-tr .pv-tag').count()) > 0 && (await page.locator('.pv-page .pv-tr .pv-thumb').count()) > 0
    && (await page.locator('.pv-page .pv-tr .pv-file-name').count()) > 0 && !(await page.innerText('.pv-page')).includes('<p>'));
  await page.click('.pg-link[data-page="Product.record"]');
  await page.waitForSelector('.pv-page .pv-tag.pick.on');
  check('a form asks for them with their own controls', (await page.locator('.pv-page .pv-pairs .pv-input').count()) >= 2 && (await page.locator('.pv-page .pv-drop').count()) === 2 && (await page.locator('.pv-page .pv-tag.pick.on').count()) >= 1);
  await page.click('.pg-link[data-page="Customer.list"]');
  await page.waitForSelector('.pg-note');
  await page.click('.pg-row[data-id="records"]');
  await page.locator('.pg-prop[data-prop="per_page"] input').fill('10');
  await page.click('.pg-commit');
  await settled();
  check('a model’s page is written out from its defaults at its first change', has(shop, 'domains/sales/pages/Customer.list.json') && findBlock(entry(shop, 'domains/sales/pages/Customer.list.json').blocks, 'records').per_page === 10);
  await press('Reset to default');
  await press('Put the defaults back?');
  await settled();
  await page.waitForSelector('.pg-note');
  check('and given its defaults back', !has(shop, 'domains/sales/pages/Customer.list.json'));
  await page.click('.rail-pages .rail-head .add');
  await page.fill('.drawer [data-focus="new:name"]', 'Reports');
  await page.click('.drawer .ip-current');
  await page.fill('.drawer .ip-search', 'ChartPie');
  await page.click('.drawer .dz-icon-pick[data-icon-name="ChartPie"]');
  await page.click('.drawer-foot .btn.primary');
  await settled();
  await page.waitForSelector('.pg-title h1:text-is("Reports")');
  check('a page is added with the icon picked for it, and opened', has(shop, 'pages/Reports.json') && entry(shop, 'pages/Reports.json').icon === 'ChartPie');
  await shot('pages');
  await press('Remove page');
  await press('Remove Reports?');
  await settled();
  check('and removed', !has(shop, 'pages/Reports.json'));
  await go('storyboard');
  await page.waitForSelector('#lane-Order');

  // Review and apply.
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review');
  await shot('review');
  await page.click('.drawer-foot button');
  await settled();
  check('apply generates the code', fs.existsSync(path.join(shop, 'app', 'Models', 'Coupon.php')));
  check('and nothing is left pending', (await page.innerText('.top-end .btn >> nth=0')).trim() === 'Applied');
  check('the pages’ stylesheet lays the tokens over the kit’s', fs.readFileSync(path.join(shop, 'resources', 'css', 'highlevel.css'), 'utf8').includes('--primary: hsl(263.4 70% 50.4%);'));

  // Once applied, a field the database could not take is refused as it is
  // made, with the reason the plan would give...
  await page.click('#lane-Customer .frame >> nth=0');
  await press('+ Field');
  await page.fill('.field-form input >> nth=0', 'nickname');
  await press('Add field');
  await page.waitForSelector('.refused');
  check('a required field with no default is refused once the table exists', (await page.innerText('.refused')).includes('required but has no default')
    && !entry(shop, 'domains/sales/models/Customer.json').fields.some((f) => f.name === 'nickname'));
  check('beside the form, in the words of its tick boxes', await page.isVisible('.error-slot.near .refused') && /Tick “May be empty”/.test(await page.innerText('.refused')));
  await shot('field-refused');
  await press('Cancel');
  // ...and one written by hand is a problem, never "Applied".
  const customer = path.join(shop, 'highlevel', 'domains', 'sales', 'models', 'Customer.json');
  const asItWas = fs.readFileSync(customer, 'utf8');
  const edited = JSON.parse(asItWas);
  edited.fields.push({ name: 'nickname', type: 'text' });
  fs.writeFileSync(customer, JSON.stringify(edited, null, 2) + '\n');
  await page.waitForSelector('.top-end .btn:text-is("Cannot apply")');
  check('one written by hand is shown as the problem it is', (await page.innerText('.top-mid .pill >> nth=0')).includes('required but has no default'));
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review');
  await shot('review-refused');
  check('and the review never says everything is applied', !(await page.innerText('.drawer-review')).includes('Everything is applied'));
  fs.writeFileSync(customer, asItWas);
  await page.waitForSelector('.top-end .btn:text-is("Applied")');

  // The agent: Claude Code, with Highlevel's operations as its tools.
  check('the agent is docked beside the section', await page.isVisible('.dock .agent-input'));
  await page.click('.agent-btn');
  check('and its button puts it away', await page.isHidden('.dock'));
  await page.click('.agent-btn');
  await page.waitForSelector('.dock .agent-input:not([disabled])');
  await shot('agent-connected');
  await page.fill('.agent-input', 'Add an optional phone number to Customer');
  await page.click('.dock .send');
  await page.waitForSelector('.dock .turn-end:has-text("Done")', { timeout: 30000 });
  check('the agent changed the app through the operations', entry(shop, 'domains/sales/models/Customer.json').fields.some((f) => f.name === 'phone' && f.optional));
  check('its tool call is shown', (await page.locator('.toolcall.ok').count()) >= 1);
  await page.waitForSelector('#lane-Customer .fields:has-text("phone")');
  check('and the storyboard follows', true);
  await shot('agent');

  // A generated file edited by hand: apply would be refused, and the header says so.
  const controller = path.join(shop, 'app/Domains/Sales/Http/Controllers/Api/V1/OrderController.php');
  const written = fs.readFileSync(controller, 'utf8');
  fs.writeFileSync(controller, written + '// changed by hand\n');
  await page.waitForSelector('.top-mid .pill.blocked');
  const header = async () => (await page.innerText('.top-mid')) + ' | ' + (await page.innerText('.top-end'));
  check('a file edited by hand blocks the apply, in the header', /Apply blocked/.test(await header()) && /edited by hand/.test(await header()));
  check('which never says there are no problems, nor that it applies', !/No problems|Applying|Applied/.test(await header()));
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review .ways-on');
  check('Review says why, and the ways on', /Apply is blocked/.test(await page.innerText('.drawer-review')) && await page.isVisible('.drawer-review button:has-text("Eject it")') && await page.isVisible('.drawer-review button:has-text("Overwrite it")'));
  await shot('review-blocked');
  await page.click('.drawer .close');
  fs.writeFileSync(controller, written);
  await page.waitForSelector('.top-mid .pill.blocked', { state: 'detached' });
  check('put back, the agent’s change can be applied again', /Review and apply/.test(await header()) && /No problems/.test(await header()));
  // A generated base under a class of yours: the change can go into that class, and ejecting it takes --base.
  const base = 'app/Highlevel/Generated/Domains/Sales/Models/Customer.php';
  fs.appendFileSync(path.join(shop, base), '// changed by hand\n');
  await page.waitForSelector('.top-mid .pill.blocked');
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review .ways-on');
  check('a base edited by hand offers the class of yours over it', (await page.innerText('.drawer-review .ways-on')).includes('app/Domains/Sales/Models/Customer.php, the class of yours over it'));
  check('and ejects it as `eject --base` does', (await page.getAttribute('.drawer-review button:has-text("Eject it")', 'title')) === 'highlevel eject ' + base + ' --base');
  await press('Eject it');
  await page.waitForSelector('.ask');
  check('ejecting asks first, in the console’s own dialog', (await page.innerText('.ask')).includes('Eject ' + base + '?') && (await page.innerText('.ask')).includes('stops following them'));
  await page.click('.ask button:has-text("Eject it")');
  await page.waitForSelector('.top-mid .pill.blocked', { state: 'detached' });
  check('which is not refused: the base is ejected, and apply is no longer blocked', base in (entry(shop, 'state/files.json').ejected || {}) &&/Review and apply/.test(await header()));
  await page.click('.drawer .close');

  // The other agent: OpenCode, chosen in Settings, with the same tools and the same limits.
  await go('settings');
  const agentRow = (name) => '.settings .set-row:has(.set-label:text-is("' + name + '"))';
  await page.waitForSelector(agentRow('OpenCode') + ':has-text("signed in to Anthropic")');
  check('Settings shows each agent, and the one in use', (await page.innerText(agentRow('Claude Code'))).includes('In use') && (await page.innerText(agentRow('OpenCode'))).includes('0.0.0-stand-in'));
  await page.click(agentRow('OpenCode') + ' button:has-text("Use it")');
  await page.waitForSelector(agentRow('OpenCode') + ':has-text("In use")');
  await page.waitForSelector('.dock .agent-input:not([disabled])');
  check('the dock names the agent it asks', (await page.innerText('.dock-title')).includes('OpenCode, signed in to Anthropic'));
  // A turn's end, once it is the turn of what was asked.
  const answered = (asked) => page.waitForSelector('.dock .turn:last-child:has(.msg.you:has-text("' + asked + '")) .turn-end:has-text("Done")', { timeout: 30000 });
  await page.fill('.agent-input', 'Orders need a gift note');
  await page.click('.dock .send');
  await answered('Orders need a gift note');
  check('changing the agent starts the conversation anew, and says so at its head', (await page.innerText('.dock .turn:last-child .turn-switch')).includes('A new conversation, with OpenCode'));
  check('OpenCode is briefed, and changes the app through the operations', (await page.innerText('.dock .turn:last-child')).includes('Briefed.') && entry(shop, 'domains/sales/models/Order.json').fields.some((f) => f.name === 'gift_note' && f.optional));
  check('its tool call and its steps are shown', (await page.locator('.dock .turn:last-child .toolcall.ok').count()) === 1 && (await page.innerText('.dock .turn:last-child .turn-end')).includes('2 steps'));
  await page.fill('.agent-input', 'Thanks');
  await page.click('.dock .send');
  await answered('Thanks');
  check('and goes on in the same session, briefed once', (await page.innerText('.dock .turn:last-child')).includes('Still here, in ses_stand_in, without the brief again.'));
  await shot('agent-opencode');

  // Files for the agent: each kind up to the most it may weigh, kept outside the project.
  await go('settings');
  await page.click(agentRow('Claude Code') + ' button:has-text("Use it")');
  await page.waitForSelector('.dock .agent-input:not([disabled])');
  check('the paperclip says what can be attached, and how large', /images up to 5 MB, PDFs up to 32 MB, text and code up to 1 MB\. Up to 10 with a message\./.test(await page.getAttribute('.attach-btn', 'title')));
  const attach = (files) => page.setInputFiles('.dock .attach-input', files);
  const toastSays = async (words) => { await page.waitForSelector('.toast:has-text("' + words + '")'); return true; };
  await attach([{ name: 'setup.exe', mimeType: 'application/octet-stream', buffer: Buffer.from('MZ') }]);
  check('a kind of file the agent does not read is refused, in words', await toastSays('setup.exe is not a kind of file the agent reads'));
  await attach([{ name: 'huge.png', mimeType: 'image/png', buffer: Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), Buffer.alloc(5 * 1024 * 1024)]) }]);
  check('a file over its kind’s limit is refused before it is sent', await toastSays('huge.png is 5.1 MB; images go up to 5 MB.'));
  await attach([{ name: 'photo.png', mimeType: 'image/png', buffer: Buffer.from('not a picture') }]);
  check('and one that is not what its name says is refused by the console', await toastSays('photo.png does not hold what its name says'));
  const pixel = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
  await attach([{ name: 'brief.md', mimeType: 'text/markdown', buffer: Buffer.from('# Gift wrap\nOrders may be wrapped.\n') }, { name: 'mockup.png', mimeType: 'image/png', buffer: pixel }]);
  await page.waitForSelector('.attach-slot .attach-chip.ready:has-text("mockup.png") img.attach-thumb');
  await page.waitForSelector('.attach-slot .attach-chip.ready:has-text("brief.md")');
  check('the files it reads wait as chips, an image with its picture', (await page.locator('.attach-slot .attach-chip').count()) === 2 && (await page.innerText('.attach-slot')).includes('35 bytes'));
  await shot('agent-attaching');
  await page.click('.attach-slot .attach-chip:has-text("mockup.png") .x');
  check('and one can be taken off', (await page.locator('.attach-slot .attach-chip').count()) === 1);
  await page.fill('.agent-input', 'What does the brief say?');
  await page.click('.dock .send');
  await answered('What does the brief say?');
  check('the agent reads the file, from a folder it is let into for reading', (await page.innerText('.dock .turn:last-child')).includes('Read it, from a folder I was let into: # Gift wrap'));
  check('the message shows what went with it, and the composer is clear', (await page.innerText('.dock .turn:last-child .msg.you .sent-files')).includes('brief.md') && (await page.locator('.attach-slot .attach-chip').count()) === 0);
  check('nothing attached is written into the project', !fs.readdirSync(shop).some((f) => f.includes('brief')) && !fs.existsSync(path.join(shop, 'highlevel', 'brief.md')));
  await shot('agent-attached');

  // The API, as files to take elsewhere: its OpenAPI document, and a Postman collection of it.
  await go('api');
  await page.waitForSelector('.api-page .routes-grid tbody tr');
  check('the API lists every endpoint', (await page.locator('.api-page .routes-grid tbody tr').count()) === (await page.evaluate(() => routes().length)));
  const exported = async (label) => {
    await page.click('.export-btn');
    await page.waitForSelector('.export-menu');
    const [download] = await Promise.all([page.waitForEvent('download'), page.click('.export-menu .menu-item:has-text("' + label + '")')]);
    return { name: download.suggestedFilename(), json: JSON.parse(fs.readFileSync(await download.path(), 'utf8')) };
  };
  const openapi = await exported('OpenAPI 3.1');
  const printed = JSON.parse(require('child_process').execFileSync(bin, ['openapi'], { cwd: shop, env: { ...process.env, HIGHLEVEL_OFFLINE: '1' } }).toString());
  check('OpenAPI is downloaded as `highlevel openapi` prints it, for the entries as they are now', openapi.name === 'shop-v1.openapi.json' && openapi.json.openapi === '3.1.0' && JSON.stringify(openapi.json) === JSON.stringify(printed) && 'gift_note' in openapi.json.components.schemas.OrderResource.properties);
  const postman = await exported('Postman collection');
  const folders = postman.json.item.map((f) => f.name);
  const signIn = postman.json.item.find((f) => f.name === 'Auth').item.find((r) => r.name === 'Sign in');
  check('and a Postman collection, a folder for each model', postman.name === 'shop-v1.postman_collection.json' && /collection\/v2\.1\.0/.test(postman.json.info.schema) && folders.includes('Order') && folders.includes('Customer'));
  check('whose sign-in keeps the token for the other requests', signIn.request.auth.type === 'noauth' && signIn.event[0].script.exec.join('\n').includes("pm.collectionVariables.set('token'") && postman.json.auth.type === 'bearer');
  check('saying where it went, and what to set', (await page.innerText('.toast')).includes('set baseUrl to where the app answers'));
  await shot('api-export');

  // Modules: the catalogue, one added with its tests, a setting written to .env and never shown again, and taken out.
  await go('modules');
  await page.waitForSelector('.mod-tile');
  const catalogued = fs.readdirSync(path.join(repo, 'src', 'modules')).length;
  check('Modules shows the whole catalogue, nothing added yet', (await page.locator('.mod-tile').count()) === catalogued && (await page.locator('.mod-tile.added').count()) === 0);
  await page.fill('#mod-filter', 'refund');
  await page.waitForFunction(() => document.querySelectorAll('.mod-tile').length === 1);
  check('a word finds a module by what it adds', (await page.getAttribute('.mod-tile', 'data-module')) === 'stripe');
  await page.click('.mod-tile[data-module="stripe"]');
  await page.waitForSelector('.mod-add');
  check('its page says what it adds and what it reads, with no .env to write to yet', (await page.locator('.mod-entry').count()) === 3 && (await page.isVisible('.mod-no-env')) && (await page.locator('.mod-setting-form').count()) === 0);
  fs.writeFileSync(path.join(shop, '.env'), 'APP_NAME=Shop\n');
  await page.click('.mod-add');
  await page.waitForSelector('.mod-remove');
  await settled();
  check('Add to the app writes its actions and their tests', fs.existsSync(path.join(shop, 'highlevel', 'modules', 'stripe', 'actions', 'StripeCheckout.json')) && fs.existsSync(path.join(shop, 'highlevel', 'modules', 'stripe', 'module.json')));
  await page.waitForSelector('.toast:has-text("StripeCheckout")');
  check('saying what came in and what is left to set', /Set STRIPE_SECRET to use them/.test(await page.innerText('.toast')));
  check('its actions are the app’s own, opened from here', (await page.locator('.mod-entry.open').count()) === 3 && (await page.evaluate(() => functions().some((f) => f.name === 'StripeRefund'))));
  await page.fill('[data-setting="STRIPE_SECRET"] input', 'sk_test_walk_51M');
  await page.click('[data-setting="STRIPE_SECRET"] button[type=submit]');
  await page.waitForSelector('[data-setting="STRIPE_SECRET"].set');
  check('a setting is saved to .env, beside what was there', fs.readFileSync(path.join(shop, '.env'), 'utf8') === 'APP_NAME=Shop\nSTRIPE_SECRET=sk_test_walk_51M\n');
  check('and is never shown again: only that it is set', !(await page.content()).includes('sk_test_walk_51M') && (await page.inputValue('[data-setting="STRIPE_SECRET"] input')) === '');
  await shot('module-stripe');
  await page.click('.mod-page .crumb');
  await page.waitForSelector('.mod-tile.added[data-module="stripe"]');
  check('the catalogue lists it in this app, with nothing left to set', (await page.locator('.mod-tile.added .mod-unset').count()) === 0 && /Added/.test(await page.innerText('.mod-tile.added .mod-state')));
  await shot('modules');
  await page.click('.mod-tile[data-module="stripe"]');
  await page.click('.mod-remove');
  await page.waitForSelector('.ask');
  check('Remove asks first, and says the setting stays', /settings stay in \.env/.test(await page.innerText('.ask')));
  await page.click('.ask button:has-text("Remove it")');
  await page.waitForSelector('.mod-add');
  check('and takes its files out, leaving .env as it was', !fs.existsSync(path.join(shop, 'highlevel', 'modules', 'stripe')) && fs.readFileSync(path.join(shop, '.env'), 'utf8').includes('STRIPE_SECRET=sk_test_walk_51M'));

  // A feature: a part of the app with its models, listed apart from the integrations.
  await page.click('.mod-page .crumb');
  await page.fill('#mod-filter', '');
  await page.click('[data-mod-category="feature"]');
  await page.waitForFunction(() => document.querySelectorAll('.mod-tile').length > 0 && !document.querySelector('.mod-tile[data-module="stripe"]'));
  check('Features lists the parts of an app, apart from the integrations', (await page.locator('.mod-tile[data-module="teams"]').count()) === 1 && (await page.locator('.mod-tile[data-module="stripe"]').count()) === 0);
  await page.click('.mod-tile[data-module="teams"]');
  await page.waitForSelector('.mod-models');
  check('a feature’s page shows its models with their fields, and what works around them', (await page.locator('.mod-model').count()) === 3 && (await page.innerText('.mod-model[data-model="Team"]')).includes('owner') && /runs daily at 03:00/.test(await page.innerText('.mod-around')));
  check('and credits the packages it follows, each a link with its licence', (await page.getAttribute('.mod-credits a >> nth=0', 'href')) === 'https://github.com/laravel/jetstream' && /\(MIT\)/.test(await page.innerText('.mod-credits')));
  await page.click('.mod-add');
  await page.waitForSelector('.mod-remove');
  await settled();
  check('Add to the app writes its models, actions, pages and schedule', ['models/Team.json', 'actions/InviteToTeam.json', 'pages/JoinTeam.json', 'schedules/teams.json'].every((f) => fs.existsSync(path.join(shop, 'highlevel', 'modules', 'teams', f))));
  await page.waitForSelector('.toast:has-text("Teams is in the app")');
  check('saying which models came in, with how many actions', /with 5 actions and the tests of each/.test(await page.innerText('.toast')));
  check('its models are the app’s own, opened from here', (await page.locator('a.mod-model').count()) === 3 && (await page.evaluate(() => models().some((m) => m.entry.name === 'Membership'))));
  await shot('module-teams');
  await page.click('.mod-remove');
  await page.waitForSelector('.ask');
  check('Remove says the next apply drops their tables, and asks first', /drops their tables/.test(await page.innerText('.ask')));
  await page.click('.ask button:has-text("Remove it")');
  await page.waitForSelector('.mod-add');
  check('and takes the feature out', !fs.existsSync(path.join(shop, 'highlevel', 'modules', 'teams')));

  console.log('Under highlevel dev: what it applies, and what it is refused');
  const live = path.join(work, 'live');
  fs.cpSync(path.join(repo, 'examples', 'shop'), live, { recursive: true });
  fs.writeFileSync(path.join(live, 'artisan'), '');
  // A stand-in for PHP: `artisan serve` waits to be stopped, and the rest
  // succeed; `migrate` fails as Laravel's does while `migrate-fails` is there.
  const php = path.join(work, 'bin');
  fs.mkdirSync(php);
  fs.writeFileSync(path.join(php, 'php'), '#!/bin/sh\ncase "$*" in *serve*) exec sleep 300;; esac\ncase "$*" in *migrate*) if [ -f migrate-fails ]; then cat migrate-fails; exit 1; fi;; esac\nexit 0\n', { mode: 0o755 });
  const dev = await devIn(live, { PATH: php + path.delimiter + process.env.PATH });
  await page.goto(dev.url);
  await page.waitForSelector('.top-end .btn:text-is("Applied")');
  const liveController = path.join(live, 'app/Domains/Sales/Http/Controllers/Api/V1/OrderController.php');
  fs.appendFileSync(liveController, '// changed by hand\n');
  await page.waitForSelector('.top-mid .pill.blocked');
  // A change to the entries: `dev` applies it at once, and is refused.
  const liveCustomer = path.join(live, 'highlevel', 'domains', 'sales', 'models', 'Customer.json');
  const customerWas = fs.readFileSync(liveCustomer, 'utf8');
  const nickname = JSON.parse(customerWas);
  nickname.fields.push({ name: 'nickname', type: 'text', optional: true });
  fs.writeFileSync(liveCustomer, JSON.stringify(nickname, null, 2) + '\n');
  await page.waitForSelector('.top-mid .pill.blocked:has-text("Not applied")', { timeout: 20000 });
  check('dev’s refused apply is shown as not applied', /Not applied/.test(await header()) && /edited by hand/.test(await header()) && /Blocked/.test(await header()));
  check('never as applying, nor as no problems', !/No problems|Applying|Applied/.test(await header()));
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review .ways-on');
  check('Review says the last apply was refused, and what it said', /The last apply was refused/.test(await page.innerText('.drawer-review')) && (await page.textContent('.drawer-review .said-text')).includes('OrderController.php'));
  await press('Show the difference');
  await page.waitForSelector('.drawer-review pre.diff');
  check('the difference is the change made by hand', (await page.$$eval('.drawer-review pre.diff .add', (lines) => lines.map((l) => l.textContent).join(''))).includes('+// changed by hand'));
  await shot('dev-refused');
  // Overwriting asks first, in the console's own dialog, which the keyboard answers.
  await press('Overwrite it');
  await page.waitForSelector('.ask');
  check('overwriting asks first, in the console’s own dialog', (await page.innerText('.ask')).includes('with what Highlevel writes?') && (await page.innerText('.ask')).includes('The changes made by hand are lost.'));
  check('with focus on the button that overwrites', await page.evaluate(() => !!(document.activeElement && document.activeElement.closest('.ask') && document.activeElement.textContent === 'Overwrite it')));
  await shot('dev-overwrite-asks');
  await page.keyboard.press('Tab');
  check('Tab keeps focus inside it', await page.evaluate(() => !!(document.activeElement && document.activeElement.closest('.ask'))));
  await page.keyboard.press('Escape');
  await page.waitForSelector('.ask', { state: 'detached' });
  check('Escape answers no: nothing is overwritten, and Review stays open', fs.readFileSync(liveController, 'utf8').includes('changed by hand') && await page.isVisible('.drawer-review') && await page.isVisible('.top-mid .pill.blocked'));
  await press('Overwrite it');
  await page.waitForSelector('.ask');
  await page.keyboard.press('Enter');
  await page.waitForSelector('.top-end .btn:text-is("Applied")', { timeout: 20000 });
  check('Enter answers yes: overwritten, the change is applied', !fs.readFileSync(liveController, 'utf8').includes('changed by hand') && !(await page.isVisible('.top-mid .pill.blocked')));
  await page.waitForSelector('.drawer-review :text("The database was migrated.")');
  const done = await page.innerText('.drawer-review');
  check('Done says the database was migrated, and never to migrate it', done.includes('The database was migrated.') && !done.includes('php artisan migrate'));
  await shot('dev-overwritten');
  const told = dev.said().match(/apply \| Applied from the console's Review: .*/);
  check('and dev says so in its terminal: ' + (told ? told[0] : 'nothing'), !!told);
  // A change that loses data: `dev` waits for consent, and Review asks for it.
  fs.writeFileSync(liveCustomer, customerWas);
  await page.waitForSelector('.top-mid .pill.blocked:has-text("Not applied")', { timeout: 20000 });
  check('a change that loses data is not applied, and the header says why', /lose data/.test(await header()) && !/No problems|Applying|Applied/.test(await header()));
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review .ways-on');
  check('Review asks for the consent dev was not given', /Tick “Drop the tables and columns listed…”/.test(await page.innerText('.drawer-review .ways-on')));
  await page.check('.drawer-review label:has-text("Drop the tables and columns listed") input');
  await press('Apply again');
  await page.waitForSelector('.top-end .btn:text-is("Applied")', { timeout: 20000 });
  check('ticked, it is applied', !(await page.isVisible('.top-mid .pill.blocked')));
  await page.click('.drawer .close');

  // A migration that fails after an apply: the code is applied, the database is not.
  fs.writeFileSync(path.join(live, 'migrate-fails'), [
    '', '   INFO  Running migrations.  ', '',
    '  2026_01_01_000003_highlevel_batch_3 ................................ 3.41ms FAIL', '',
    '   Illuminate\\Database\\QueryException ', '',
    '  SQLSTATE[HY000]: General error: 1 duplicate column name: nickname (Connection: sqlite, SQL: alter table "customers" add column "nickname" varchar)', '',
    '  at vendor/laravel/framework/src/Illuminate/Database/Connection.php:825',
    '    821▕                     $this->getName(), $query, $this->prepareBindings($bindings), $e',
    '  ➜ 825▕             throw new QueryException(', '',
    '      +9 vendor frames ', '  10  database/migrations/2026_01_01_000003_highlevel_batch_3.php:14', '',
  ].join('\n'));
  fs.writeFileSync(liveCustomer, JSON.stringify(nickname, null, 2) + '\n');
  await page.waitForSelector('.top-mid .pill.unmigrated', { timeout: 20000 });
  check('a migration that fails is shown in the header, with the migrator’s message', /Not migrated/.test(await header()) && /duplicate column name: nickname/.test(await header()) && /Migration failed/.test(await header()));
  check('never as applied, nor as no problems', !/No problems|Applying|Applied/.test(await header()));
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review .ways-on');
  const review = await page.innerText('.drawer-review');
  check('Review says the migration failed after dev applied the change', /The migration failed/.test(review) && /highlevel dev applied the change, then php artisan migrate failed/.test(review));
  check('and never that everything is applied', !review.includes('Everything is applied'));
  const migrator = await page.textContent('.drawer-review .said-text');
  check('with what the migrator said, trimmed to what failed and why',
    migrator.includes('2026_01_01_000003_highlevel_batch_3 3.41ms FAIL') && migrator.includes('SQLSTATE[HY000]') && !/Connection\.php|vendor frames|INFO|\.\.\.\./.test(migrator));
  check('and the ways on: migrate again once the cause is put right, or change the entries',
    await page.isVisible('.drawer-review button:has-text("Migrate again")') && /Or change the entries/.test(review) && /php artisan migrate/.test(review));
  check('dev’s terminal says the same, and names the way on', /db +\| The migration failed: the code is applied, and the database is not up to date with it\.\ndb +\| Put the cause right, then run `php artisan migrate` \(Migrate again in the console's Review, http/.test(dev.said()));
  await shot('dev-migration-failed');
  await press('Migrate again');
  await page.waitForSelector('.refused');
  check('migrated again before the cause is put right, it fails again, and says why', (await page.innerText('.refused')).includes('duplicate column name') && await page.isVisible('.top-mid .pill.unmigrated'));
  fs.rmSync(path.join(live, 'migrate-fails'));
  await press('Migrate again');
  await page.waitForSelector('.top-mid .pill.unmigrated', { state: 'detached' });
  check('once it is, Migrate again brings the database up to date, and the header says so', /No problems/.test(await header()) && /Applied/.test(await header()));
  check('as dev’s terminal does', /db +\| Migrating again, as the console's Review asked\./.test(dev.said()));
  await page.goto('about:blank');
  await dev.stop();

  console.log('Deployments: Laravel Cloud, through a stand-in for its CLI');
  {
    const cloudy = path.join(work, 'cloudy');
    fs.cpSync(path.join(repo, 'examples', 'shop', 'highlevel'), path.join(cloudy, 'highlevel'), { recursive: true });
    fs.writeFileSync(path.join(cloudy, 'artisan'), '');
    const git = (...args) => require('child_process').execFileSync('git', ['-c', 'user.name=Ada', '-c', 'user.email=ada@example.com', '-c', 'init.defaultBranch=main', ...args], { cwd: cloudy, stdio: 'pipe' });
    // Cloud's dashboard, which the page opens to cancel a deployment, is served here instead.
    await page.context().route('http://cloud.test/**', (r) => r.fulfill({ contentType: 'text/html', body: '<title>Laravel Cloud</title>' }));
    await page.goto(await consoleIn(cloudy, { HIGHLEVEL_CLOUD: path.join(__dirname, 'fake-cloud.js'), FAKE_CLOUD_STATE: path.join(work, 'cloud-state.json'), CLOUD_BASE_URL: 'http://cloud.test' }));
    await page.waitForSelector('.nav-item[data-section="deploy"]');
    check('Deployments is a section of the project, after its look and Git', await page.evaluate(() => [...document.querySelectorAll('.nav-item')].map((a) => a.dataset.section).join(' ')).then((order) => /design git deploy/.test(order)));
    await go('deploy');
    await page.waitForSelector('.deploy-ready');
    check('it says what a deploy needs first: the app and the CLI are there, a repository is not',
      await page.isVisible('.deploy-steps li.ok[data-step="app"]') && await page.isVisible('.deploy-steps li.ok[data-step="cli"]') && await page.isVisible('.deploy-steps li.now[data-step="repo"]'));
    check('and that Git starts one', await page.isVisible('.deploy-steps li.now[data-step="repo"] button:has-text("Start it in Git")'));
    check('and names the CLI’s version', (await page.innerText('.deploy-steps li[data-step="cli"]')).includes('Version 0.8.8'));
    await shot('deploy-1-ready');
    // A repository, and on GitHub as far as it knows: `origin/main` holds what is committed.
    git('init', '-q');
    git('add', '-A');
    git('commit', '-qm', 'The shop');
    git('remote', 'add', 'origin', 'https://github.com/acme/cloudy.git');
    git('update-ref', 'refs/remotes/origin/main', 'HEAD');
    git('branch', '-q', '--set-upstream-to=origin/main');
    await page.click('.deploy-ready button:has-text("Check again")');
    await page.waitForSelector('.deploy-signin');
    check('with the repository on GitHub, it asks to sign in to Laravel Cloud, and keeps no token itself', /holds the token itself\. Highlevel keeps none/.test(await page.innerText('.deploy-signin')));
    await shot('deploy-2-signin');
    await page.click('.deploy-signin-go');
    await page.waitForSelector('.deploy-ship', { timeout: 10000 });
    check('signed in through the CLI, it offers to make the application, named after the folder', (await page.inputValue('#deploy-name')) === 'cloudy');
    check('from this repository and its branch', /from acme\/cloudy, with an environment that deploys main/.test(await page.innerText('.deploy-ship')));
    await page.fill('#deploy-name', 'Cloudy');
    await page.selectOption('#deploy-region', 'eu-central-1');
    await shot('deploy-3-ship');
    await page.click('.deploy-ship-go');
    await page.waitForSelector('.deploy-record', { timeout: 15000 });
    check('making it goes on to its first deployment, as soon as Cloud names it', page.url().endsWith('/deploy/depl-0001'));
    await page.waitForSelector('.deploy-step');
    check('which streams its steps while it runs', await page.isVisible('.deploy-record[data-state="running"]') && await page.isVisible('.deploy-clock'));
    check('named by its commit, branch and environment as it does', /The shop · main → production/.test(await page.innerText('.deploy-record .page-sub')));
    await shot('deploy-4-streaming');
    await page.waitForSelector('.deploy-record[data-state="ok"]', { timeout: 20000 });
    check('every step is there once it is live, build then deploy', (await page.$$eval('.deploy-step', (s) => s.map((x) => x.dataset.step).join(' '))) === 'build.build-0 build.build-1 deploy.deploy-0 deploy.deploy-1');
    await page.click('.deploy-step[data-step="build.build-1"] .deploy-step-head');
    check('a step opens on its output', (await page.innerText('.deploy-step[data-step="build.build-1"] .deploy-out')).includes('412 modules transformed'));
    const side = await page.innerText('.deploy-side');
    check('with what it was: application, address, commit and where it was started', /Cloudy/.test(side) && /cloudy\.laravel\.cloud/.test(side) && /The shop|by Ada/.test(side) && /This console/.test(side));
    const keptHere = JSON.parse(fs.readFileSync(path.join(cloudy, '.highlevel', 'deployments', 'depl-0001.json'), 'utf8'));
    check('the record and its log are kept in the project', keptHere.from === 'console' && keptHere.state === 'ok' && keptHere.logs.deploy.steps.length === 2 && keptHere.application.name === 'Cloudy');
    check('out of git', require('child_process').execFileSync('git', ['status', '--porcelain'], { cwd: cloudy }).toString() === '');
    await shot('deploy-5-live');
    await page.click('.crumb');
    await page.waitForSelector('.deploy-history tr[data-id="depl-0001"]');
    const row = await page.innerText('.deploy-history tr[data-id="depl-0001"]');
    check('the overview lists it, live and from this console', /Deployed/.test(row) && /Live/.test(row) && /This console/.test(row));
    check('beside the application and its address', /Cloudy/.test(await page.innerText('.deploy-overview')) && await page.isVisible('.deploy-overview a[href="https://cloudy.laravel.cloud"]'));
    await shot('deploy-6-overview');
    // A commit that does not build, not pushed yet: that is said first.
    fs.writeFileSync(path.join(cloudy, 'routes.php'), '<?php\n');
    git('add', '-A');
    git('commit', '-qm', 'Add routes, break the build');
    await page.click('button[aria-label="Ask again"]');
    await page.waitForSelector('.deploy-note.warn');
    check('a commit not pushed is said on the page', /1 commit not pushed/.test(await page.innerText('.deploy-note.warn')));
    check('with Push beside it, a step away', await page.isVisible('.deploy-note.warn .deploy-push'));
    await page.click('.deploy-go');
    await page.waitForSelector('.ask');
    check('and again before deploying', /Deploy what origin\/main holds\?/.test(await page.innerText('.ask')));
    git('update-ref', 'refs/remotes/origin/main', 'HEAD');
    await page.click('.ask button:has-text("Deploy")');
    await page.waitForSelector('.deploy-record[data-state="failed"]', { timeout: 20000 });
    check('a build that fails says why, and where', /The build command failed/.test(await page.innerText('.deploy-note.bad')) && /At “Build assets”/.test(await page.innerText('.deploy-note.bad')));
    check('with that step’s output open', (await page.innerText('.deploy-step.bad .deploy-out')).includes('Could not resolve'));
    await shot('deploy-7-failed');
    await page.keyboard.press('Control+k');
    await page.keyboard.type('deploy');
    check('⌘K deploys too', (await page.innerText('.palette')).includes('Deploy to Laravel Cloud'));
    await page.keyboard.press('Escape');
    // A slow build, cancelled while it builds: Cloud cancels one on its dashboard alone.
    git('commit', '-q', '--allow-empty', '-m', 'A slow build');
    git('update-ref', 'refs/remotes/origin/main', 'HEAD');
    await page.click('.crumb');
    await page.waitForSelector('.deploy-history tr[data-id="depl-0002"]');
    await page.click('button[aria-label="Ask again"]');
    await page.waitForFunction(() => !document.querySelector('.deploy-note.warn'));
    await page.click('.deploy-go');
    await page.waitForSelector('.deploy-record[data-state="running"] .deploy-cancel', { timeout: 15000 });
    check('a deployment that builds can be cancelled', page.url().endsWith('/deploy/depl-0003'));
    await shot('deploy-8-cancel');
    await page.click('.deploy-cancel');
    await page.waitForSelector('.ask');
    const asked = await page.innerText('.ask');
    check('Cancel says it is done on Cloud’s dashboard, as Cloud’s CLI cannot do it', /Cancel depl-0003 on Laravel Cloud\?/.test(asked) && /cannot cancel it from here/.test(asked) && /What is live stays live/.test(asked));
    const [dashboard] = await Promise.all([page.waitForEvent('popup'), page.click('.ask button:has-text("Open Laravel Cloud")')]);
    await dashboard.waitForLoadState();
    check('and opens the environment’s page there', dashboard.url() === 'http://cloud.test/acme/cloudy/production');
    await dashboard.close();
    const cloudState = path.join(work, 'cloud-state.json');
    const held = JSON.parse(fs.readFileSync(cloudState, 'utf8'));
    held.deployments.find((x) => x.id === 'depl-0003').status = 'cancelled';
    fs.writeFileSync(cloudState, JSON.stringify(held));
    await page.waitForSelector('.deploy-record[data-state="cancelled"]', { timeout: 20000 });
    check('once Cloud has cancelled it, the page says so, and that what was live stays live',
      /Cancelled on Laravel Cloud/.test(await page.innerText('.deploy-note.deploy-cancelled')) && /what was live stays live/.test(await page.innerText('.deploy-note.deploy-cancelled')) && !(await page.isVisible('.deploy-cancel')));
    const cut = '.deploy-step[data-step="build.build-0"]';
    check('the step it stopped in is marked so, open on what it printed', (await page.innerText(cut + ' .deploy-step-took')) === 'Cancelled' && (await page.innerText(cut + ' .deploy-out')).includes('Installing dependencies'));
    const cancelledHere = JSON.parse(fs.readFileSync(path.join(cloudy, '.highlevel', 'deployments', 'depl-0003.json'), 'utf8'));
    check('and its record is kept as cancelled', cancelledHere.state === 'cancelled' && cancelledHere.cancellable === false && cancelledHere.dashboard === 'http://cloud.test/acme/cloudy/production');
    await shot('deploy-9-cancelled');
    await page.goto('about:blank');
  }

  console.log('Git: the app’s history, from a folder that is no repository yet to a push');
  {
    const storied = path.join(work, 'storied');
    const bare = path.join(work, 'storied.git');
    fs.cpSync(path.join(repo, 'examples', 'shop', 'highlevel'), path.join(storied, 'highlevel'), { recursive: true });
    fs.writeFileSync(path.join(storied, 'artisan'), '');
    fs.writeFileSync(path.join(storied, 'routes.php'), "<?php\n\nRoute::get('/', fn () => view('welcome'));\n");
    fs.writeFileSync(path.join(storied, '.gitignore'), '/vendor\n/.highlevel\n');
    // Who commits is asked here: the computer's own git settings are left out.
    const gitconfig = path.join(work, 'storied-gitconfig');
    fs.writeFileSync(gitconfig, '');
    const gitEnv = { ...process.env, GIT_CONFIG_GLOBAL: gitconfig, GIT_CONFIG_NOSYSTEM: '1' };
    const git = (...args) => require('child_process').execFileSync('git', args, { cwd: storied, env: gitEnv, stdio: 'pipe' }).toString().trim();
    require('child_process').execFileSync('git', ['init', '-q', '--bare', '--initial-branch=main', bare]);
    await page.goto(await consoleIn(storied, { GIT_CONFIG_GLOBAL: gitconfig, GIT_CONFIG_NOSYSTEM: '1' }));
    await page.waitForSelector('.nav-item[data-section="git"]');
    check('Git is a section of the project, before Deployments', /git deploy/.test(await page.evaluate(() => [...document.querySelectorAll('.nav-item')].map((a) => a.dataset.section).join(' '))));
    await go('git');
    await page.waitForSelector('.git-init');
    check('a folder that is no repository yet is offered one, on main', /Start the app’s history/.test(await page.innerText('.git-hero')) && /on main/.test(await page.innerText('.git-hero')));
    await shot('git-1-start');
    await page.click('.git-init');
    await page.waitForSelector('.git-identity');
    check('made one, with git', git('symbolic-ref', '--short', 'HEAD') === 'main');
    check('every file of the app is listed to commit, new', (await page.$$eval('.git-file', (els) => els.length)) > 10 && await page.isVisible('.git-file[data-path="routes.php"] .git-mark.s-untracked'));
    check('and, before the first commit, git asks who commits', /Who commits\?/.test(await page.innerText('.git-identity')));
    await shot('git-2-identity');
    await page.fill('#git-name', 'Ada Lovelace');
    await page.fill('#git-email', 'ada@example.com');
    await page.click('.git-identity button[type="submit"]');
    await page.waitForSelector('#git-summary');
    check('signed for this repository alone', git('config', '--local', 'user.email') === 'ada@example.com' && fs.readFileSync(gitconfig, 'utf8') === '');
    await page.click('.git-file[data-path="routes.php"] .git-file-name');
    await page.waitForSelector('.git-diff-card[data-path="routes.php"] .gl.add');
    check('a file opens on its diff, each line numbered', (await page.innerText('.git-diff-card[data-path="routes.php"] .git-diff')).includes("Route::get('/', fn () => view('welcome'));") && /routes\.php/.test(await page.innerText('.crumbs')));
    check('a commit is not made without a summary', await page.isDisabled('.git-commit-go'));
    await page.fill('#git-summary', 'The shop');
    check('and says what it will commit, and to which branch', /Commit to main/.test(await page.innerText('.git-commit-go')) && !(await page.isDisabled('.git-commit-go')));
    await page.click('.git-commit-go');
    await page.waitForSelector('.git-clean');
    check('committed, every file, as the summary says', git('log', '--format=%s|%an') === 'The shop|Ada Lovelace' && git('status', '--porcelain') === '');
    check('then there is nowhere to push to yet, and it says how to add one', /Nowhere to push to yet/.test(await page.innerText('.git-remote')) && /gh repo create/.test(await page.innerText('.git-remote')));
    await shot('git-3-committed');
    await page.fill('#git-remote', 'https://github.com/acme/storied.git');
    await page.click('.git-remote button[type="submit"]');
    await page.waitForSelector('.git-push');
    check('an origin on GitHub is added, and the branch can be published', git('remote', 'get-url', 'origin') === 'https://github.com/acme/storied.git' && /Publish main/.test(await page.innerText('.git-push')) && await page.isVisible('.git-page .page-head a[title="Open acme/storied"]'));
    // GitHub itself is not reached from here: pushes to it land in a repository on this computer.
    git('config', 'url.' + bare + '.pushInsteadOf', 'https://github.com/acme/storied.git');
    await page.click('.git-push');
    await page.waitForFunction(() => /up to date/.test(document.querySelector('.git-page .page-sub').textContent));
    check('published, it follows origin/main', git('rev-parse', '--abbrev-ref', 'main@{upstream}') === 'origin/main' && require('child_process').execFileSync('git', ['--git-dir', bare, 'log', '--format=%s', 'main']).toString().trim() === 'The shop');
    // Two changes: one is committed, the other left out of it.
    fs.appendFileSync(path.join(storied, 'routes.php'), "Route::get('/orders', fn () => view('orders'));\n");
    fs.writeFileSync(path.join(storied, 'notes [draft].md'), '# Notes\n\nOrders ship on Mondays.\n');
    await page.waitForSelector('.git-file[data-path="notes [draft].md"]', { timeout: 10000 });
    check('a change made outside the console is listed as it is made', await page.isVisible('.git-file[data-path="routes.php"] .git-mark.s-modified') && (await page.innerText('.nav-item[data-section="git"]')).includes('2'));
    await page.click('.git-file[data-path="routes.php"] .git-file-name');
    await page.waitForSelector('.git-diff-card[data-path="routes.php"] .gl.add');
    check('its diff numbers the line added after those it follows', (await page.$$eval('.git-diff-card .gl.add i', (els) => els.map((e) => e.textContent).join(','))) === ',4');
    await shot('git-4-diff');
    await page.click('.git-file[data-path="notes [draft].md"] .git-check input');
    await page.fill('#git-summary', 'Add the orders route');
    await page.fill('#git-description', 'Lists every order.');
    check('a file left out is said on the button', /Commit 1 file to main/.test(await page.innerText('.git-commit-go')));
    await page.keyboard.press('Control+Enter');
    await page.waitForFunction(() => document.querySelectorAll('.git-file').length === 1);
    check('only what was chosen is committed', git('show', '--name-only', '--format=%s', 'HEAD').split('\n').filter(Boolean).join('|') === 'Add the orders route|routes.php' && git('status', '--porcelain') === '?? "notes [draft].md"');
    check('and it waits to be pushed', /1 commit to push/.test(await page.innerText('.git-page .page-sub')) && /Push\s*1/.test(await page.innerText('.git-push')));
    await page.evaluate(() => { location.hash = hashFor('git', 'changes', 'routes.php'); });
    await page.waitForSelector('.git-diff-card[data-path="notes [draft].md"]');
    check('a file no longer changed, named in the address, opens the first that is', await page.isVisible('.git-file.on[data-path="notes [draft].md"]') && /notes \[draft\]\.md/.test(await page.innerText('.crumbs')));
    await page.click('.git-file[data-path="notes [draft].md"] .git-file-undo');
    await page.waitForSelector('.ask');
    check('putting back a new file says it is deleted, and cannot be brought back', /Put back notes \[draft\]\.md\?/.test(await page.innerText('.ask')) && /It is new, so it is deleted/.test(await page.innerText('.ask')) && /git cannot bring it back/.test(await page.innerText('.ask')));
    await page.click('.ask button:has-text("Put it back")');
    await page.waitForSelector('.git-clean');
    check('and it is gone', !fs.existsSync(path.join(storied, 'notes [draft].md')));
    // History: the latest commit, not pushed, is undone and made again.
    await page.click('.git-tab:has-text("History")');
    await page.waitForSelector('.git-commit-card');
    check('History lists the commits, the latest open, not pushed yet', (await page.$$eval('.git-commit-row .git-commit-subject', (els) => els.map((e) => e.textContent).join('|'))) === 'Add the orders route|The shop'
      && await page.isVisible('.git-commit-row.on .git-unpushed') && /Not pushed/.test(await page.innerText('.git-commit-card')) && /Lists every order\./.test(await page.innerText('.git-commit-body')));
    check('with what it changed', await page.isVisible('.git-commit-page, .git-diff-card[data-path="routes.php"]') && /1 file changed/.test(await page.innerText('.git-files-head')));
    await shot('git-5-history');
    await page.click('.git-undo');
    await page.waitForSelector('.ask');
    check('Undo says nothing is lost', /Nothing is lost/.test(await page.innerText('.ask')));
    await page.click('.ask button:has-text("Undo it")');
    await page.waitForSelector('.git-file[data-path="routes.php"]');
    check('undone, its change is back, and its words are ready to commit again', git('log', '--format=%s') === 'The shop' && (await page.inputValue('#git-summary')) === 'Add the orders route' && (await page.inputValue('#git-description')) === 'Lists every order.');
    await page.click('.git-commit-go');
    await page.waitForSelector('.git-clean');
    await page.click('.git-push');
    await page.waitForFunction(() => /up to date/.test(document.querySelector('.git-page .page-sub').textContent));
    check('pushed', require('child_process').execFileSync('git', ['--git-dir', bare, 'log', '--format=%s', 'main']).toString().trim().split('\n')[0] === 'Add the orders route');
    // Branches: one made, then back to main.
    await page.click('.git-branch-btn');
    await page.click('.git-branch-menu button:has-text("New branch")');
    await page.fill('#git-branch-name', 'feature/refunds');
    await page.click('.git-new-branch button[type="submit"]');
    await page.waitForFunction(() => /feature\/refunds/.test(document.querySelector('.git-branch-btn').textContent));
    check('a branch is made and checked out, and can be published', git('branch', '--show-current') === 'feature/refunds' && /Publish feature\/refunds/.test(await page.innerText('.git-push')));
    await page.click('.git-branch-btn');
    await shot('git-6-branches');
    check('the branches are listed, the one checked out marked', (await page.$$eval('.git-branch-menu .menu-item[data-branch]', (els) => els.map((e) => e.dataset.branch).join(' '))) === 'feature/refunds main' && await page.isVisible('.git-branch-menu .menu-item.on[data-branch="feature/refunds"]'));
    await page.click('.git-branch-menu .menu-item[data-branch="main"]');
    await page.waitForFunction(() => /main/.test(document.querySelector('.git-branch-btn strong').textContent));
    check('and switched back', git('branch', '--show-current') === 'main');
    // A pushed commit is reverted, not undone.
    await page.click('.git-tab:has-text("History")');
    await page.waitForSelector('.git-commit-card');
    check('a pushed commit offers no undo, but a revert', !(await page.isVisible('.git-undo')) && await page.isVisible('.git-revert') && /Pushed/.test(await page.innerText('.git-commit-card')));
    await page.click('.git-revert');
    await page.waitForSelector('.ask');
    check('Revert says a new commit undoes it, and it stays in the history', /A new commit is made that undoes what/.test(await page.innerText('.ask')) && /stays in the history/.test(await page.innerText('.ask')));
    await page.click('.ask button:has-text("Revert it")');
    await page.waitForFunction(() => /Revert/.test((document.querySelector('.git-commit-row .git-commit-subject') || {}).textContent || ''));
    check('reverted with a new commit, the route gone again', git('log', '-1', '--format=%s') === 'Revert "Add the orders route"' && !fs.readFileSync(path.join(storied, 'routes.php'), 'utf8').includes('/orders'));
    await page.keyboard.press('Control+k');
    await page.keyboard.type('push');
    check('⌘K pushes too', (await page.innerText('.palette')).includes('Push to origin'));
    await page.keyboard.press('Escape');
    await shot('git-7-reverted');
    await page.goto('about:blank');
  }

  // A Go app on Laravel Cloud: Postgres, which its build reaches, and never a database it has no driver for.
  {
    const gostore = path.join(work, 'gostore');
    fs.cpSync(path.join(repo, 'examples', 'shop', 'highlevel'), path.join(gostore, 'highlevel'), { recursive: true });
    fs.mkdirSync(path.join(gostore, 'bootstrap'));
    fs.writeFileSync(path.join(gostore, 'go.mod'), 'module app\n\ngo 1.27\n\nrequire go.laravel.com v0.2.0\n');
    fs.writeFileSync(path.join(gostore, 'bootstrap', 'app.go'), 'package bootstrap\n\nimport (\n\t"go.laravel.com/db/postgres"\n)\n');
    fs.writeFileSync(path.join(gostore, 'bootstrap', 'highlevel.go'), 'package bootstrap\n\nimport (\n\t"go.laravel.com/db/sqlite"\n)\n');
    fs.writeFileSync(path.join(gostore, '.gitignore'), 'cloud-state.json\n');
    const git = (...args) => require('child_process').execFileSync('git', ['-c', 'user.name=Ada', '-c', 'user.email=ada@example.com', '-c', 'init.defaultBranch=main', ...args], { cwd: gostore, stdio: 'pipe' });
    git('init', '-q');
    git('add', '-A');
    git('commit', '-qm', 'The store, in Go');
    git('remote', 'add', 'origin', 'git@github.com:acme/gostore.git');
    git('update-ref', 'refs/remotes/origin/main', 'HEAD');
    git('branch', '-q', '--set-upstream-to=origin/main');
    const state = path.join(gostore, 'cloud-state.json');
    fs.writeFileSync(state, JSON.stringify({ signedIn: true, apps: [], deployments: [] }));
    await page.goto(await consoleIn(gostore, { HIGHLEVEL_CLOUD: path.join(__dirname, 'fake-cloud.js'), FAKE_CLOUD_STATE: state }));
    await page.waitForSelector('.nav-item[data-section="deploy"]');
    await go('deploy');
    await page.waitForSelector('.deploy-ship');
    check('a Go app is told how Cloud builds, runs and migrates it', /Laravel Go app/.test(await page.innerText('.deploy-built')) && /\.\/app migrate --force/.test(await page.innerText('.deploy-built')));
    check('and is given Postgres, which its build reaches', (await page.inputValue('#deploy-database')) === 'postgres' && !(await page.isVisible('.deploy-unusable')));
    check('MySQL is marked as not in its build', /MySQL, not in its build/.test(await page.innerText('#deploy-database')));
    await page.selectOption('#deploy-database', 'mysql');
    await page.waitForSelector('.deploy-unusable');
    check('chosen, it says how to build its driver, and the app cannot be made with it', /Register mysql\.Driver/.test(await page.innerText('.deploy-unusable')) && await page.isDisabled('.deploy-ship-go'));
    await shot('deploy-10-go-mysql');
    await page.selectOption('#deploy-database', 'postgres');
    await page.waitForSelector('.deploy-unusable', { state: 'detached' });
    check('with Postgres again, it can', !(await page.isDisabled('.deploy-ship-go')));
    await page.goto('about:blank');
  }

  console.log('The console in other languages: Arabic, right to left, and Chinese');
  {
    const said = (lang) => JSON.parse(fs.readFileSync(path.join(repo, 'src', 'console', 'i18n', lang + '.json'), 'utf8'));
    const ar = said('ar');
    const zh = said('zh');
    const tongues = path.join(work, 'tongues');
    fs.mkdirSync(tongues);
    const there = await workspaceIn(tongues, { HOME: path.join(work, 'home') });
    // A browser whose own language is Arabic, as Egypt's would be: no choice made yet.
    const context = await browser.newContext({ locale: 'ar-EG', viewport: { width: 1400, height: 900 } });
    const p = await context.newPage();
    p.setDefaultTimeout(8000);
    p.on('pageerror', (e) => errors.push('in Arabic: ' + e.message));
    p.on('console', (m) => { if (m.type() === 'error') errors.push('in Arabic: ' + m.text()); });
    await p.goto(there.url);
    await p.waitForSelector('.welcome');
    check('a browser that speaks Arabic is answered in Arabic, right to left', (await p.getAttribute('html', 'lang')) === 'ar' && (await p.getAttribute('html', 'dir')) === 'rtl');
    check('the welcome says what it says in the Arabic catalogue', !!ar['Describe it high level.'] && (await p.innerText('.welcome h1')).includes(ar['Describe it high level.']) && (await p.innerText('.welcome .lead')).includes(ar['Write your models, rules and pages as short JSON entries. Highlevel generates the app you would have written by hand, and keeps it in step as the entries change.'].slice(0, 20)));
    // The workspace draws its top bar afresh as its state arrives: measured between two draws, an element has no box yet.
    const box = async (sel) => {
      for (let tries = 0; tries < 40; tries++) {
        const found = await p.locator(sel).first().boundingBox();
        if (found) return found;
        await p.waitForTimeout(50);
      }
      throw new Error('never laid out: ' + sel);
    };
    check('the page is laid out from the right: the brand on the right, the controls on the left', (await box('.ws-brand')).x > (await box('.ws-top-end')).x);
    check('code stays left to right inside it', await p.evaluate(() => getComputedStyle(document.querySelector('.welcome-where code')).direction === 'ltr'));
    check('the picker names the language in itself, and offers all ten', (await p.innerText('.lang-pick .lang-name')) === 'العربية' && (await p.locator('.lang-pick option').count()) === 10 && (await p.inputValue('.lang-pick select')) === 'ar');
    check('each named in its own language', (await p.locator('.lang-pick option[value="zh"]').innerText()) === '简体中文' && (await p.locator('.lang-pick option[value="hi"]').getAttribute('lang')) === 'hi');
    await shot('lang-1-arabic');
    await Promise.all([p.waitForNavigation(), p.selectOption('.lang-pick select', 'zh')]);
    await p.waitForSelector('.welcome');
    check('Chinese chosen, the page is drawn again in Chinese, left to right', (await p.getAttribute('html', 'lang')) === 'zh' && (await p.getAttribute('html', 'dir')) === 'ltr' && (await p.innerText('.welcome h1')).includes(zh['Describe it high level.']));
    const again = await context.newPage();
    await again.goto(there.url);
    await again.waitForSelector('.welcome');
    check('the choice is kept, though the browser still speaks Arabic', (await again.getAttribute('html', 'lang')) === 'zh');
    await again.close();
    await Promise.all([p.waitForNavigation(), p.selectOption('.lang-pick select', 'en')]);
    await p.waitForSelector('.welcome');
    check('and English chosen, the English is back', (await p.getAttribute('html', 'lang')) === 'en' && (await p.innerText('.welcome h1')).includes('Describe it high level.'));
    await there.stop();

    // A project's studio, in Arabic.
    await context.clearCookies();
    await p.goto(await consoleIn(shop));
    await p.waitForSelector('.nav-item[data-section="settings"]');
    check('the studio is in Arabic too, its sections named in Arabic', (await p.getAttribute('html', 'dir')) === 'rtl' && (await p.getAttribute('.nav-item[data-section="settings"]', 'title')).startsWith(ar['Settings']));
    check('its side bar is on the right', (await box('.nav')).x > 700);
    check('a way on points the way the page reads', await p.evaluate(() => { const lu = document.querySelector('.lu.mirror'); return !lu || getComputedStyle(lu).transform !== 'none'; }));
    await p.click('.nav-item[data-section="settings"]');
    await p.waitForSelector('.lang-pick.roomy');
    check('Settings has the language, Arabic chosen', (await p.inputValue('.lang-pick.roomy select')) === 'ar');
    await shot('lang-2-studio-arabic');
    await context.close();
  }

  check('the page logged no errors: ' + errors.join(' | '), errors.length === 0);
  await browser.close();
  fs.rmSync(work, { recursive: true, force: true });
}

main()
  .then(() => { console.log('The console works.'); })
  .catch(async (e) => {
    console.error(e.message);
    process.exitCode = 1;
    if (shots && global.failedPage) await global.failedPage.screenshot({ path: path.join(shots, 'failed.png') }).catch(() => {});
  })
  .finally(() => { started.forEach((c) => c.kill()); setTimeout(() => process.exit(), 200); });
