#!/usr/bin/env node
// A stand-in for Laravel Cloud's CLI under test. It answers the commands
// Highlevel runs, as the real one answers them with `--json`: one line of
// JSON on stdout for an answer, a line for each change as a deploy goes,
// and errors on stderr. What Cloud would hold is kept in a file, named by
// FAKE_CLOUD_STATE, so that one run sees what an earlier one made.
//
// A deploy takes about six seconds, its logs growing as it goes, so that
// following it can be seen. A commit whose message has "break" in it fails
// to build; one with "slow" in it builds five times slower. A deployment is
// cancelled as on Cloud's dashboard, where alone Cloud cancels one: by
// setting its status to "cancelled" in the state file while it builds.
'use strict';

const fs = require('fs');
const { execFileSync } = require('child_process');

const file = process.env.FAKE_CLOUD_STATE;
const load = () => { try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch (e) { return { signedIn: false, apps: [], deployments: [] }; } };
const save = (state) => fs.writeFileSync(file, JSON.stringify(state, null, 2));
const out = (value) => process.stdout.write(JSON.stringify(value) + '\n');
const refuse = (message, code) => { process.stderr.write(JSON.stringify({ error: true, message, ...(code ? { code } : {}) }) + '\n'); process.exit(1); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const git = (...args) => { try { return execFileSync('git', args, { stdio: ['ignore', 'pipe', 'ignore'] }).toString().trim(); } catch (e) { return ''; } };
const flag = (name) => { const at = args.indexOf('--' + name); return at >= 0 ? args[at + 1] : undefined; };

const args = process.argv.slice(2);
const [command] = args;

// The steps of a deploy, each with when it starts and ends, in seconds, and what it prints.
const STEPS = [
  ['build', 'Install Composer dependencies', 0, 1.6, ['Installing dependencies from lock file', '  - Installing laravel/framework (v12.0.0)', '  - Installing laravel/sanctum (v4.0.0)', 'Generating optimized autoload files']],
  ['build', 'Build assets', 1.6, 3.2, ['> vite build', 'vite v6.0.0 building for production...', '✓ 412 modules transformed.', 'public/build/manifest.json  0.6 kB']],
  ['deploy', 'Run the deploy command', 3.2, 4.6, ['php artisan migrate --force', '  INFO  Running migrations.', '  2026_01_01_000001_highlevel_batch_1 ..... 3ms DONE']],
  ['deploy', 'Go live', 4.6, 5.6, ['Routing traffic to the new release']],
];

function logsOf(d) {
  const elapsed = ((d.finished || Date.now()) - d.began) / 1000 / (d.pace || 1);
  const failed = d.breaks;
  const cancelled = d.status === 'cancelled';
  const phase = (name) => {
    const steps = STEPS.filter((s) => s[0] === name).map(([, description, from, to, lines], i) => {
      if (elapsed < from) return null;
      const broke = failed && description === 'Build assets';
      const shown = broke ? ['> vite build', 'error: Could not resolve "./missing"'] : lines.slice(0, Math.max(1, Math.ceil(lines.length * Math.min(1, (elapsed - from) / (to - from)))));
      const done = elapsed >= to || broke;
      const status = broke ? 'failed' : done ? 'finished' : cancelled ? 'cancelled' : 'running';
      return { step: name + '-' + i, status, description, output: shown.join('\n'), durationMs: done ? Math.round((to - from) * 1000 * (d.pace || 1)) : null, time: null };
    }).filter(Boolean);
    const cut = failed ? steps.findIndex((s) => s.status === 'failed') : -1;
    return { available: steps.length > 0, steps: cut >= 0 ? steps.slice(0, cut + 1) : steps };
  };
  const build = phase('build');
  return { deploymentId: d.id, deploymentStatus: d.status, build, deploy: failed ? { available: false, steps: [] } : phase('deploy') };
}

function shown(d) {
  return { id: d.id, status: d.status, commitHash: d.commit, commitMessage: d.message, commitAuthor: 'Ada', startedAt: new Date(d.began).toISOString(), finishedAt: d.finished ? new Date(d.finished).toISOString() : null, failureReason: d.failure || null, branchName: d.branch, environment: { id: d.environment, name: 'production', url: d.url }, initiator: { name: 'Ada Lovelace' } };
}

async function deploy(state, app, environment) {
  const id = 'depl-' + String(state.deployments.length + 1).padStart(4, '0');
  const message = git('log', '-1', '--format=%s');
  const pace = /slow/.test(message) ? 5 : 1;
  const d = { id, app: app.id, environment: environment.id, url: environment.url, branch: environment.branch, commit: git('rev-parse', 'HEAD'), message, began: Date.now(), status: 'build.running', breaks: /break/.test(message), pace };
  state.deployments.push(d);
  save(state);
  out({ deployment_id: id, status: 'initiated', timestamp: 1 });
  const at = (s) => sleep(Math.max(0, d.began + s * 1000 * pace - Date.now()));
  // While it builds, a cancel on the dashboard ends it, as `cloud deploy` ends then.
  const building = async (s) => {
    while (Date.now() < d.began + s * 1000 * pace) {
      if ((load().deployments.find((x) => x.id === id) || {}).status === 'cancelled') {
        Object.assign(d, { status: 'cancelled', finished: Date.now() });
        save(state);
        out({ deployment_id: id, status: 'cancelled', message: 'Cancelled', timestamp: 1 });
        refuse('Deployment `' + id + '` was cancelled.');
      }
      await sleep(150);
    }
  };
  if (d.breaks) {
    await at(2);
    Object.assign(d, { status: 'build.failed', finished: Date.now(), failure: 'The build command failed.' });
    save(state);
    out({ deployment_id: id, status: 'failed', failure_reason: d.failure, failed_step: { phase: 'build', description: 'Build assets' }, hint: 'Check the build and deploy commands with environment:get' });
    refuse('Deployment failed: ' + d.failure);
  }
  out({ status: 'build.running', message: 'Build running', timestamp: 1 });
  await building(3.2);
  d.status = 'deployment.running'; save(state);
  out({ status: 'deployment.running', message: 'Deployment running', timestamp: 1 });
  await at(5.8);
  Object.assign(d, { status: 'deployment.succeeded', finished: Date.now() });
  environment.currentDeploymentId = id;
  save(state);
  out({ status: 'deployment.succeeded', message: 'Deployment succeeded!', timestamp: 1, duration: '6s', url: environment.url });
}

(async () => {
  const state = load();
  if (command === '--version') return console.log('@laravel/cloud-cli/0.8.8 linux-x64 node-v22.11.0');
  if (command === 'auth') {
    console.log('Opening browser: https://cloud.laravel.com/cli/authorize?state=stand-in');
    console.log('Waiting for authentication...');
    await sleep(800);
    state.signedIn = true;
    save(state);
    return console.log('Authenticated with `Acme`.');
  }
  if (!args.includes('--json') || !args.includes('--no-interaction') && ['deploy', 'ship'].includes(command)) refuse('The stand-in expects --json, and --no-interaction for a deploy.');
  if (!state.signedIn) refuse('You are not signed in. Run `cloud auth` to sign in.', 'auth_required');
  const appById = (id) => state.apps.find((a) => a.id === id);
  switch (command) {
    case 'application:list':
      return out(state.apps);
    case 'deployment:list':
      return out(state.deployments.filter((d) => d.environment === args[1]).map(shown).reverse());
    case 'deployment:get': {
      const d = state.deployments.find((x) => x.id === args[1]);
      return d ? out(shown(d)) : refuse('Deployment not found.', 'resource_not_found');
    }
    case 'deployment:logs': {
      const d = state.deployments.find((x) => x.id === args[1]);
      return d ? out(logsOf(d)) : refuse('Deployment not found.', 'resource_not_found');
    }
    case 'deploy': {
      const app = appById(args[1]);
      const environment = app && app.environments.find((e) => e.name === args[2]);
      if (!environment) refuse('Unable to resolve environment.', 'resource_not_found');
      return deploy(state, app, environment);
    }
    case 'ship': {
      const remote = git('remote', 'get-url', 'origin');
      const repository = remote.replace(/^.*github\.com[:/]/, '').replace(/\.git$/, '');
      const name = flag('name');
      const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, '-');
      const environment = { id: 'env-' + slug, name: 'production', branch: git('symbolic-ref', '--short', 'HEAD'), url: 'https://' + slug + '.laravel.cloud', status: 'running', currentDeploymentId: null };
      const app = { id: 'app-' + slug, name, slug, region: flag('region'), repositoryFullName: repository, defaultEnvironmentId: environment.id, environments: [environment], organization: { name: 'Acme', slug: 'acme' }, database: flag('database') };
      state.apps.push(app);
      save(state);
      out({ status: 'created', message: 'Application ' + name + ' created in ' + flag('region') + ', with a ' + flag('database') + ' database.', timestamp: 1 });
      return deploy(state, app, environment);
    }
    default:
      refuse('The stand-in does not know `' + command + '`.');
  }
})();
