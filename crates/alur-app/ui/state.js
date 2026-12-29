// Shared state and helpers. Every edit calls a backend command that commits
// a core transaction; the page only renders state and forwards intent.
'use strict';

const T = window.__TAURI__;
const invoke = T.core.invoke;
const $ = (id) => document.getElementById(id);
const isWindows = navigator.userAgent.includes('Windows');

let S = null;            // last snapshot from the backend
let playhead = 0;        // frame
let markIn = null, markOut = null;
let selectedClip = null;
let selectedText = null; // a clip or a text is selected, never both
let selectedAsset = null;
let tool = 'select';
let playing = 0;         // 0 stopped, 1 forward, -1 reverse
// tracks new material goes to; null = leave that kind out
const target = { video: null, audio: null };
let targetsFor = null;   // project path the targets were chosen for

function alurUrl(path) {
  return isWindows ? `http://alur.localhost/${path}` : `alur://localhost/${path}`;
}
function fpsNum() { return S ? S.fps[0] / S.fps[1] : 25; }
function tc(f) {
  const fps = Math.round(fpsNum());
  f = Math.max(0, f | 0);
  const ff = f % fps, s = Math.floor(f / fps);
  const p = (n) => String(n).padStart(2, '0');
  return `${p(Math.floor(s / 3600))}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}:${p(ff)}`;
}
function shortTime(f) {
  const s = Math.round(f / fpsNum());
  const p = (n) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600);
  return (h ? h + ':' : '') + `${p(Math.floor(s / 60) % 60)}:${p(s % 60)}`;
}
function el(tag, props, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (k in e) e[k] = v; else e.setAttribute(k, v);
  }
  e.append(...kids);
  return e;
}

// Redraws a frame later, so drawing never resizes what is being measured.
function onResize(target, fn) { new ResizeObserver(() => requestAnimationFrame(fn)).observe(target); }

let toastTimer = null;
function toast(msg, info = false) {
  const t = $('toast');
  t.classList.toggle('problem', !info);
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.hidden = true; }, 6000);
}
// Resolves to the new state, or null when the backend refused; the reason
// is then already on screen.
async function call(cmd, args) {
  // a preview still on its way must not arrive after the change it previews
  draftNext = null;
  if (draftBusy) await draftBusy;
  try {
    const r = await invoke(cmd, args || {});
    if (r && r.open !== undefined) apply(r);
    return r === null ? true : r;
  } catch (e) {
    toast(String(e));
    renderScreen(); // put refused values back
    return null;
  }
}
// Native dialogs cannot be driven by WebDriver; the automated click-through
// sets window.__ALUR_TEST_PICK to the path(s) the dialog would return.
async function pick(options) {
  if (window.__ALUR_TEST_PICK !== undefined) {
    const v = window.__ALUR_TEST_PICK;
    window.__ALUR_TEST_PICK = undefined;
    return v;
  }
  return invoke('plugin:dialog|open', { options });
}

function findClip(id) {
  for (const t of S.tracks) for (const c of t.clips) if (c.id === id) return c;
  return null;
}
function trackOf(id) { return S.tracks.find((t) => t.clips.some((c) => c.id === id)); }
function clipAt(track, f) { return track.clips.find((c) => f >= c.start && f < c.start + c.frames); }
function lockOver(start, end) { return S.locks.find((l) => l.start < end && l.end > start); }
function assetById(id) { return S.assets.find((a) => a.id === id); }
