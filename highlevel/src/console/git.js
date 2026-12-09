// Git: the repository the app is in, from the console.
//
// What has changed since the last commit, file by file with its diff; a
// commit of the files chosen; the branch's history, each commit with what it
// changed, a revert, and an undo for the latest one not pushed; the
// branches; and push, pull and fetch. It is git itself that does each, in
// the app's folder, so a terminal sees the same repository. Nothing here
// force-pushes, resets hard or rebases, and git never asks for a password
// here: what it would ask for, it says to do once in a terminal.

const GIT_STATES = {
  modified: ['M', t('Modified')],
  added: ['A', t('Added')],
  untracked: ['U', t('New')],
  deleted: ['D', t('Deleted')],
  renamed: ['R', t('Renamed')],
  copied: ['C', t('Copied')],
  typechange: ['T', t('Type changed')],
  conflicted: ['!', t('Conflict')],
};

/// The section's state, a project's own: another project starts afresh.
function gitState() {
  if (!S.git || S.git.folder !== (S.folder || '')) {
    S.git = {
      folder: S.folder || '',
      status: null,
      at: 0,
      asking: false,
      again: false,
      drawn: '',
      // The files left out of the next commit; every other file changed is in it.
      left: new Set(),
      summary: '',
      description: '',
      diffs: {},
      log: null,
      commits: {},
      open: {},
      busy: null,
      menu: false,
      filter: '',
      identity: { name: '', email: '', global: false },
      remote: '',
      branchName: null,
      shownWas: '',
    };
  }
  return S.git;
}

const gitOn = () => S.state && S.route.section === 'git';
const gitDraw = () => { if (gitOn()) render(); };
const gitTab = () => (S.route.item === 'history' ? 'history' : 'changes');

// ---------------------------------------------------------------- asking

/// How the repository stands. The page is drawn again only if that changed.
async function gitLoad(force) {
  const g = gitState();
  // Asked while an earlier ask is on its way: that one may be from before what was just done.
  if (g.asking) { if (force) g.again = true; return; }
  g.asking = true;
  let st;
  try { st = await api('GET', '/api/git'); } catch (e) { st = null; }
  g.asking = false;
  if (gitState() !== g) return;
  if (g.again) { g.again = false; return gitLoad(true); }
  if (!st) return;
  g.at = Date.now();
  const sig = JSON.stringify(st);
  if (sig === g.drawn && !force) return;
  const was = g.status;
  g.status = st;
  g.drawn = sig;
  // What changed in the files: their diffs are asked for again.
  if (!was || JSON.stringify(was.files) !== JSON.stringify(st.files) || (was.head && was.head.hash) !== (st.head && st.head.hash)) g.diffs = {};
  if ((was && was.head && was.head.hash) !== (st.head && st.head.hash) || (was && was.branch) !== st.branch || (was && was.ahead) !== st.ahead) {
    // Whether each commit is pushed, and which is the latest, may have changed.
    g.log = null;
    g.commits = {};
  }
  const paths = new Set((st.files || []).map((f) => f.path));
  for (const p of [...g.left]) if (!paths.has(p)) g.left.delete(p);
  if (S.state) render();
}

async function gitDiff(path) {
  const g = gitState();
  g.diffs[path] = { asking: true };
  let got;
  try { got = await api('GET', '/api/git/diff?path=' + encodeURIComponent(path)); } catch (e) { got = { ok: false, text: t('The console did not answer.') }; }
  if (gitState() !== g) return;
  g.diffs[path] = got;
  gitDraw();
}

async function gitLog(more) {
  const g = gitState();
  const was = more && g.log ? g.log.commits : [];
  g.log = { ...(g.log || {}), asking: true, commits: was };
  let got;
  try { got = await api('GET', '/api/git/log?skip=' + was.length); } catch (e) { got = { ok: false, text: t('The console did not answer.') }; }
  if (gitState() !== g) return;
  g.log = got.ok ? { commits: was.concat(got.commits), more: got.more, remote: got.remote } : { commits: was, problem: got.text };
  gitDraw();
}

async function gitCommitShown(hash) {
  const g = gitState();
  g.commits[hash] = { asking: true };
  let got;
  try { got = await api('GET', '/api/git/commit?hash=' + encodeURIComponent(hash)); } catch (e) { got = { ok: false, text: t('The console did not answer.') }; }
  if (gitState() !== g) return;
  g.commits[hash] = got;
  gitDraw();
}

function gitTick() {
  const g = S.git;
  if (!g || !S.state || g.folder !== (S.folder || '') || document.hidden) return;
  // On the page, often; elsewhere, now and then, for the count beside it.
  const every = gitOn() ? 4000 : 30000;
  if (!g.busy && Date.now() - g.at > every) gitLoad();
}

setInterval(gitTick, 1000);
window.addEventListener('focus', () => { if (S.git && S.git.status) gitLoad(); });

// ---------------------------------------------------------------- doing

/// One of the things git does here: what it says, then the repository again.
async function gitAct(action, body, words) {
  const g = gitState();
  if (g.busy) return null;
  g.busy = action;
  gitDraw();
  let r;
  try { r = await api('POST', '/api/git/' + action, body || {}); } catch (e) { r = { ok: false, text: t('The console did not answer.') }; }
  if (gitState() !== g) return r;
  g.busy = null;
  if (r.ok) {
    Sound.play(words && words.sound ? words.sound : 'done');
    toast(r.text.replace(/`/g, ''));
  } else {
    Sound.play('error');
    toast(r.text.replace(/`/g, ''), 'bad');
  }
  await gitLoad(true);
  if (S.deploy && S.deploy.local) deployLoad();
  return r;
}

/// The file open: the one the address names while it is changed, else the first.
function gitOpenFile(st) {
  const files = (st && st.files) || [];
  return files.find((f) => f.path === S.route.tab) || files[0] || null;
}

/// The files in the next commit: every one changed, but those left out.
const gitChosen = () => ((S.git.status && S.git.status.files) || []).filter((f) => !S.git.left.has(f.path));

async function gitCommit() {
  const g = gitState();
  const st = g.status;
  const files = gitChosen();
  if (!g.summary.trim()) { toast(t('Say what the commit does first, in a line.'), 'bad'); document.getElementById('git-summary')?.focus(); return; }
  if (!files.length) { toast(t('Choose a file to commit first.'), 'bad'); return; }
  const all = files.length === (st.files || []).length && st.total === (st.files || []).length;
  const r = await gitAct('commit', { summary: g.summary, description: g.description, all, paths: all ? [] : files.map((f) => f.path) });
  if (r && r.ok) {
    // What was left out stays out of the next one too, until it is chosen.
    g.summary = '';
    g.description = '';
    if (gitTab() === 'changes' && S.route.tab) navigate('git');
    else gitDraw();
  }
}

async function gitPush() {
  const st = gitState().status || {};
  if (!st.upstream && !(st.remotes || []).includes('origin')) { navigate('git'); toast(t('Add the repository’s origin first.'), 'bad'); return; }
  await gitAct('push');
}

const gitPull = () => gitAct('pull');
const gitFetch = () => gitAct('fetch', {}, { sound: 'click' });

async function gitDiscard(files) {
  const many = files.length > 1;
  const fresh = files.filter((f) => f.state === 'untracked' || f.state === 'added');
  const yes = await ask(many ? t.n(files.length, 'Put back {n} file?', 'Put back {n} files?') : t('Put back {name}?', { name: gitName(files[0].path) }), {
    yes: t.n(files.length, 'Put it back', 'Put them back'),
    detail: (fresh.length === files.length
      ? t.n(files.length, 'It is new, so it is deleted.', 'They are new, so they are deleted.')
      : fresh.length ? t('Each is made as the last commit has it, and the new ones are deleted.') : t.n(files.length, 'It is made as the last commit has it.', 'Each is made as the last commit has it.')) + ' ' + t('What was changed is lost: git cannot bring it back.'),
  });
  if (!yes) return;
  await gitAct('discard', { paths: files.map((f) => f.path) }, { sound: 'click' });
}

async function gitRevert(c) {
  const yes = await ask(t('Revert “{subject}”?', { subject: c.subject }), {
    yes: t('Revert it'), danger: false,
    detail: t('A new commit is made that undoes what {commit} changed. {commit} stays in the history, so it is safe on a branch others have. Push to send it.', { commit: c.short }),
  });
  if (!yes) return;
  const r = await gitAct('revert', { hash: c.hash });
  if (r && r.ok) { gitState().log = null; navigate('git', 'history'); }
}

async function gitUndo(c) {
  const yes = await ask(t('Undo “{subject}”?', { subject: c.subject }), {
    yes: t('Undo it'), danger: false,
    detail: t('It is not pushed yet, so it is taken out of the history, and what it changed is back in Changes, as it was before it. Nothing is lost.'),
  });
  if (!yes) return;
  const g = gitState();
  // Its words, to commit it again: what was shown of it is forgotten once it is undone.
  const body = c.body || '';
  const r = await gitAct('undo', { hash: c.hash }, { sound: 'click' });
  if (r && r.ok) {
    if (!g.summary) { g.summary = c.subject; g.description = body; }
    navigate('git');
  }
}

async function gitSwitch(name) {
  const g = gitState();
  g.menu = false;
  const r = await gitAct('switch', { name }, { sound: 'click' });
  if (r && r.ok) { g.log = null; g.commits = {}; }
}

async function gitBranch() {
  const g = gitState();
  const name = (g.branchName || '').trim();
  if (!name) return;
  const r = await gitAct('branch', { name }, { sound: 'click' });
  if (r && r.ok) { g.branchName = null; g.menu = false; g.log = null; gitDraw(); }
}

// ---------------------------------------------------------------- words

const gitCoded = (text) => String(text || '').split(/(`[^`]+`)/).map((part) => (/^`[^`]+`$/.test(part) ? code(part.slice(1, -1)) : part));
const gitName = (path) => String(path).split('/').pop();
const gitDir = (path) => { const p = String(path).split('/'); p.pop(); return p.length ? p.join('/') + '/' : ''; };

/// Where a commit is on the web, for a repository on GitHub, GitLab or Bitbucket.
function gitCommitUrl(st, hash) {
  if (!st || !st.web) return null;
  return st.web + (st.provider === 'gitlab' ? '/-/commit/' : st.provider === 'bitbucket' ? '/commits/' : '/commit/') + hash;
}

const GitMark = (state) => {
  const [letter, words] = GIT_STATES[state] || ['?', state];
  return h('span', { class: 'git-mark s-' + state, title: words, 'aria-label': words }, letter);
};

/// The branch and how it stands against what it follows.
function gitWhere(st) {
  const parts = [];
  if (st.branch) parts.push(code(st.branch));
  else if (st.detached) parts.push(t('No branch: {commit} is checked out', { commit: code(st.detached) }));
  if (!st.head) parts.push(' · ', t('no commit yet'));
  else if (st.upstream) {
    parts[0] = t('{branch} follows {upstream}', { branch: parts[0], upstream: code(st.upstream) });
    parts.push(' · ');
    if (st.ahead && st.behind) parts.push(t.n(st.ahead, '{n} commit to push, {behind} to pull', '{n} commits to push, {behind} to pull', { behind: st.behind }));
    else if (st.ahead) parts.push(t.n(st.ahead, '{n} commit to push', '{n} commits to push'));
    else if (st.behind) parts.push(t.n(st.behind, '{n} commit to pull', '{n} commits to pull'));
    else parts.push(t('up to date'));
  } else if ((st.remotes || []).includes('origin')) parts.push(' · ', t('not on {remote} yet', { remote: code('origin') }));
  else if (st.branch) parts.push(' · ', t('no remote yet'));
  if (st.fetched && (st.remotes || []).length) parts.push(h('span', { class: 'muted' }, ' · ', t('fetched {when}', { when: ago(st.fetched) })));
  return parts;
}

// ---------------------------------------------------------------- the rail

function GitRail() {
  const g = gitState();
  const st = g.status;
  if (!st || !st.repo) return null;
  const files = st.files || [];
  const tab = gitTab();
  return h('nav', { class: 'rail git-rail' },
    GitBranchPicker(st),
    h('div', { class: 'git-tabs', role: 'tablist' },
      h('a', { class: 'git-tab' + (tab === 'changes' ? ' on' : ''), href: hashFor('git'), role: 'tab', 'aria-selected': String(tab === 'changes') }, t('Changes'), files.length > 0 && h('span', { class: 'git-n' }, st.total)),
      h('a', { class: 'git-tab' + (tab === 'history' ? ' on' : ''), href: hashFor('git', 'history'), role: 'tab', 'aria-selected': String(tab === 'history') }, t('History'))),
    tab === 'changes' ? GitChanges(st) : GitHistoryList(st));
}

function GitBranchPicker(st) {
  const g = S.git;
  const filter = g.filter.trim().toLowerCase();
  const local = (st.branches || []).filter((b) => !filter || b.name.toLowerCase().includes(filter));
  const others = (st.remote_branches || []).filter((b) => !filter || b.toLowerCase().includes(filter));
  const stuck = !!st.under_way || !!g.busy;
  return h('div', { class: 'git-branch-wrap' },
    h('button', { class: 'git-branch-btn', 'aria-haspopup': 'menu', 'aria-expanded': String(g.menu), disabled: stuck && !g.menu, onclick: () => { g.menu = !g.menu; g.filter = ''; g.branchName = null; gitDraw(); } },
      Icon('GitBranch'),
      h('span', { class: 'git-branch-words' }, h('span', { class: 'muted' }, t('Branch')), h('strong', {}, st.branch || (st.detached ? t('No branch') : '—'))),
      Icon('ChevronsUpDown')),
    g.menu && h('div', { class: 'menu git-branch-menu', role: 'menu' },
      g.branchName !== null
        ? h('form', { class: 'git-new-branch', onsubmit: (e) => { e.preventDefault(); gitBranch(); } },
          h('div', { class: 'menu-head' }, t('A new branch'), h('span', { class: 'muted' }, st.branch ? t('from {branch}', { branch: st.branch }) : t('from here'))),
          input(g.branchName, (v) => { g.branchName = v; }, { id: 'git-branch-name', placeholder: 'feature/orders', 'aria-label': t('The new branch’s name') }),
          h('p', { class: 'muted' }, t('What has changed here comes along to it, not committed.')),
          h('div', { class: 'git-new-branch-acts' }, button(t('Back'), () => { g.branchName = null; gitDraw(); }, 'small'), h('button', { type: 'submit', class: 'btn small primary', disabled: !!g.busy }, t('Make it and switch'))))
        : [
          (st.branches || []).length > 6 && h('input', { class: 'git-branch-filter', type: 'text', placeholder: t('Find a branch'), value: g.filter, 'aria-label': t('Find a branch'), oninput: (e) => { g.filter = e.target.value; gitDraw(); setTimeout(() => { const el = document.querySelector('.git-branch-filter'); if (el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); } }); } }),
          h('div', { class: 'menu-head' }, t('Branches'), h('span', { class: 'muted' }, String((st.branches || []).length))),
          local.map((b) => h('button', { class: 'menu-item' + (b.current ? ' on' : ''), role: 'menuitem', 'data-branch': b.name, onclick: () => (b.current ? (g.menu = false, gitDraw()) : gitSwitch(b.name)) },
            Icon(b.current ? 'Check' : 'GitBranch'),
            h('span', { class: 'menu-words' }, h('strong', {}, b.name), h('span', {}, [b.subject, b.at && ago(b.at)].filter(Boolean).join(' · '))),
            (b.ahead > 0 || b.behind > 0) && h('span', { class: 'git-ab' }, b.ahead > 0 && ['↑', b.ahead], b.behind > 0 && [' ↓', b.behind]))),
          others.length > 0 && [h('div', { class: 'menu-head' }, t('On origin'), h('span', { class: 'muted' }, t('not here yet'))),
            others.map((name) => h('button', { class: 'menu-item', role: 'menuitem', 'data-branch': name, onclick: () => gitSwitch(name) }, Icon('Cloud'), h('span', {}, name)))],
          h('div', { class: 'menu-sep' }),
          st.head ? h('button', { class: 'menu-item', role: 'menuitem', onclick: () => { g.branchName = ''; gitDraw(); setTimeout(() => document.getElementById('git-branch-name')?.focus()); } }, Icon('Plus'), t('New branch…'))
            : h('p', { class: 'menu-note' }, t('Commit first: a branch starts from a commit.')),
        ]));
}

function GitChanges(st) {
  const g = S.git;
  const files = st.files || [];
  const chosen = gitChosen();
  const open = gitOpenFile(st);
  const on = open && open.path;
  const every = chosen.length === files.length;
  const some = chosen.length > 0 && !every;
  const toggleAll = () => { if (every) for (const f of files) g.left.add(f.path); else g.left.clear(); gitDraw(); };
  return [
    files.length > 0 && h('div', { class: 'git-list-head' },
      h('label', { class: 'git-check', title: every ? t('Leave every file out') : t('Put every file in') },
        h('input', { type: 'checkbox', checked: every, onchange: toggleAll, 'aria-label': t('Every file'), 'data-some': some ? '1' : null })),
      h('span', { class: 'grow' }, t.n(st.total, '{n} file changed', '{n} files changed')),
      button(Icon('Undo2'), () => gitDiscard(chosen), 'small icon-only ghost git-discard-all', { title: t('Put back the files chosen'), 'aria-label': t('Put back the files chosen'), disabled: !chosen.length || !!g.busy })),
    h('div', { class: 'git-files', role: 'list' },
      files.length === 0
        ? h('div', { class: 'git-clean' }, Icon('CircleCheck'), h('p', {}, t('Nothing changed')), h('span', { class: 'muted' }, t('since the last commit.')))
        : files.map((f) => h('div', { class: 'git-file' + (f.path === on ? ' on' : '') + (g.left.has(f.path) ? ' left' : ''), role: 'listitem', 'data-path': f.path },
          h('label', { class: 'git-check' }, h('input', { type: 'checkbox', checked: !g.left.has(f.path), 'aria-label': t('Commit {file}', { file: f.path }), onchange: (e) => { if (e.target.checked) g.left.delete(f.path); else g.left.add(f.path); gitDraw(); } })),
          h('a', { class: 'git-file-name', href: hashFor('git', 'changes', f.path), title: f.old ? f.old + ' → ' + f.path : f.path },
            h('span', { class: 'git-base' }, gitName(f.path)), h('span', { class: 'git-dir' }, gitDir(f.path).replace(/\/$/, ''))),
          f.state !== 'conflicted' && h('button', { class: 'git-file-undo', title: t('Put it back'), 'aria-label': t('Put back {file}', { file: f.path }), onclick: () => gitDiscard([f]), disabled: !!g.busy }, Icon('Undo2')),
          GitMark(f.state))),
      st.total > files.length && h('p', { class: 'rail-note muted' }, t.n(st.total - files.length, '{n} more, not listed.', '{n} more, not listed.'))),
    files.length > 0 && GitCommitBox(st, chosen),
  ];
}

function GitCommitBox(st, chosen) {
  const g = S.git;
  const id = st.identity || {};
  if (!id.name || !id.email) return GitIdentity(st);
  const blocked = st.under_way;
  const ready = () => g.summary.trim() && chosen.length && !g.busy && !blocked;
  const sync = () => { const b = document.querySelector('.git-commit-go'); if (b) b.disabled = !ready(); };
  const keys = (e) => { if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') { e.preventDefault(); gitCommit(); } };
  return h('form', { class: 'git-commit', onsubmit: (e) => { e.preventDefault(); gitCommit(); } },
    h('input', { id: 'git-summary', class: 'git-summary', type: 'text', value: g.summary, placeholder: t('Summary (required)'), maxlength: '300', 'aria-label': t('Summary'), autocomplete: 'off', oninput: (e) => { g.summary = e.target.value; sync(); }, onkeydown: keys }),
    h('textarea', { id: 'git-description', class: 'git-description', rows: '3', placeholder: t('Description'), 'aria-label': t('Description'), oninput: (e) => { g.description = e.target.value; }, onkeydown: keys }, g.description),
    h('button', { type: 'submit', class: 'btn primary git-commit-go', disabled: !ready() },
      g.busy === 'commit' ? [Icon('LoaderCircle', 'spin'), t('Committing…')] : [Icon('GitCommitHorizontal'), h('span', {}, chosen.length === (st.files || []).length ? t('Commit to {branch}', { branch: h('strong', {}, st.branch || 'HEAD') }) : t.n(chosen.length, 'Commit {n} file to {branch}', 'Commit {n} files to {branch}', { branch: h('strong', {}, st.branch || 'HEAD') }))]),
    h('p', { class: 'git-commit-who muted' }, t('As {name}', { name: id.name }), ' · ', h('kbd', {}, navigator.platform.includes('Mac') ? '⌘' : 'Ctrl'), h('kbd', {}, '↵')));
}

/// Who commits: git asks for a name and an email before the first commit.
function GitIdentity() {
  const g = S.git;
  const f = g.identity;
  const save = async () => {
    const r = await gitAct('identity', { name: f.name, email: f.email, global: f.global });
    if (r && r.ok) gitDraw();
  };
  return h('form', { class: 'git-commit git-identity', onsubmit: (e) => { e.preventDefault(); save(); } },
    h('strong', {}, t('Who commits?')),
    h('p', { class: 'muted' }, t('Git signs each commit with a name and an email. Those who read the history see them.')),
    input(f.name, (v) => { f.name = v; }, { id: 'git-name', placeholder: t('Your name'), 'aria-label': t('Name') }),
    input(f.email, (v) => { f.email = v; }, { id: 'git-email', placeholder: 'you@example.com', inputmode: 'email', 'aria-label': t('Email') }),
    check(t('For every repository on this computer'), f.global, (v) => { f.global = v; }),
    h('button', { type: 'submit', class: 'btn primary', disabled: !!g.busy }, t('Save')));
}

function GitHistoryList(st) {
  const g = S.git;
  if (!st.head) return h('div', { class: 'git-files' }, h('div', { class: 'git-clean' }, Icon('GitCommitHorizontal'), h('p', {}, t('No commit yet')), h('span', { class: 'muted' }, t('The first one starts the history.'))));
  if (!g.log) { gitLog(); return h('div', { class: 'git-files' }, h('p', { class: 'rail-note muted' }, t('Reading the history…'))); }
  const list = g.log.commits || [];
  const on = S.route.tab || (list[0] && list[0].hash);
  return h('div', { class: 'git-files git-commits', role: 'list' },
    g.log.problem && h('p', { class: 'rail-note bad' }, g.log.problem),
    list.map((c) => h('a', { class: 'git-commit-row' + (c.hash === on ? ' on' : ''), href: hashFor('git', 'history', c.hash), role: 'listitem', 'data-hash': c.short },
      h('span', { class: 'git-commit-subject' }, c.subject || t('(no message)')),
      h('span', { class: 'git-commit-meta' },
        g.log.remote && !c.pushed && h('span', { class: 'git-unpushed', title: t('Not pushed yet') }, Icon('ArrowUp')),
        h('code', {}, c.short), ' · ', c.author, ' · ', h('span', { title: new Date(c.at * 1000).toLocaleString(I18N.locale) }, ago(c.at))))),
    g.log.more && button(g.log.asking ? t('Reading…') : t('Older commits'), () => gitLog(true), 'small ghost git-more', { disabled: g.log.asking }));
}

// ---------------------------------------------------------------- the page

function GitMain() {
  const g = gitState();
  if (!g.status && !g.asking) gitLoad();
  const st = g.status;
  let body;
  if (!st) body = h('section', { class: 'card deploy-skeleton', 'aria-busy': 'true' }, h('div', { class: 'deploy-skel-row' }, h('i'), h('span'), h('span')), h('p', { class: 'muted' }, t('Reading the repository…')));
  else if (!st.installed) body = GitNoGit();
  else if (!st.repo) body = GitStart(st);
  else body = gitTab() === 'history' ? GitCommitPage(st) : GitChangePage(st);
  const remote = st && st.repo && (st.remotes || []).length > 0;
  const canPush = st && st.repo && st.head && st.branch && (st.upstream ? st.ahead > 0 : (st.remotes || []).includes('origin'));
  return h('main', { class: 'studio-page git-page' },
    h('header', { class: 'page-head slim' },
      h('div', { class: 'page-head-main' },
        h('h1', {}, 'Git'),
        h('p', { class: 'page-sub' }, st && st.repo ? gitWhere(st) : t('The app’s history: what changed, committed, and pushed.'))),
      st && st.repo && h('div', { class: 'page-actions' },
        st.web && h('a', { class: 'btn small icon-only', href: st.web, target: '_blank', rel: 'noreferrer', title: t('Open {repository}', { repository: st.repository }), 'aria-label': t('Open {repository}', { repository: st.repository }) }, Icon('ExternalLink')),
        remote && button(g.busy === 'fetch' ? [Icon('LoaderCircle', 'spin'), t('Fetching…')] : [Icon('RefreshCw'), t('Fetch')], gitFetch, 'small git-fetch', { disabled: !!g.busy, title: t('Ask the remote what is new') }),
        st.upstream && st.behind > 0 && button(g.busy === 'pull' ? [Icon('LoaderCircle', 'spin'), t('Pulling…')] : [Icon('ArrowDown'), t('Pull {count}', { count: h('span', { class: 'git-n' }, st.behind) })], gitPull, 'small git-pull' + (st.ahead ? '' : ' primary'), { disabled: !!g.busy || !!st.under_way }),
        canPush && button(g.busy === 'push' ? [Icon('LoaderCircle', 'spin'), t('Pushing…')] : st.upstream ? [Icon('ArrowUp'), t('Push {count}', { count: h('span', { class: 'git-n' }, st.ahead) })] : [Icon('CloudUpload'), t('Publish {branch}', { branch: st.branch })], gitPush, 'small primary git-push', { disabled: !!g.busy }))),
    h('div', { class: 'page-inner git-inner' },
      st && st.under_way && h('div', { class: 'deploy-note warn' }, Icon('TriangleAlert'), h('p', {}, gitCoded(t('A {operation} is under way in this repository, begun in a terminal. Finish it, or abort it, there (`git status` says how); until then, nothing here changes the repository.', { operation: st.under_way })))),
      st && st.repo && st.prefix && h('p', { class: 'git-prefix muted' }, Icon('Folder'), h('span', {}, t('The app is {folder} in the repository at {top}. Changes outside it are listed too.', { folder: code(st.prefix), top: code(st.top) }))),
      body));
}

function GitNoGit() {
  return h('section', { class: 'card git-hero' },
    h('span', { class: 'big-state quiet' }, Icon('GitBranch')),
    h('h2', {}, t('Git is not installed')),
    h('p', { class: 'muted' }, t('The console keeps the app’s history with git, and Laravel Cloud deploys from a git repository. Install it, then come back.')),
    h('a', { class: 'btn primary', href: 'https://git-scm.com/downloads', target: '_blank', rel: 'noreferrer' }, Icon('Download'), t('Get git')));
}

/// A folder that is not a repository yet.
function GitStart(st) {
  const g = S.git;
  return h('section', { class: 'card git-hero' },
    h('span', { class: 'big-state quiet' }, Icon('GitBranch')),
    h('h2', {}, t('Start the app’s history')),
    h('p', { class: 'muted' }, t('Make this folder a git repository, on {branch}. Then each change can be committed, pushed to GitHub, GitLab or Bitbucket, and deployed from there. The app’s {gitignore} keeps its dependencies and secrets out.', { branch: code(st.default_branch || 'main'), gitignore: code('.gitignore') })),
    button(g.busy === 'init' ? [Icon('LoaderCircle', 'spin'), t('Starting…')] : [Icon('GitBranch'), t('Make it a repository')], () => gitAct('init'), 'primary git-init', { disabled: !!g.busy }));
}

/// Where to push: an `origin` on GitHub, GitLab or Bitbucket.
function GitRemote() {
  const g = S.git;
  const add = async () => {
    const r = await gitAct('remote', { url: g.remote });
    if (r && r.ok) g.remote = '';
  };
  return h('section', { class: 'card git-remote' },
    h('div', { class: 'card-head' }, Icon('Cloud'), h('h3', {}, t('Nowhere to push to yet'))),
    h('p', { class: 'card-sub' }, t('Make an empty repository on GitHub, GitLab or Bitbucket, and give its address here: it becomes this one’s {origin}. With GitHub’s CLI, {command} does both in a terminal.', { origin: code('origin'), command: code('gh repo create --private --source . --push') })),
    h('form', { class: 'git-remote-form', onsubmit: (e) => { e.preventDefault(); add(); } },
      input(g.remote, (v) => { g.remote = v; }, { id: 'git-remote', placeholder: 'git@github.com:you/app.git', 'aria-label': t('The repository’s address') }),
      h('button', { type: 'submit', class: 'btn primary', disabled: !!g.busy }, t('Add origin'))));
}

function GitChangePage(st) {
  const g = S.git;
  const files = st.files || [];
  const file = gitOpenFile(st);
  const noOrigin = st.head && !(st.remotes || []).length;
  if (!file) {
    const behind = st.upstream && st.behind > 0;
    const ahead = st.head && st.branch && (st.upstream ? st.ahead > 0 : (st.remotes || []).includes('origin'));
    return [
      h('section', { class: 'card git-hero' },
        h('span', { class: 'big-state ' + (st.head ? 'ok' : 'quiet') }, Icon(st.head ? 'CircleCheck' : 'GitCommitHorizontal')),
        h('h2', {}, st.head ? t('Nothing to commit') : t('Nothing to commit yet')),
        h('p', { class: 'muted' }, st.head
          ? [ahead ? (st.upstream ? t.n(st.ahead, '{n} commit is not pushed yet.', '{n} commits are not pushed yet.') : t('The branch is not on {remote} yet.', { remote: code('origin') })) : behind ? t.n(st.behind, '{n} commit on {upstream} to pull.', '{n} commits on {upstream} to pull.', { upstream: st.upstream }) : st.upstream ? t('Everything is committed and pushed to {upstream}.', { upstream: code(st.upstream) }) : t('Everything is committed.')]
          : t('Files the app adds or changes are listed here, to commit.')),
        st.head && h('p', { class: 'git-last' }, t('Last commit: {commit}', { commit: h('a', { href: hashFor('git', 'history', st.head.hash) }, code(st.head.short), ' ', st.head.subject) }), h('span', { class: 'muted' }, ' · ', st.head.author, ', ', ago(st.head.at))),
        (ahead || behind) && h('div', { class: 'git-hero-acts' },
          behind && button([Icon('ArrowDown'), t('Pull')], gitPull, ahead ? 'small' : 'small primary', { disabled: !!g.busy }),
          ahead && button([Icon(st.upstream ? 'ArrowUp' : 'CloudUpload'), st.upstream ? t('Push') : t('Publish {branch}', { branch: st.branch })], gitPush, 'small primary', { disabled: !!g.busy }))),
      noOrigin && GitRemote(),
    ];
  }
  const got = g.diffs[file.path];
  if (!got) gitDiff(file.path);
  const diff = got && got.ok && got.file;
  return [
    h('section', { class: 'card flush git-diff-card', 'data-path': file.path },
      h('header', { class: 'card-head git-diff-head' },
        GitMark(file.state),
        h('span', { class: 'git-diff-path grow' }, file.old && [h('span', { class: 'git-dir' }, file.old), ' → '], h('span', { class: 'git-dir' }, gitDir(file.path)), h('strong', {}, gitName(file.path))),
        diff && GitStat(diff),
        file.state !== 'conflicted' && button([Icon('Undo2'), t('Put back')], () => gitDiscard([file]), 'small git-put-back', { disabled: !!g.busy })),
      !got || got.asking ? h('p', { class: 'card-sub pad muted' }, t('Reading the change…'))
        : !got.ok ? h('p', { class: 'card-sub pad bad' }, gitCoded(got.text))
          : GitDiffBody(diff, file.state === 'conflicted' ? t('It has a conflict to settle, in an editor or a terminal.') : null)),
  ];
}

const GitStat = (d) => h('span', { class: 'git-stat' }, d.added > 0 && h('span', { class: 'add' }, '+' + d.added), d.removed > 0 && h('span', { class: 'del' }, '−' + d.removed));

/// A file's diff: each hunk with its lines, numbered before and after.
function GitDiffBody(d, note) {
  if (note) return h('p', { class: 'card-sub pad' }, note);
  if (d.binary) return h('p', { class: 'card-sub pad muted' }, t('A binary file: its content is not shown.'));
  if (!d.hunks.length) return h('p', { class: 'card-sub pad muted' }, d.cut ? t('Too large to show here.') : d.state === 'renamed' ? t('Renamed, with its content as it was.') : t('Its content did not change: its mode did, or it is empty.'));
  return h('div', { class: 'git-diff' },
    d.hunks.map((hk) => [
      h('div', { class: 'gl hunk' }, h('i'), h('i'), h('span', {}, hk.at, hk.context && h('em', {}, ' ' + hk.context))),
      hk.lines.map(([kind, a, b, text]) => (kind === '\\'
        ? h('div', { class: 'gl note' }, h('i'), h('i'), h('span', {}, text))
        : h('div', { class: 'gl' + (kind === '+' ? ' add' : kind === '-' ? ' del' : '') }, h('i', {}, a == null ? '' : a), h('i', {}, b == null ? '' : b), h('span', { 'data-sign': kind === ' ' ? '' : kind === '-' ? '−' : '+' }, text)))),
    ]),
    d.cut && h('div', { class: 'gl note' }, h('i'), h('i'), h('span', {}, t('Longer than is shown here.'))));
}

function GitCommitPage(st) {
  const g = S.git;
  if (!st.head) return h('section', { class: 'card git-hero' }, h('span', { class: 'big-state quiet' }, Icon('GitCommitHorizontal')), h('h2', {}, t('No commit yet')), h('p', { class: 'muted' }, t('Commit the app from Changes to start its history.')));
  const list = (g.log && g.log.commits) || [];
  const hash = S.route.tab || (list[0] && list[0].hash);
  if (!hash) return h('p', { class: 'muted' }, t('Reading the history…'));
  const got = g.commits[hash];
  if (!got) gitCommitShown(hash);
  if (!got || got.asking) return h('section', { class: 'card deploy-skeleton', 'aria-busy': 'true' }, h('div', { class: 'deploy-skel-row' }, h('i'), h('span'), h('span')), h('p', { class: 'muted' }, t('Reading the commit…')));
  if (!got.ok) return h('section', { class: 'card' }, h('p', { class: 'bad' }, got.text));
  const c = got.commit;
  const files = got.files || [];
  const remote = g.log ? g.log.remote : (st.remotes || []).length > 0;
  const url = c.pushed && gitCommitUrl(st, c.hash);
  const big = files.length > 8;
  const added = files.reduce((n, f) => n + f.added, 0);
  const removed = files.reduce((n, f) => n + f.removed, 0);
  const site = { github: 'GitHub', gitlab: 'GitLab', bitbucket: 'Bitbucket' }[st.provider];
  return [
    h('section', { class: 'card git-commit-card', 'data-hash': c.short },
      h('div', { class: 'git-commit-top' },
        h('div', { class: 'grow' },
          h('h2', {}, c.subject || t('(no message)')),
          c.body && h('pre', { class: 'git-commit-body' }, c.body)),
        h('div', { class: 'git-commit-acts' },
          c.head && remote && !c.pushed && c.parents === 1 && button([Icon('Undo2'), t('Undo')], () => gitUndo(c), 'small git-undo', { disabled: !!g.busy || !!st.under_way, title: t('Take it back: it is not pushed yet') }),
          c.parents === 1 && button([Icon('History'), t('Revert')], () => gitRevert(c), 'small git-revert', { disabled: !!g.busy || !!st.under_way, title: t('A new commit that undoes it') }),
          url && h('a', { class: 'btn small icon-only', href: url, target: '_blank', rel: 'noreferrer', title: site ? t('Open it on {site}', { site }) : t('Open it on the web'), 'aria-label': t('Open it on the web') }, Icon('ExternalLink')))),
      h('div', { class: 'git-commit-facts' },
        h('span', {}, h('strong', {}, c.author), ' ', h('span', { class: 'muted' }, '<' + c.email + '>')),
        h('span', { class: 'muted', title: new Date(c.at * 1000).toLocaleString(I18N.locale) }, ago(c.at)),
        h('code', { title: c.hash }, c.short),
        c.parents > 1 && h('span', { class: 'tag' }, t('Merge')),
        remote && (c.pushed ? h('span', { class: 'tag ok' }, t('Pushed')) : h('span', { class: 'tag warn' }, Icon('ArrowUp'), t('Not pushed'))),
        (c.refs || []).map((r) => h('span', { class: 'tag git-ref' }, Icon('GitBranch'), r)))),
    h('div', { class: 'git-files-head' }, h('strong', {}, t.n(files.length, '{n} file changed', '{n} files changed')), h('span', { class: 'git-stat' }, added > 0 && h('span', { class: 'add' }, '+' + added), removed > 0 && h('span', { class: 'del' }, '−' + removed)), got.cut && h('span', { class: 'muted' }, ' · ', t('too large to show whole'))),
    files.map((f, i) => {
      const key = c.hash + '/' + f.path;
      const shut = g.open[key] === undefined ? big || (f.added + f.removed > 600 && i > 0) : !g.open[key];
      return h('section', { class: 'card flush git-diff-card' + (shut ? ' shut' : ''), 'data-path': f.path },
        h('button', { class: 'card-head git-diff-head', 'aria-expanded': String(!shut), onclick: () => { g.open[key] = shut; gitDraw(); } },
          Icon('ChevronDown', 'chev'),
          GitMark(f.state),
          h('span', { class: 'git-diff-path grow' }, f.old && [h('span', { class: 'git-dir' }, f.old), ' → '], h('span', { class: 'git-dir' }, gitDir(f.path)), h('strong', {}, gitName(f.path))),
          GitStat(f)),
        !shut && GitDiffBody(f));
    }),
  ];
}

// ---------------------------------------------------------------- staying put

function keepGit() {
  const list = root.querySelector('.git-files');
  const el = document.activeElement;
  const focus = el && el.id && el.closest && el.closest('.git-rail, .git-page') ? { id: el.id, at: el.selectionStart != null ? [el.selectionStart, el.selectionEnd] : null } : null;
  return { list: list ? list.scrollTop : 0, focus, shown: S.git ? S.git.shownWas : '' };
}

function settleGit(kept) {
  const g = S.git;
  const list = root.querySelector('.git-files');
  if (list && kept) list.scrollTop = kept.list;
  // Some files in the next commit, not all: the box for all says so.
  const all = root.querySelector('.git-list-head input[data-some]');
  if (all) all.indeterminate = true;
  // Another file or commit opens at its top.
  const shown = S.route.item + '/' + (S.route.tab || '');
  if (g && g.shownWas !== shown) {
    g.shownWas = shown;
    const page = root.querySelector('.git-page');
    if (page && kept && kept.shown) page.scrollTop = 0;
  }
  if (kept && kept.focus) {
    const el = document.getElementById(kept.focus.id);
    if (el) {
      el.focus();
      if (kept.focus.at) try { el.setSelectionRange(...kept.focus.at); } catch (e) { /* not a text box */ }
    }
  }
}

document.addEventListener('mousedown', (e) => {
  if (S.git && S.git.menu && !e.target.closest('.git-branch-wrap')) { S.git.menu = false; gitDraw(); }
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && S.git && S.git.menu && !S.asking) { S.git.menu = false; gitDraw(); }
});

addSection({
  id: 'git', label: 'Git', icon: 'GitBranch', order: 75, group: 'ship', keys: 'g',
  rail: GitRail, main: GitMain, keep: keepGit, settle: settleGit,
  crumb: (item, tab) => {
    if (item === 'history') return tab ? t('Commit {hash}', { hash: tab.slice(0, 7) }) : t('History');
    const open = tab && gitOpenFile(S.git && S.git.status);
    return open ? gitName(open.path) : t('Changes');
  },
  count: () => {
    const mine = S.git && S.git.folder === (S.folder || '');
    // Another project's, or none yet: this one's is asked for once.
    if (!mine) { if (S.state) { gitState(); gitLoad(); } return null; }
    const st = S.git.status;
    if (!st) return null;
    return st.total || null;
  },
});

addCommand({ label: t('Commit the changes'), icon: 'GitCommitHorizontal', run: () => { navigate('git'); setTimeout(() => document.getElementById('git-summary')?.focus(), 50); },
  when: () => !!(S.git && S.git.status && S.git.status.total) });
addCommand({ label: t('Push to origin'), icon: 'ArrowUp', run: () => { navigate('git'); gitPush(); },
  when: () => { const st = S.git && S.git.status; return !!(st && st.head && st.branch && (st.upstream ? st.ahead > 0 : (st.remotes || []).includes('origin'))); } });
addCommand({ label: t('Pull from origin'), icon: 'ArrowDown', run: () => { navigate('git'); gitPull(); },
  when: () => { const st = S.git && S.git.status; return !!(st && st.upstream && st.behind > 0); } });
addCommand({ label: t('Switch branch'), icon: 'GitBranch', run: () => { navigate('git'); gitState().menu = true; gitDraw(); },
  when: () => !!(S.git && S.git.status && S.git.status.repo) });
addCommand({ label: t('Git history'), icon: 'History', run: () => navigate('git', 'history') });
