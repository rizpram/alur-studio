// Switching between the six screens, and what they share: small program
// pictures, sliders that preview while dragged, and the saved layout.
'use strict';

const app = $('app');
let ws = 'edit';
const SCREENS = ['story', 'edit', 'multicam', 'color', 'mix', 'deliver'];
// filled in by the other files: called when a screen opens, on every new
// state, and when the playhead moves
const screens = Object.fromEntries(SCREENS.map((n) => [n, {}]));

function setWorkspace(name) {
  if (!SCREENS.includes(name)) return;
  ws = name;
  app.dataset.ws = name;
  for (const b of document.querySelectorAll('.screen-tab')) {
    if (b.dataset.ws === name) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
  }
  for (const e of document.querySelectorAll('[data-only]')) e.hidden = e.dataset.only !== name;
  document.querySelector('.timeline').hidden = name === 'color';
  $('viewer-title').textContent = { multicam: 'Hasil', deliver: 'Bingkai' }[name] || 'Program';
  if (name !== 'color') setCompare(null);
  if (tool === 'slip' || tool === 'slide') setTool('select');
  closeStoryForm(false);
  renderInspector();
  renderScreen();
  relayout();
  if (nativeViewer) reportViewerRect();
  if (screens[name].open) screens[name].open();
  playheadMoved();
  saveLayout();
}
for (const b of document.querySelectorAll('.screen-tab')) b.addEventListener('click', () => setWorkspace(b.dataset.ws));
function renderScreen() {
  if (!S || !S.open) return;
  $('viewer-info').textContent = ws === 'color' ? 'Rec.709' : '';
  if (screens[ws].render) screens[ws].render();
}
let movedAt = 0;
function playheadMoved() {
  if (!S || !S.open || !screens[ws].moved) return;
  // while playing, small pictures refresh five times a second so they never
  // compete with the program picture
  const now = performance.now();
  if (playing && now - movedAt < 200) return;
  movedAt = now;
  screens[ws].moved();
}

// ---------- saved layout ----------
// Kept beside the project so it opens the way it was left.
const layoutParts = {}; // name -> { get, set }
let layoutFor = null, layoutTimer = null;
layoutParts.view = {
  get: () => ({ ws, playhead, px: fitMode ? null : pxPerFrame, scroll: scrollFrame, markIn, markOut, loop }),
  set: (v) => {
    playhead = Math.max(0, Math.min(v.playhead | 0, S.duration_frames - 1));
    markIn = v.markIn ?? null; markOut = v.markOut ?? null;
    setLoop(!!v.loop);
    if (v.px > 0) { fitMode = false; pxPerFrame = Math.min(40, v.px); scrollFrame = +v.scroll || 0; }
    setWorkspace(v.ws);
    updateInOut();
    seek(playhead);
  },
};
function newProject() {
  playhead = 0; markIn = markOut = null; selectedClip = null; fitMode = true;
  setLoop(false);
  resetVersions();
  rdEdit = pauses = groupId = transcriptsFor = attrFrom = null;
  finding = false; picking = null; trShown = null; $('tr-ask').hidden = true; newGroup = false; mixTrack = null; mixReport = null; mixRoles = {}; checkedFor = null;
  $('rd-form').hidden = true; $('find-box').hidden = true;
  $('find-toggle').setAttribute('aria-pressed', 'false');
  meterCh.clear();
  setWorkspace('edit');
  loadLayout();
}
async function loadLayout() {
  layoutFor = null;
  const path = S.path;
  const v = await invoke('ui_state').catch(() => null);
  if (!S || S.path !== path) return;
  layoutFor = path;
  for (const [k, p] of Object.entries(layoutParts)) if (v && v[k]) { try { p.set(v[k]); } catch (e) { console.warn('layout', k, e); } }
  renderScreen();
}
function saveLayout() {
  if (!S || layoutFor !== S.path) return;
  clearTimeout(layoutTimer);
  layoutTimer = setTimeout(() => {
    if (layoutFor !== S.path) return;
    const state = {};
    for (const [k, p] of Object.entries(layoutParts)) state[k] = p.get();
    invoke('save_ui_state', { state }).catch(() => {});
  }, 600);
}

// ---------- small pictures ----------
// Camera pictures. Program pictures follow the sequence, see S.small.
const SMALL_W = 480, SMALL_H = 270;
function smallLoader(use) {
  // newest request wins; one at a time so scrubbing cannot pile up
  let busy = false, next = null;
  return function load(url) {
    if (busy) { next = url; return; }
    busy = true;
    fetch(alurUrl(url)).then(async (r) => {
      if (!r.ok) throw new Error(r.headers.get('X-Error') || String(r.status));
      const px = new Uint8ClampedArray(await r.arrayBuffer()), [w, h] = S.small;
      // a picture from before the shape changed no longer fits
      if (px.length === w * h * 4) use(new ImageData(px, w, h));
    }).catch((e) => use(null, e)).finally(() => {
      busy = false;
      if (next !== null) { const n = next; next = null; load(n); }
    });
  };
}

// ---------- values that follow a drag ----------
let draftBusy = null, draftNext = null;
function setDraft(command, picture) {
  if (draftBusy) { draftNext = [command, picture]; return; }
  draftBusy = invoke('set_draft', { command }).then(() => { if (picture) { requestFrame(playhead); playheadMoved(); } })
    .catch((e) => toast(String(e)))
    .finally(() => { draftBusy = null; if (draftNext) { const n = draftNext; draftNext = null; setDraft(...n); } });
}
const signed = (v, d = 2) => (v > 0 ? '+' : '') + (Math.abs(v) < 0.5 * 10 ** -d ? 0 : v).toFixed(d).replace('.', ',');
const comma = (v, d = 1) => v.toFixed(d).replace('.', ',');
function rangeRow(id, name, o) {
  const input = el('input', { type: 'range', id, min: String(o.min), max: String(o.max), step: String(o.step) });
  const out = el('output', { htmlFor: id });
  const row = el('div', { className: 'fx-row' }, el('label', { htmlFor: id }, name), input, out);
  const show = () => { out.textContent = o.format(+input.value); };
  row.set = (v) => { if (document.activeElement !== input || !input.dataset.drag) input.value = String(v); show(); };
  input.addEventListener('input', () => { input.dataset.drag = '1'; show(); o.input(+input.value); });
  input.addEventListener('change', () => { delete input.dataset.drag; o.change(+input.value); });
  // a double click puts a setting back to where it started
  input.addEventListener('dblclick', () => { input.value = String(o.rest || 0); show(); o.change(o.rest || 0); });
  return row;
}
// Canvas sized to its box in real pixels; returns its 2D context in CSS px.
function sized(cv) {
  const d = window.devicePixelRatio || 1, w = cv.clientWidth, h = cv.clientHeight;
  const pw = Math.max(1, Math.round(w * d)), ph = Math.max(1, Math.round(h * d));
  if (cv.width !== pw || cv.height !== ph) { cv.width = pw; cv.height = ph; }
  const c = cv.getContext('2d');
  c.setTransform(d, 0, 0, d, 0, 0);
  c.clearRect(0, 0, w, h);
  return { c, w, h };
}
function beatAt(f) { return S.story.findLastIndex((b) => b.start <= f); }
function drawThumb(cv, ref) {
  const im = ref && thumb(ref.asset, ref.frame);
  if (im) { cv.width = 160; cv.height = 90; cv.getContext('2d').drawImage(im, 0, 0); }
}
// thumbnails arrive one by one; canvases waiting for one register here
function renderWaitingThumbs() {
  for (const cv of document.querySelectorAll('canvas[data-ref]')) {
    if (cv.dataset.done === cv.dataset.ref || cv.closest('[hidden]')) continue;
    const [asset, frame] = cv.dataset.ref.split('/');
    if (!thumbs.get(cv.dataset.ref)) { thumb(asset, +frame); continue; }
    drawThumb(cv, { asset, frame: +frame });
    cv.dataset.done = cv.dataset.ref;
  }
}
function thumbCanvas(ref) {
  const cv = el('canvas', { width: 160, height: 90 });
  cv.setAttribute('aria-hidden', 'true');
  if (!ref) cv.className = 'none';
  if (ref) cv.dataset.ref = `${ref.asset}/${ref.frame}`;
  return cv;
}
// the shown place follows the playhead between keyframes
screens.edit.moved = () => { const cl = selectedClip && findClip(selectedClip), t = cl && trackOf(cl.id); if (t && t.kind === 'video') renderPlace(cl, t); };
