// The Highlevel console: the art board. The storyboards and the workflows are
// laid out on one surface that is panned by dragging and zoomed around the
// pointer, with a map of the whole in the corner.
'use strict';

const VIEWS = [['board', t('Storyboard')], ['entry', t('Entry points')]];
const ZOOM_MIN = 0.2;
const ZOOM_MAX = 2;
const ZOOM_STOPS = [0.25, 0.33, 0.5, 0.67, 0.8, 1, 1.25, 1.5, 2];

S.view = sessionStorage.getItem('highlevel-view') === 'entry' ? 'entry' : 'board';
// For each view: how far it is zoomed (nothing until it is first drawn) and where it was left.
S.zoom = { board: null, entry: null };
S.scroll = { board: [0, 0], entry: [0, 0] };
// The storyboard's layout: how many rows a model's frames take, the width long
// lanes wrap at, and whether the zoom is still the one it opened at.
S.layout = { rows: 1, wrap: null, chosen: false };

const boardEl = () => root.querySelector('.board');
const canvasEl = () => root.querySelector('.canvas');
const zoomNow = () => S.zoom[S.view] || 1;

function switchView(view) {
  if (view === S.view) return;
  keepScroll();
  S.view = view;
  sessionStorage.setItem('highlevel-view', view);
  if (S.drawer && S.drawer.type !== 'agent' && S.drawer.type !== 'review') S.drawer = null;
  redrawDrawer();
  render();
}

function keepScroll() {
  const board = boardEl();
  if (board) S.scroll[board.dataset.view] = [board.scrollLeft, board.scrollTop];
}

/// The width and height of what is drawn, at a zoom of one.
function naturalSize() {
  const canvas = canvasEl();
  const z = zoomNow();
  const rect = canvas.getBoundingClientRect();
  return [rect.width / z, rect.height / z];
}

/// Zoom to `next`, keeping the point under (`x`, `y`) of the board where it is.
function zoomTo(next, x, y) {
  const board = boardEl();
  const canvas = canvasEl();
  if (!board || !canvas) return;
  const from = zoomNow();
  const to = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, next));
  if (S.view === 'board') S.layout.chosen = true;
  if (x === undefined) { x = board.clientWidth / 2; y = board.clientHeight / 2; }
  const px = (board.scrollLeft + x) / from;
  const py = (board.scrollTop + y) / from;
  S.zoom[S.view] = to;
  canvas.style.zoom = to;
  board.style.setProperty('--grid', Math.max(11, 22 * to) + 'px');
  board.scrollLeft = px * to - x;
  board.scrollTop = py * to - y;
  drawTools();
  drawMap();
}

function zoomStep(by) {
  const now = zoomNow();
  const next = by > 0 ? ZOOM_STOPS.find((z) => z > now + 0.001) : [...ZOOM_STOPS].reverse().find((z) => z < now - 0.001);
  if (next) zoomTo(next);
}

/// Zoom so that everything is in view.
function zoomFit() {
  const board = boardEl();
  if (!board || !canvasEl()) return;
  const [w, h] = naturalSize();
  zoomTo(Math.min(1, (board.clientWidth - 8) / w, (board.clientHeight - 8) / h));
  board.scrollLeft = 0;
  board.scrollTop = 0;
  drawMap();
}

/// The zoom a view opens at: its widest strip fits across, within what stays readable.
function firstZoom() {
  const board = boardEl();
  const [w] = naturalSize();
  return Math.min(1, Math.max(0.8, (board.clientWidth - 8) / w));
}

/// The zoom the storyboard opens at, and its layout. A model's seven frames
/// are one row when the board is wide enough to show them at 90% or more;
/// otherwise they wrap onto two rows (the model, its table and forms; its
/// policy, hooks and endpoints), or three, so that the text stays readable.
/// Long jobs and actions wrap at the same width. Measured at a zoom of one,
/// before the canvas is zoomed.
function boardLayout() {
  const board = boardEl();
  const canvas = canvasEl();
  const room = board.clientWidth - 8 - 36 - 24;
  const lanes = [...canvas.querySelectorAll('.model-frames')];
  let zoom = 1;
  for (const rows of [1, 2, 3]) {
    S.layout.rows = rows;
    canvas.classList.remove('rows-1', 'rows-2', 'rows-3');
    canvas.classList.add('rows-' + rows);
    const widest = Math.max(0, ...lanes.map((el) => el.offsetWidth));
    S.layout.wrap = widest || room;
    zoom = widest ? Math.min(1, room / widest) : 1;
    if (zoom >= 0.9) break;
  }
  canvas.style.setProperty('--wrap', S.layout.wrap + 'px');
  S.layout.chosen = false;
  return Math.max(ZOOM_MIN, zoom);
}

/// Bring something on the board into view: a lane, a workflow, a frame.
function focusOn(el, how) {
  const board = boardEl();
  if (!board || !el) return;
  const b = board.getBoundingClientRect();
  const r = el.getBoundingClientRect();
  const pad = 24;
  if (how === 'nearest') {
    let dx = 0;
    let dy = 0;
    if (r.left < b.left + pad) dx = r.left - b.left - pad;
    else if (r.right > b.right - pad) dx = Math.min(r.left - b.left - pad, r.right - b.right + pad);
    if (r.top < b.top + pad) dy = r.top - b.top - pad;
    else if (r.bottom > b.bottom - pad) dy = Math.min(r.top - b.top - pad, r.bottom - b.bottom + pad);
    if (dx || dy) board.scrollBy({ left: dx, top: dy, behavior: 'smooth' });
    return;
  }
  board.scrollTo({ left: board.scrollLeft + r.left - b.left - pad, top: board.scrollTop + r.top - b.top - pad - 30, behavior: 'smooth' });
  el.classList.remove('flash');
  void el.offsetWidth;
  el.classList.add('flash');
}

const focusId = (id) => focusOn(document.getElementById(id));

// ---------------------------------------------------------------- dragging and the wheel

let drag = null;

function boardDown(e) {
  if (e.button > 1 || e.target.closest('input, select, textarea, .stage-tools, .minimap')) return;
  const board = e.currentTarget;
  drag = { board, x: e.clientX, y: e.clientY, left: board.scrollLeft, top: board.scrollTop, moved: false };
  window.addEventListener('pointermove', boardMove);
  window.addEventListener('pointerup', boardUp, { once: true });
  if (e.button === 1) e.preventDefault();
}

function boardMove(e) {
  if (!drag) return;
  const dx = e.clientX - drag.x;
  const dy = e.clientY - drag.y;
  if (!drag.moved && Math.abs(dx) + Math.abs(dy) < 5) return;
  if (!drag.moved) {
    drag.moved = true;
    drag.board.classList.add('panning');
    const sel = window.getSelection();
    if (sel) sel.removeAllRanges();
  }
  drag.board.scrollLeft = drag.left - dx;
  drag.board.scrollTop = drag.top - dy;
}

function boardUp() {
  window.removeEventListener('pointermove', boardMove);
  if (!drag) return;
  const { board, moved } = drag;
  drag = null;
  board.classList.remove('panning');
  // What ends a drag is not a click on what was under the pointer.
  if (moved) {
    const swallow = (e) => { e.stopPropagation(); e.preventDefault(); };
    board.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => board.removeEventListener('click', swallow, { capture: true }), 0);
  }
}

function boardWheel(e) {
  if (!e.ctrlKey && !e.metaKey) return;
  e.preventDefault();
  const board = e.currentTarget;
  const rect = board.getBoundingClientRect();
  zoomTo(zoomNow() * Math.exp(-e.deltaY * 0.0045), e.clientX - rect.left, e.clientY - rect.top);
}

document.addEventListener('keydown', (e) => {
  if (S.wizard || e.ctrlKey || e.metaKey || e.altKey || /^(INPUT|TEXTAREA|SELECT)$/.test((document.activeElement || {}).tagName || '')) return;
  if (e.key === '+' || e.key === '=') zoomStep(1);
  else if (e.key === '-') zoomStep(-1);
  else if (e.key === '0') zoomTo(1);
  else if (e.key === 'f') zoomFit();
});

// ---------------------------------------------------------------- the tools and the map

function drawTools() {
  const el = root.querySelector('.stage-tools');
  if (!el) return;
  const z = zoomNow();
  el.replaceChildren(
    h('button', { title: t('Zoom out (−)'), disabled: z <= ZOOM_STOPS[0], onclick: () => zoomStep(-1) }, '−'),
    h('button', { class: 'pct', title: t('Actual size (0)'), onclick: () => zoomTo(1) }, Math.round(z * 100) + '%'),
    h('button', { title: t('Zoom in (+)'), disabled: z >= ZOOM_MAX, onclick: () => zoomStep(1) }, '+'),
    h('span', { class: 'sep' }),
    h('button', { class: 'word', title: t('See everything (F)'), onclick: zoomFit }, t('Fit')));
}

/// The map: every lane and workflow as a block, and the part in view as a window over them.
function drawMap() {
  const el = root.querySelector('.minimap');
  const board = boardEl();
  if (!el || !board) return;
  const W = board.scrollWidth;
  const H = board.scrollHeight;
  if (W <= board.clientWidth + 4 && H <= board.clientHeight + 4) { el.hidden = true; return; }
  el.hidden = false;
  const s = Math.min(176 / W, 132 / H);
  // A board far taller than it is wide is drawn wider than to scale, so that
  // the map stays wide enough to see and to point at.
  const sx = Math.max(s, Math.min(176, 72) / W);
  el.style.width = Math.round(W * sx) + 'px';
  el.style.height = Math.round(H * s) + 'px';
  const b = board.getBoundingClientRect();
  const blocks = [...board.querySelectorAll('[data-map]')].filter((item) => item.getClientRects().length).map((item) => {
    const r = item.getBoundingClientRect();
    return h('i', { class: 'mm mm-' + item.dataset.map, style: `left:${(r.left - b.left + board.scrollLeft) * sx}px;top:${(r.top - b.top + board.scrollTop) * s}px;width:${Math.max(2, r.width * sx)}px;height:${Math.max(2, r.height * s)}px` });
  });
  el.replaceChildren(...blocks, h('i', { class: 'mm-view' }));
  el.dataset.scale = s;
  el.dataset.scaleX = sx;
  moveMapView();
}

function moveMapView() {
  const el = root.querySelector('.minimap');
  const board = boardEl();
  const view = el && el.querySelector('.mm-view');
  if (!view) return;
  const s = Number(el.dataset.scale);
  const sx = Number(el.dataset.scaleX) || s;
  view.style.cssText = `left:${board.scrollLeft * sx}px;top:${board.scrollTop * s}px;width:${board.clientWidth * sx}px;height:${board.clientHeight * s}px`;
}

function mapGo(e) {
  const el = e.currentTarget;
  const board = boardEl();
  const s = Number(el.dataset.scale);
  if (!s || (e.type === 'pointermove' && !(e.buttons & 1))) return;
  const r = el.getBoundingClientRect();
  board.scrollLeft = (e.clientX - r.left) / (Number(el.dataset.scaleX) || s) - board.clientWidth / 2;
  board.scrollTop = (e.clientY - r.top) / s - board.clientHeight / 2;
  e.preventDefault();
}

// ---------------------------------------------------------------- the stage

/// The art board with what is drawn on it, the zoom tools and the map.
function Stage() {
  const content = S.view === 'entry' ? EntryCanvas() : BoardCanvas();
  const z = S.zoom[S.view];
  const laid = S.view === 'board' && z;
  return h('div', { class: 'stage' },
    h('main', { class: 'board view-' + S.view, 'data-view': S.view, onpointerdown: boardDown, onwheel: boardWheel, onscroll: moveMapView, style: `--grid:${Math.max(11, 22 * (z || 1))}px` },
      h('div', { class: 'canvas' + (laid ? ' rows-' + S.layout.rows : ''), style: (z ? 'zoom:' + z + ';' : '') + (laid && S.layout.wrap ? '--wrap:' + S.layout.wrap + 'px' : '') }, content)),
    h('div', { class: 'stage-tools' }),
    h('div', { class: 'minimap', hidden: true, onpointerdown: mapGo, onpointermove: mapGo }));
}

/// After the stage is put on the page: its zoom, where it was left, the tools and the map.
function settleStage() {
  const board = boardEl();
  if (!board) return;
  if (S.zoom[S.view] === null) {
    S.zoom[S.view] = S.view === 'board' ? boardLayout() : firstZoom();
    canvasEl().style.zoom = S.zoom[S.view];
    board.style.setProperty('--grid', Math.max(11, 22 * S.zoom[S.view]) + 'px');
  }
  const [left, top] = S.scroll[S.view];
  board.scrollLeft = left;
  board.scrollTop = top;
  drawTools();
  drawMap();
}

// A storyboard still at the zoom it opened at is laid out again for the new width.
let resized = null;
window.addEventListener('resize', () => {
  drawMap();
  clearTimeout(resized);
  resized = setTimeout(() => {
    if (S.wizard || S.view !== 'board' || S.layout.chosen || !boardEl()) return;
    S.zoom.board = null;
    render();
  }, 200);
});
