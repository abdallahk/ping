// The Highlevel console: the agent, docked beside every section.
//
// It is the coding agent chosen, Claude Code, OpenCode or Grok Build, as installed on
// this computer, run with Highlevel's operations as its tools. It is told what is open in the console, what it
// writes is shown as it writes it, and each run ends with what it changed:
// to look over, to apply, or to take back.
'use strict';

/// The agents the console runs, and how each is installed and signed in.
const HARNESSES = {
  claude: { name: 'Claude Code', install: 'curl -fsSL https://claude.ai/install.sh | bash', variable: 'HIGHLEVEL_CLAUDE',
    about: t('It works with a Claude subscription or an API key.') },
  opencode: { name: 'OpenCode', install: 'curl -fsSL https://opencode.ai/v2/install | bash', variable: 'HIGHLEVEL_OPENCODE',
    about: t('It works with the model provider you sign it in to, or with a provider’s API key in the environment.') },
  grok: { name: 'Grok Build', install: 'curl -fsSL https://x.ai/cli/unified/install.sh | bash', variable: 'HIGHLEVEL_GROK',
    about: t('It works with a Grok account or an xAI API key.') },
};
/// The agent this console runs: the one chosen, of those it can run.
const harnessKey = () => (HARNESSES[chosenAgent()] ? chosenAgent() : 'claude');
const harness = () => HARNESSES[harnessKey()];
/// How the chosen agent stands on this computer, once asked.
const harnessState = () => (S.agent.status && S.agent.status.agents && S.agent.status.agents[harnessKey()]) || null;

S.agent = { status: null, events: [], next: 0, running: false, login: null, input: '', checking: false, partial: '', code: '' };
S.dock = {
  // Open from the start, but for someone who chose to build without an agent.
  open: localStorage.getItem('highlevel-dock') ? localStorage.getItem('highlevel-dock') !== 'closed' : localStorage.getItem('highlevel-agent') !== 'no',
  width: Math.min(640, Math.max(320, Number(localStorage.getItem('highlevel-dock-width')) || 400)),
  // The context the person took off the next message.
  without: null,
  mention: null,
  // Files for the next message: each as it is sent to the console, then kept there.
  files: [],
  // Pictures of the images sent, by the id the console kept them under, to show in the conversation.
  thumbs: {},
};

const dockOpen = () => S.dock.open;

function openDock(focus) {
  if (!S.dock.open) {
    S.dock.open = true;
    localStorage.setItem('highlevel-dock', 'open');
    render();
  }
  agentStatus();
  agentPoll(true);
  if (focus) requestAnimationFrame(focusComposer);
}

function closeDock() {
  S.dock.open = false;
  localStorage.setItem('highlevel-dock', 'closed');
  render();
}

const toggleDock = () => (S.dock.open ? closeDock() : openDock(true));

function focusComposer() {
  const box = document.querySelector('.agent-input');
  if (box && !box.disabled) { box.focus(); box.setSelectionRange(box.value.length, box.value.length); }
}

async function agentStatus() {
  const was = agentReady();
  S.agent.checking = true;
  redrawAgent();
  try { S.agent.status = await api('GET', '/api/agent'); } catch (e) { S.agent.status = null; }
  S.agent.checking = false;
  redrawAgent();
  // Home asks the agent too: it follows when the agent becomes ready, or stops being.
  if (agentReady() !== was && S.state && !typing()) render();
}

/// The agent's words: the conversation and its state, without the composer,
/// which keeps what is being typed in it.
function redrawAgent() {
  const dock = root.querySelector('.dock');
  if (!dock) return;
  const head = dock.querySelector('.dock-head');
  if (head) head.replaceWith(DockHead());
  const log = dock.querySelector('.dock-body');
  if (log) {
    const atEnd = log.scrollTop + log.clientHeight >= log.scrollHeight - 24;
    const opened = [...log.querySelectorAll('details')].map((d) => d.open);
    log.replaceChildren(...DockBody());
    [...log.querySelectorAll('details')].forEach((d, i) => { if (opened[i]) d.open = true; });
    if (atEnd) log.scrollTop = log.scrollHeight;
  }
  const foot = dock.querySelector('.dock-foot');
  if (foot && foot.dataset.ready !== String(agentReady())) foot.replaceWith(Composer());
  else if (foot) {
    foot.querySelector('.composer-context').replaceChildren(...ContextChips());
    foot.querySelector('.agent-bar').replaceChildren(AgentBar());
  }
}

const agentReady = () => {
  const st = harnessState();
  return !!(st && st.installed && st.signed_in && S.state && S.state.project);
};

// ---------------------------------------------------------------- prose

/// Text with the little formatting an answer uses: paragraphs, lists, code.
function Prose(text) {
  const out = [];
  const inline = (line) => line.split(/(`[^`]+`|\*\*[^*]+\*\*)/).map((part) => (part.startsWith('`') && part.length > 2 ? code(part.slice(1, -1)) : part.startsWith('**') && part.length > 4 ? h('strong', {}, part.slice(2, -2)) : part));
  String(text).split(/```[a-z]*\n?/).forEach((block, i) => {
    if (i % 2) { out.push(h('pre', {}, block.replace(/\n$/, ''))); return; }
    for (const para of block.split(/\n{2,}/)) {
      const lines = para.split('\n').filter((l) => l.trim());
      if (!lines.length) continue;
      if (lines.every((l) => /^\s*([-*]|\d+\.)\s+/.test(l))) out.push(h(/^\s*\d/.test(lines[0]) ? 'ol' : 'ul', {}, lines.map((l) => h('li', {}, inline(l.replace(/^\s*([-*]|\d+\.)\s+/, ''))))));
      else if (/^#+\s/.test(lines[0]) && lines.length === 1) out.push(h('h5', {}, inline(lines[0].replace(/^#+\s*/, ''))));
      else out.push(h('p', {}, lines.map((l, k) => [k ? h('br') : '', inline(l.replace(/^#+\s*/, ''))])));
    }
  });
  return out;
}

// ---------------------------------------------------------------- the conversation

/// The events as turns: what was asked, then what the agent did and said,
/// how it ended and what it changed.
function agentTurns() {
  const out = [];
  let turn = null;
  // A change of agent is told at the head of the turn it begins.
  let switched = null;
  for (const e of S.agent.events) {
    if (e.kind === 'switched') { switched = e; continue; }
    if (e.kind === 'user') { turn = { user: e, items: [], done: null, changes: null, undone: false, switched }; switched = null; out.push(turn); continue; }
    if (!turn) { turn = { user: null, items: [], done: null, changes: null, undone: false }; out.push(turn); }
    if (e.kind === 'done') turn.done = e;
    else if (e.kind === 'changes') turn.changes = e;
    else if (e.kind === 'undone') { const t = out.find((x) => x.changes && x.changes.run === e.run); if (t) t.undone = true; }
    else turn.items.push(e);
  }
  return out;
}

/// What a tool was asked to do, in a few words of its arguments.
function toolSaid(name, input) {
  const v = input || {};
  const pick = ['model', 'name', 'field', 'job', 'action', 'page', 'what', 'names', 'to', 'file_path', 'pattern', 'version'].map((k) => v[k]).filter((x) => x != null);
  const text = (pick.length ? pick : Object.values(v)).map((x) => (typeof x === 'string' ? x : Array.isArray(x) ? x.join(', ') : JSON.stringify(x))).join(' · ');
  return text.length > 80 ? text.slice(0, 80) + '…' : text;
}

const TOOL_WORDS = { check: t('Checked the entries'), status: t('Read the status'), plan: t('Planned the apply'), apply: t('Applied the entries'), write: t('Wrote an entry'), Read: t('Read'), Glob: t('Looked for files'), Grep: t('Searched the files'), Edit: t('Edited'), Write: t('Wrote') };

function ToolRow(e, result) {
  const label = TOOL_WORDS[e.name] || title(String(e.name).replace(/_/g, ' '));
  const state = result ? (result.ok ? 'ok' : 'bad') : S.agent.running ? 'now' : 'ok';
  return h('details', { class: 'toolcall ' + state },
    h('summary', {},
      h('i', { class: 'state' }, state === 'now' ? Icon('LoaderCircle', 'spin') : state === 'ok' ? Icon('Check') : Icon('X')),
      h('strong', {}, label), h('span', { class: 'muted' }, toolSaid(e.name, e.input))),
    h('pre', {}, JSON.stringify(e.input, null, 2)), result && h('pre', { class: 'said' }, result.text));
}

function Turn(turn, last) {
  const a = S.agent;
  const results = Object.fromEntries(turn.items.filter((e) => e.kind === 'result').map((e) => [e.id, e]));
  const body = [];
  let tools = [];
  const flush = () => { if (tools.length) body.push(h('div', { class: 'tools' }, tools)); tools = []; };
  for (const e of turn.items) {
    if (e.kind === 'tool') tools.push(ToolRow(e, results[e.id]));
    else if (e.kind === 'text') { flush(); body.push(h('div', { class: 'msg agent' }, Prose(e.text))); }
    else if (e.kind === 'start' && e.server !== 'connected') { flush(); body.push(h('div', { class: 'msg note bad' }, Icon('TriangleAlert'), t('Highlevel’s tools did not reach the agent ({status}).', { status: e.server }))); }
  }
  flush();
  const working = last && a.running;
  if (working && a.partial) body.push(h('div', { class: 'msg agent writing' }, Prose(a.partial)));
  if (working) body.push(h('div', { class: 'msg note working' }, h('i', { class: 'spark working' }), a.partial ? t('Writing…') : t('Working…')));
  if (turn.done && !turn.done.ok) body.push(h('div', { class: 'msg note bad' }, Icon('CircleAlert'), turn.done.text || t('The agent stopped.')));
  if (turn.changes) body.push(ChangesCard(turn));
  if (turn.done && turn.done.ok) {
    const took = [turn.done.turns && t.n(turn.done.turns, '{n} step', '{n} steps'), turn.done.ms && (turn.done.ms < 60000 ? t('{seconds}s', { seconds: Math.max(1, Math.round(turn.done.ms / 1000)) }) : t('{minutes}m', { minutes: Math.round(turn.done.ms / 60000) }))].filter(Boolean).join(' · ');
    body.push(h('div', { class: 'turn-end' }, Icon('Check'), t('Done'), took && h('span', {}, took)));
  }
  return h('section', { class: 'turn' },
    turn.switched && h('div', { class: 'turn-switch' }, Icon('ArrowLeftRight'), t('A new conversation, with {agent}', { agent: turn.switched.name })),
    turn.user && h('div', { class: 'msg you' }, turn.user.context && h('span', { class: 'asked-on' }, Icon('AtSign'), turn.user.context), h('div', {}, turn.user.text),
      turn.user.attachments && turn.user.attachments.length > 0 && SentFiles(turn.user.attachments)),
    body);
}

/// What a run changed: its files, to look over, apply or take back.
function ChangesCard(turn) {
  const c = turn.changes;
  const files = c.files || [];
  const count = (f) => {
    const d = lineDiff(f.before || '', f.after || '');
    return [d.filter((x) => x[0] === '+').length, d.filter((x) => x[0] === '-').length];
  };
  const pending = pendingCount();
  const latest = agentTurns().filter((t) => t.changes && !t.undone).pop() === turn;
  const live = !!(S.state && S.state.app);
  return h('div', { class: 'changes-card' + (turn.undone ? ' undone' : '') },
    h('div', { class: 'changes-head' },
      Icon('FileJson'), h('strong', {}, t.n(files.length, 'Changed {n} file', 'Changed {n} files')),
      turn.undone && tag(t('Undone'))),
    h('ul', {}, files.map((f) => {
      const [plus, minus] = count(f);
      return h('li', { class: 'cf-' + f.status },
        h('button', { class: 'linkbtn', title: t('See the change'), onclick: () => openPanel('agent-diff', { run: c.run, path: f.path }) }, f.path.replace(/^highlevel\//, '')),
        h('span', { class: 'delta' }, plus ? h('b', { class: 'plus' }, '+' + plus) : '', minus ? h('b', { class: 'minus' }, '−' + minus) : ''));
    })),
    !turn.undone && h('div', { class: 'changes-actions' },
      button([Icon('GitBranch'), t('Review')], () => openPanel('agent-diff', { run: c.run })),
      latest && button([Icon('Undo2'), t('Undo this run')], () => undoRun(c.run)),
      latest && pending > 0 && !live && button([Icon('Play'), t('Apply {count}', { count: pending })], () => openPanel('review'), 'primary')));
}

async function undoRun(run) {
  const yes = await ask(t('Take back what the agent changed?'), { yes: t('Undo'), detail: t('Each file it changed goes back to how it was before it ran. Code already applied from them stays until the next apply.') });
  if (!yes) return;
  const r = await api('POST', '/api/agent/undo', { run });
  if (!r.ok) { toast(r.text, 'bad'); return; }
  toast(t.n(r.files, 'Run undone. {n} file is back as it was.', 'Run undone. {n} files are back as they were.'));
  if (S.drawer && S.drawer.type === 'agent-diff') S.drawer = null;
  await reload();
  render();
  redrawDrawer();
  agentPoll(true);
}

// ---------------------------------------------------------------- a line diff

/// The lines of `a` and `b` as ' ' kept, '-' taken out and '+' put in.
function lineDiff(a, b) {
  const x = a ? a.split('\n') : [];
  const y = b ? b.split('\n') : [];
  // Most changes are a few lines in a file: what both share at the ends is kept as it is.
  let start = 0;
  while (start < x.length && start < y.length && x[start] === y[start]) start++;
  let end = 0;
  while (end < x.length - start && end < y.length - start && x[x.length - 1 - end] === y[y.length - 1 - end]) end++;
  const xs = x.slice(start, x.length - end);
  const ys = y.slice(start, y.length - end);
  const out = x.slice(0, start).map((l) => [' ', l]);
  if (xs.length * ys.length > 4e6) {
    out.push(...xs.map((l) => ['-', l]), ...ys.map((l) => ['+', l]));
  } else {
    const n = xs.length;
    const m = ys.length;
    const lcs = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
    for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) lcs[i][j] = xs[i] === ys[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
    let i = 0;
    let j = 0;
    while (i < n && j < m) {
      if (xs[i] === ys[j]) { out.push([' ', xs[i]]); i++; j++; }
      else if (lcs[i + 1][j] >= lcs[i][j + 1]) out.push(['-', xs[i++]]);
      else out.push(['+', ys[j++]]);
    }
    while (i < n) out.push(['-', xs[i++]]);
    while (j < m) out.push(['+', ys[j++]]);
  }
  out.push(...x.slice(x.length - end).map((l) => [' ', l]));
  return out;
}

/// A diff as a reader wants it: the changed lines with three around each, the rest folded.
function DiffView(before, after) {
  const d = lineDiff(before || '', after || '');
  const near = new Set();
  d.forEach((l, i) => { if (l[0] !== ' ') for (let k = i - 3; k <= i + 3; k++) near.add(k); });
  const rows = [];
  let skipped = 0;
  const fold = () => { if (skipped) rows.push(h('div', { class: 'dl fold' }, '⋯ ' + t.n(skipped, '{n} line', '{n} lines'))); skipped = 0; };
  d.forEach((l, i) => {
    if (!near.has(i)) { skipped++; return; }
    fold();
    rows.push(h('div', { class: 'dl ' + (l[0] === '+' ? 'add' : l[0] === '-' ? 'del' : '') }, h('i', {}, l[0] === ' ' ? '' : l[0]), l[1]));
  });
  fold();
  return h('div', { class: 'diff' }, rows);
}

DRAWERS['agent-diff'] = (d) => {
  const turn = agentTurns().find((t) => t.changes && t.changes.run === d.run);
  if (!turn) return DRAWERS.missing();
  const files = turn.changes.files.filter((f) => !d.path || f.path === d.path);
  return {
    over: t('What the agent changed'),
    title: d.path ? d.path.replace(/^highlevel\//, '') : t.n(files.length, '{n} file', '{n} files'),
    body: [
      turn.user && para(h('span', { class: 'muted' }, t('Asked:'), ' '), turn.user.text),
      files.map((f) => h('section', { class: 'diff-file' },
        h('header', {}, h('strong', {}, f.path), tag({ added: t('added'), removed: t('removed'), changed: t('changed') }[f.status] || f.status, f.status === 'removed' ? 'delete' : f.status === 'added' ? 'ok' : '')),
        DiffView(f.before, f.after))),
    ],
    foot: !turn.undone && [
      d.path && turn.changes.files.length > 1 && button(t('Every file'), () => openPanel('agent-diff', { run: d.run })),
      button([Icon('Undo2'), t('Undo the run')], () => undoRun(d.run)),
    ],
  };
};

// ---------------------------------------------------------------- the dock

function DockHead() {
  const a = S.agent;
  const st = harnessState();
  const name = harness().name;
  const sub = !st ? (a.checking ? t('Looking for {agent}…', { agent: name }) : t('Not answering'))
    : !st.installed ? t('{agent} is not installed', { agent: name })
      : !st.signed_in ? t('{agent}, not signed in', { agent: name })
        : a.running ? t('Working on it…') : st.method ? t('{agent}, signed in {method}', { agent: name, method: t.sent(st.method) }) : name;
  return h('header', { class: 'dock-head' },
    h('div', { class: 'dock-title' }, h('i', { class: 'spark' + (a.running ? ' working' : '') }), h('div', {}, h('strong', {}, t('Agent')), h('span', {}, sub))),
    h('div', { class: 'dock-tools' },
      a.events.length > 0 && h('button', { class: 'icon-btn', title: t('New conversation'), 'aria-label': t('New conversation'), onclick: newConversation }, Icon('Plus')),
      h('button', { class: 'icon-btn', title: t('Close the agent (⌘J)'), 'aria-label': t('Close the agent'), onclick: closeDock }, Icon('PanelRightClose'))));
}

async function newConversation() {
  await api('POST', '/api/agent/reset');
  const a = S.agent;
  a.events = []; a.next = 0; a.running = false; a.partial = '';
  S.dock.files = []; S.dock.thumbs = {};
  redrawAgent();
  focusComposer();
}

/// Ideas to start from, for where the person is.
function agentIdeas() {
  const r = S.route || {};
  const ms = modelNames();
  if (r.section === 'models' && r.item && named('model', r.item)) {
    return [t('What is {model} for, and what uses it?', { model: r.item }), t('Who may delete {records}?', { records: many(r.item) }), t('Add a status to {model}: draft, active and archived', { model: r.item })];
  }
  if (!ms.length) return [t('Set up a small shop: products, customers and orders'), t('A blog: posts, comments and tags, with authors'), t('A CRM: companies, contacts and deals')];
  if (diagnostics().length) return [t('Fix the problems the check finds'), t('Explain the first problem')];
  if (r.section === 'api') return [t('Which endpoints may anyone call without signing in?'), t('Add a search to the {model} list', { model: lower(ms[0]) })];
  return [t('Explain what this app does'), t('What would apply change now?'), t('Add an optional phone number to {model}', { model: ms[0] })];
}

function DockBody() {
  const a = S.agent;
  const st = harnessState();
  const which = harness();
  if (!st) return [h('div', { class: 'dock-empty' }, para(a.checking ? t('Looking for {agent}…', { agent: which.name }) : t('The console is not answering.')))];
  if (!st.installed) {
    const workspace = S.hub && S.hub.mode === 'workspace';
    return [h('div', { class: 'connect' },
      h('h4', {}, t('Connect {agent}', { agent: which.name })),
      para(t('The agent is {agent}, run on this computer with Highlevel’s operations as its tools.', { agent: which.name }) + ' ' + which.about),
      workspace ? para(t('Install it from Setup, or in a terminal:')) : para(t('Install it in a terminal:')),
      h('pre', {}, which.install),
      para(t('If it is installed somewhere unusual, start Highlevel with {variable} set to its path.', { variable: code(which.variable) }), ' ', t('Another agent can be chosen in {settings}.', { settings: h('a', { href: hashFor('settings') }, t('Settings')) })),
      h('div', { class: 'actions' },
        workspace && button(t('Install it with Setup'), () => location.assign('/#/setup/tools'), 'primary'),
        button(a.checking ? t('Checking…') : t('Check again'), agentStatus, workspace ? '' : 'primary')))];
  }
  if (!st.signed_in) return [harnessKey() === 'opencode' ? OpenCodeSignIn(st) : harnessKey() === 'grok' ? GrokSignIn(st) : LoginCard()];
  const turns = agentTurns();
  if (!turns.length) {
    return [h('div', { class: 'dock-empty' },
      h('div', { class: 'hello' }, h('i', { class: 'spark big' }), h('h4', {}, t('What should change?')),
        para(t('Ask in plain words. The agent works with the same operations as this console, so every check and refusal applies to it, and you see each file it changes.'))),
      h('div', { class: 'ideas' }, agentIdeas().map((idea) => h('button', { class: 'idea', onclick: () => askAgent(idea) }, Icon('Sparkles'), h('span', {}, idea)))))];
  }
  return turns.map((t, i) => Turn(t, i === turns.length - 1));
}

function LoginCard() {
  const a = S.agent;
  const login = a.login || {};
  const text = login.text || '';
  const link = (text.match(/https:\/\/\S+/) || [])[0];
  return h('div', { class: 'connect' },
    h('h4', {}, t('Sign in to Claude')),
    para(t('The agent is the Claude Code installed on this computer. It signs in itself: Highlevel never sees or keeps the sign-in, or any key.')),
    h('div', { class: 'stack' },
      !login.running && button(t('Sign in with a Claude subscription'), async () => { const r = await api('POST', '/api/agent/login', { harness: 'claude' }); if (!r.ok) toast(r.text, 'bad'); await agentPoll(true); }, 'primary'),
      login.running && [
        para(t('Claude Code has opened the sign-in page in your browser. If it did not open, use this link:')),
        link && h('a', { class: 'login-link', href: link, target: '_blank', rel: 'noreferrer' }, link),
        h('div', { class: 'inline' },
          input(a.code || '', (v) => { a.code = v; }, { placeholder: t('Paste the code here, if the page gives you one') }),
          button(t('Continue'), async () => { const r = await api('POST', '/api/agent/login/answer', { text: a.code || '' }); if (!r.ok) toast(r.text, 'bad'); a.code = ''; })),
        button(t('Cancel'), async () => { await api('POST', '/api/agent/login/cancel'); await agentPoll(true); }),
      ],
      login.ok === false && para(t('The sign-in did not finish. Try again, or run {command} in a terminal.', { command: code('claude auth login') }))),
    h('h4', {}, t('Or use an API key')),
    para(t('Set {variable} in the terminal before starting Highlevel, and Claude Code uses it.', { variable: code('ANTHROPIC_API_KEY') }), ' ', a.status && a.status.api_key ? t('One is set, but Claude Code does not accept it as it is.') : t('None is set now.')),
    h('div', { class: 'actions' }, button(a.checking ? t('Checking…') : t('Check again'), agentStatus)));
}

/// OpenCode signs in to a provider of its own choosing, in a terminal: its
/// sign-in picks the provider and asks for a key, which a page cannot answer.
function OpenCodeSignIn(st) {
  const a = S.agent;
  return h('div', { class: 'connect' },
    h('h4', {}, t('Sign OpenCode in to a model provider')),
    para(t('OpenCode is installed ({version}) and has no provider yet. It signs in itself, in a terminal: Highlevel never sees or keeps the sign-in, or any key.', { version: st.version || t('its version unknown') })),
    h('pre', {}, 'opencode auth login'),
    para(t('Or set a provider’s key, such as {first} or {second}, in the terminal before starting Highlevel.', { first: code('ANTHROPIC_API_KEY'), second: code('OPENAI_API_KEY') })),
    h('div', { class: 'actions' }, button(a.checking ? t('Checking…') : t('Check again'), agentStatus, 'primary')));
}

/// Grok Build signs in in a terminal, where its sign-in waits for the browser to finish.
function GrokSignIn(st) {
  const a = S.agent;
  return h('div', { class: 'connect' },
    h('h4', {}, t('Sign in to Grok')),
    para(t('Grok Build is installed ({version}) and not signed in. It signs in itself, in a terminal: Highlevel never sees or keeps the sign-in, or any key.', { version: st.version || t('its version unknown') })),
    h('pre', {}, 'grok login'),
    para(t('Or set {variable} in the terminal before starting Highlevel, and Grok Build uses it.', { variable: code('XAI_API_KEY') })),
    h('div', { class: 'actions' }, button(a.checking ? t('Checking…') : t('Check again'), agentStatus, 'primary')));
}

/// What the console shows, as the agent is told it.
function agentContext() {
  const r = S.route || {};
  if (S.drawer && S.drawer.model && S.drawer.type !== 'agent-diff') return t('the {model} model', { model: S.drawer.model });
  if (S.drawer && S.drawer.job) return t('the job {name}', { name: S.drawer.job });
  if (S.drawer && S.drawer.action) return t('the action {name}', { name: S.drawer.action });
  if (S.drawer && S.drawer.notification) return t('the notification {name}', { name: S.drawer.notification });
  if (r.item && r.section === 'models') return t('the {model} model', { model: r.item });
  if (r.item && r.section === 'pages') return t('the page {name}', { name: r.item });
  if (r.item && r.section === 'api') return t('the endpoint {name}', { name: r.item });
  const sec = typeof currentSection === 'function' ? currentSection() : null;
  return sec && sec.id !== 'home' ? t('the {section} section', { section: sec.label }) : '';
}

function ContextChips() {
  const context = agentContext();
  if (!context || S.dock.without === context) return [];
  return [h('span', { class: 'context-chip', title: t('The agent is told what you are looking at') }, Icon('AtSign'), context,
    h('button', { class: 'x', title: t('Do not tell the agent'), 'aria-label': t('Do not tell the agent'), onclick: () => { S.dock.without = context; redrawAgent(); } }, Icon('X')))];
}

function AgentBar() {
  const a = S.agent;
  return a.running
    ? h('button', { class: 'send stop', title: t('Stop'), 'aria-label': t('Stop the agent'), onclick: () => api('POST', '/api/agent/stop') }, Icon('Square'))
    : h('button', { class: 'send', title: t('Send (Enter)'), 'aria-label': t('Send'), disabled: !agentReady(), onclick: sendToAgent }, Icon('ArrowUp'));
}

/// Entries a message can name with @.
function mentionables() {
  const out = [];
  for (const e of S.entries) {
    if (['model', 'job', 'action', 'notification', 'command'].includes(e.entry.kind) && e.entry.name) out.push({ name: e.entry.name, kind: e.entry.kind });
  }
  for (const p of ((S.state && S.state.ui && S.state.ui.pages) || [])) if (p && p.name) out.push({ name: p.name, kind: 'page' });
  return out;
}

function Mentions() {
  const m = S.dock.mention;
  if (!m || !m.list.length) return '';
  return h('div', { class: 'mentions', role: 'listbox' }, m.list.map((x, i) => h('button', {
    class: 'mention' + (i === m.at ? ' on' : ''), role: 'option', 'aria-selected': String(i === m.at),
    onmousedown: (e) => { e.preventDefault(); pickMention(x); },
  }, h('strong', {}, x.name), h('span', {}, x.kind))));
}

function findMention(box) {
  const before = box.value.slice(0, box.selectionStart);
  const found = before.match(/(^|\s)@([\w.]*)$/);
  if (!found) { S.dock.mention = null; return; }
  const q = found[2].toLowerCase();
  const list = mentionables().filter((x) => x.name.toLowerCase().includes(q)).slice(0, 8);
  S.dock.mention = { q, list, at: 0, from: before.length - found[2].length - 1 };
}

function pickMention(x) {
  const box = document.querySelector('.agent-input');
  const m = S.dock.mention;
  if (!box || !m) return;
  const after = box.value.slice(box.selectionStart);
  box.value = box.value.slice(0, m.from) + '@' + x.name + ' ' + after;
  S.agent.input = box.value;
  const at = m.from + x.name.length + 2;
  box.setSelectionRange(at, at);
  S.dock.mention = null;
  drawMentions();
  box.focus();
}

function drawMentions() {
  const slot = document.querySelector('.mention-slot');
  if (slot) slot.replaceChildren(Mentions());
}

function growBox(box) {
  box.style.height = 'auto';
  box.style.height = Math.min(220, box.scrollHeight) + 'px';
}

function Composer() {
  const a = S.agent;
  const ready = agentReady();
  const box = h('textarea', {
    class: 'agent-input', rows: '1', disabled: !ready, 'aria-label': t('Ask the agent'),
    placeholder: !ready ? t('Connect {agent} to ask the agent', { agent: harness().name }) : t('Ask for a change, or ask a question…'),
    oninput: (e) => { a.input = e.target.value; growBox(e.target); findMention(e.target); drawMentions(); },
    onkeydown: (e) => {
      const m = S.dock.mention;
      if (m && m.list.length) {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); m.at = (m.at + (e.key === 'ArrowDown' ? 1 : m.list.length - 1)) % m.list.length; drawMentions(); return; }
        if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); pickMention(m.list[m.at]); return; }
        if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); S.dock.mention = null; drawMentions(); return; }
      }
      if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); sendToAgent(); }
      if (e.key === 'Escape') e.target.blur();
    },
    onblur: () => { setTimeout(() => { S.dock.mention = null; drawMentions(); }, 120); },
    // A picture pasted, or a file copied, is attached.
    onpaste: (e) => { const files = e.clipboardData && e.clipboardData.files; if (files && files.length) { e.preventDefault(); attachFiles(files); } },
  }, a.input);
  requestAnimationFrame(() => growBox(box));
  const rules = attachRules();
  const picker = h('input', { type: 'file', multiple: true, hidden: true, class: 'attach-input', accept: rules ? rules.kinds.flatMap((k) => k.endings.map((e) => '.' + e)).join(',') : '',
    onchange: (e) => { attachFiles(e.target.files); e.target.value = ''; } });
  return h('footer', { class: 'dock-foot', 'data-ready': String(ready) },
    h('div', { class: 'mention-slot' }),
    h('div', { class: 'composer' + (ready ? '' : ' off') },
      h('div', { class: 'composer-context' }, ContextChips()),
      h('div', { class: 'attach-slot' }, AttachChips()),
      box,
      h('div', { class: 'composer-row' },
        h('span', { class: 'composer-tools' },
          picker,
          h('button', { class: 'icon-btn attach-btn', type: 'button', disabled: !ready || !rules, title: attachTitle(), 'aria-label': t('Attach files'), onclick: () => picker.click() }, Icon('Paperclip')),
          h('span', { class: 'hint' }, t('{key} to send', { key: h('kbd', {}, '↵') }), t('{key} to name a model', { key: h('kbd', {}, '@') }))),
        h('span', { class: 'agent-bar' }, AgentBar()))));
}

// ---------------------------------------------------------------- files for the agent

/// The kinds of file the agent reads and the most each may weigh, as the console says.
const attachRules = () => (S.agent.status && S.agent.status.attach) || null;

function sizeWords(bytes) {
  if (bytes < 1024) return t.n(bytes, '{n} byte', '{n} bytes');
  if (bytes < 1024 * 1024) return t('{size} KB', { size: Math.ceil(bytes / 1024) });
  const tenths = Math.ceil((bytes * 10) / (1024 * 1024));
  return t('{size} MB', { size: tenths % 10 ? (tenths / 10).toFixed(1) : String(tenths / 10) });
}

function attachTitle(bare) {
  const rules = attachRules();
  if (!rules) return t('Attach files');
  const what = t('{kinds}. Up to {files} with a message.', { kinds: t.join(rules.kinds.map((k) => t('{kind} up to {size}', { kind: t.sent(k.label).toLowerCase().replace(/^pdfs$/, 'PDFs'), size: sizeWords(k.most) }))), files: rules.files });
  return bare ? what : t('Attach files: {what}', { what });
}

/// Why a file cannot go with a message, before it is sent: the console checks it again, and what it holds.
function cannotAttach(file, rules) {
  const ending = (file.name.match(/\.([^.\/]+)$/) || [])[1];
  const kind = ending && rules.kinds.find((k) => k.endings.includes(ending.toLowerCase()));
  if (!kind) return t('{file} is not a kind of file the agent reads. It reads images (PNG, JPEG, GIF, WebP), PDFs, and text and code.', { file: file.name });
  if (!file.size) return t('{file} is empty.', { file: file.name });
  if (file.size > kind.most) return t('{file} is {size}; {kinds} go up to {most}.', { file: file.name, size: sizeWords(file.size), kinds: t.sent(kind.plural), most: sizeWords(kind.most) });
  return null;
}

async function attachFiles(list) {
  const rules = attachRules();
  if (!rules || !agentReady()) return;
  for (const file of [...list]) {
    const refused = cannotAttach(file, rules);
    if (refused) { toast(refused, 'bad'); continue; }
    if (S.dock.files.length >= rules.files) { toast(t.n(rules.files, 'A message carries up to {n} file.', 'A message carries up to {n} files.'), 'bad'); break; }
    const item = { key: Math.random().toString(36).slice(2), name: file.name, size: file.size, state: 'sending', id: null, thumb: null,
      image: /\.(png|jpe?g|gif|webp)$/i.test(file.name), kind: /\.pdf$/i.test(file.name) ? 'pdf' : null };
    S.dock.files.push(item);
    if (item.image) {
      const reader = new FileReader();
      reader.onload = () => { item.thumb = reader.result; drawAttachments(); };
      reader.readAsDataURL(file);
    }
    drawAttachments();
    let sent;
    try {
      const response = await fetch((S.base || '') + '/api/agent/attach?name=' + encodeURIComponent(file.name), { method: 'POST', headers: { 'X-Highlevel-Token': TOKEN, 'Content-Type': 'application/octet-stream' }, body: file });
      sent = await response.json();
    } catch (e) { sent = { ok: false, text: t('The console did not answer.') }; }
    if (!S.dock.files.includes(item)) continue;
    if (sent.ok) { item.id = sent.file.id; item.kind = sent.file.kind; item.state = 'ready'; }
    else { S.dock.files = S.dock.files.filter((f) => f !== item); toast(sent.text || sent.error || t('{file} could not be attached.', { file: file.name }), 'bad'); }
    drawAttachments();
  }
}

function FileMark(f, thumb) {
  return thumb ? h('img', { class: 'attach-thumb', src: thumb, alt: '' }) : Icon(f.kind === 'image' || f.image ? 'Image' : f.kind === 'pdf' ? 'FileText' : 'FileCode');
}

function AttachChips() {
  return S.dock.files.map((f) => h('span', { class: 'attach-chip ' + f.state, title: f.name + ' · ' + sizeWords(f.size) + (f.state === 'sending' ? ' · ' + t('attaching…') : '') },
    f.state === 'sending' ? Icon('LoaderCircle', 'spin') : FileMark(f, f.thumb),
    h('span', { class: 'attach-name' }, f.name), h('span', { class: 'attach-size' }, sizeWords(f.size)),
    h('button', { class: 'x', type: 'button', title: t('Take it off'), 'aria-label': t('Take {file} off', { file: f.name }), onclick: () => { S.dock.files = S.dock.files.filter((x) => x !== f); drawAttachments(); } }, Icon('X'))));
}

function drawAttachments() {
  const slot = document.querySelector('.attach-slot');
  if (slot) slot.replaceChildren(...AttachChips());
}

/// The files that went with a message, in the conversation.
function SentFiles(files) {
  return h('div', { class: 'sent-files' }, files.map((f) => h('span', { class: 'attach-chip ready', title: f.name + ' · ' + sizeWords(f.size) },
    FileMark(f, S.dock.thumbs[f.id]), h('span', { class: 'attach-name' }, f.name), h('span', { class: 'attach-size' }, sizeWords(f.size)))));
}

/// Files dropped on the dock are attached.
function dropOnDock(el) {
  let depth = 0;
  const carries = (e) => e.dataTransfer && [...e.dataTransfer.types].includes('Files');
  el.addEventListener('dragenter', (e) => { if (!carries(e)) return; e.preventDefault(); depth++; el.classList.add('dropping'); });
  el.addEventListener('dragover', (e) => { if (carries(e)) e.preventDefault(); });
  el.addEventListener('dragleave', () => { depth = Math.max(0, depth - 1); if (!depth) el.classList.remove('dropping'); });
  el.addEventListener('drop', (e) => { if (!carries(e)) return; e.preventDefault(); depth = 0; el.classList.remove('dropping'); attachFiles(e.dataTransfer.files); });
}

/// Ask the agent from anywhere in the console: the dock opens and it starts.
function askAgent(prompt) {
  openDock(false);
  S.agent.input = prompt;
  const box = document.querySelector('.agent-input');
  if (box) box.value = prompt;
  return sendToAgent();
}

async function sendToAgent() {
  const a = S.agent;
  const prompt = a.input.trim();
  if (!prompt || a.running) return;
  if (!agentReady()) { openDock(true); return; }
  const context = agentContext();
  if (S.dock.files.some((f) => f.state === 'sending')) { toast(t('The files are still being attached. Send once they are.'), 'bad'); return; }
  const files = S.dock.files.filter((f) => f.state === 'ready');
  const sent = await api('POST', '/api/agent/send', { prompt, context: S.dock.without === context ? '' : context, harness: harnessKey(), attachments: files.map((f) => f.id) });
  if (!sent.ok) { toast(sent.text || t('The agent could not be started.'), 'bad'); return; }
  for (const f of files) if (f.thumb) S.dock.thumbs[f.id] = f.thumb;
  S.dock.files = [];
  drawAttachments();
  a.input = '';
  a.running = true;
  S.dock.without = null;
  const box = document.querySelector('.agent-input');
  if (box) { box.value = ''; growBox(box); }
  await agentPoll(true);
  const log = document.querySelector('.dock-body');
  if (log) log.scrollTop = log.scrollHeight;
}

/// Fetch what the agent has done since last asked, and draw it without
/// disturbing what is being typed.
async function agentPoll(force) {
  const a = S.agent;
  if (!S.state || (!S.state.project && !force)) return;
  if (!force && !dockOpen() && !a.running) return;
  // Polls overlap (a send polls at once, beside the timer): a reply from
  // before another poll moved on is dropped, or its events would show twice.
  const from = a.next;
  let got;
  try { got = await api('GET', '/api/agent/events?after=' + from); } catch (e) { return; }
  if (!got || got.next === undefined || from !== a.next) return;
  if (got.next < a.next) { a.events = []; a.next = 0; return; }
  const was = { running: a.running, login: JSON.stringify(a.login), partial: a.partial };
  a.events.push(...got.events);
  a.next = got.next;
  a.running = got.running;
  a.partial = got.partial || '';
  a.login = got.login;
  const signedIn = was.login !== JSON.stringify(a.login) && got.login.ok === true;
  if (signedIn) { await agentStatus(); return; }
  if (got.events.length || was.running !== a.running || was.partial !== a.partial || was.login !== JSON.stringify(a.login)) redrawAgent();
  if (was.running && !a.running) {
    const last = agentTurns().pop();
    Sound.play(last && last.done && !last.done.ok ? 'error' : 'done');
    // The run changed the entries: read them again.
    try { await reload(); } catch (e) { /* the next poll reads them */ }
    render();
    if (!typing()) redrawDrawer();
  } else if (was.running !== a.running) {
    render();
  }
}

setInterval(agentPoll, 700);

/// The dock: the agent's head, the conversation and the composer.
function Dock() {
  const el = h('aside', { class: 'dock', 'aria-label': t('Agent') },
    h('div', { class: 'dock-resize', title: t('Drag to resize'), onpointerdown: resizeDock }),
    DockHead(),
    h('div', { class: 'dock-body', 'aria-live': 'polite' }, DockBody()),
    Composer(),
    h('div', { class: 'drop-veil', 'aria-hidden': 'true' }, Icon('Paperclip'), h('strong', {}, t('Drop to attach')), h('span', {}, attachTitle(true))));
  dropOnDock(el);
  requestAnimationFrame(() => { const log = el.querySelector('.dock-body'); if (log) log.scrollTop = log.scrollHeight; });
  return el;
}

function resizeDock(e) {
  e.preventDefault();
  const startX = e.clientX;
  const startW = S.dock.width;
  const move = (ev) => {
    S.dock.width = Math.min(640, Math.max(320, startW + (startX - ev.clientX)));
    root.style.setProperty('--dock-w', S.dock.width + 'px');
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    localStorage.setItem('highlevel-dock-width', String(S.dock.width));
    document.body.classList.remove('resizing');
  };
  document.body.classList.add('resizing');
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
}
