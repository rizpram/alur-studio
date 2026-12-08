// Alur Studio draft UI. Every edit calls a backend command that commits a
// core transaction; this file only renders state and forwards intent.
'use strict';

const T = window.__TAURI__;
const invoke = T.core.invoke;
const $ = (id) => document.getElementById(id);

let S = null;            // last snapshot from the backend
let playhead = 0;        // frame
let markIn = null, markOut = null;
let selectedClip = null;
let playing = 0;         // 0 stopped, 1 forward, -1 reverse
let pxPerFrame = 1, scrollFrame = 0, fitMode = true;
const isWindows = navigator.userAgent.includes('Windows');

// ---------- helpers ----------
function fpsNum() { return S ? S.fps[0] / S.fps[1] : 25; }
function tc(f) {
  const fps = Math.round(fpsNum());
  f = Math.max(0, f | 0);
  const ff = f % fps, s = Math.floor(f / fps);
  const p = (n) => String(n).padStart(2, '0');
  return `${p(Math.floor(s / 3600))}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}:${p(ff)}`;
}
let toastTimer = null;
function toast(msg) {
  const t = $('toast');
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.hidden = true; }, 6000);
}
async function call(cmd, args) {
  try {
    const r = await invoke(cmd, args || {});
    if (r && r.open !== undefined) apply(r);
    return r;
  } catch (e) {
    toast(String(e));
    throw e;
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

// ---------- start screen ----------
$('new-form').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  const name = $('new-name').value.trim();
  const err = $('start-error');
  err.hidden = true;
  if (!name) { err.textContent = 'Isi nama proyek dulu.'; err.hidden = false; return; }
  const folder = await pick({ directory: true, multiple: false, title: 'Folder untuk proyek baru' });
  if (!folder) return;
  try { apply(await invoke('create_project', { folder, name })); }
  catch (e) { err.textContent = String(e); err.hidden = false; }
});
$('open-btn').addEventListener('click', async () => {
  const err = $('start-error');
  err.hidden = true;
  const path = await pick({ multiple: false, filters: [{ name: 'Proyek Alur Studio', extensions: ['alur'] }] });
  if (!path) return;
  try {
    const r = await invoke('open_project', { path });
    apply(r);
    const rec = r.recovery;
    if (rec && (rec.replayed || rec.used_backup || rec.failed.length)) {
      toast(`Proyek dipulihkan: ${rec.replayed} perubahan dari jurnal diterapkan` +
        (rec.used_backup ? ', file utama rusak sehingga cadangan .bak dipakai' : '') +
        (rec.failed.length ? `, ${rec.failed.length} perubahan gagal diterapkan` : '') + '.');
    }
  } catch (e) { err.textContent = String(e); err.hidden = false; }
});

// ---------- state ----------
function apply(snap) {
  S = snap;
  $('start').hidden = !!snap.open;
  $('app').hidden = !snap.open;
  if (!snap.open) { $('new-name').focus(); return; }
  $('project-name').textContent = snap.project;
  const ss = $('save-state');
  ss.classList.toggle('error', !!snap.save_error);
  ss.textContent = snap.save_error ? snap.save_error
    : snap.saved ? 'Tersimpan' : 'Ada perubahan, tersimpan otomatis dalam 10 detik';
  $('duration').textContent = '/ ' + tc(snap.duration_frames);
  $('undo-btn').disabled = !snap.can_undo;
  $('redo-btn').disabled = !snap.can_redo;
  if (selectedClip && !findClip(selectedClip)) selectedClip = null;
  playhead = Math.min(playhead, snap.duration_frames);
  renderBin();
  renderHeads();
  updateInOut();
  if (fitMode) fit();
  drawTimeline();
  requestFrame(playhead);
}

function findClip(id) {
  for (const t of S.tracks) for (const c of t.clips) if (c.id === id) return c;
  return null;
}

// ---------- media bin ----------
function renderBin() {
  const ul = $('bin-list');
  ul.textContent = '';
  $('bin-empty').hidden = S.assets.length > 0;
  for (const a of S.assets) {
    const li = document.createElement('li');
    li.className = 'bin-item';
    const name = document.createElement('span');
    name.className = 'name';
    name.textContent = a.name;
    const meta = document.createElement('span');
    meta.className = 'meta';
    meta.textContent = `${tc(a.duration_frames)}${a.video ? ' · ' + a.video : ''}${a.has_audio ? ' · audio' : ''}`;
    li.append(name, meta);

    const status = document.createElement('span');
    status.className = 'meta';
    const row = document.createElement('div');
    row.className = 'row';
    if (a.offline) {
      status.textContent = 'File asli tidak ditemukan di lokasi semula. Pindahkan kembali file tersebut lalu buka ulang proyek.';
      status.className = 'meta error';
    } else if (a.has_video) {
      const p = a.proxy;
      if (p.state === 'completed') status.textContent = 'Proxy siap, preview memakai proxy 720p.';
      else if (p.state === 'queued') status.textContent = 'Menunggu giliran membuat proxy. Preview sementara memakai file asli.';
      else if (p.state === 'running') {
        status.textContent = `Membuat proxy ${Math.round(p.progress * 100)}%. Preview sementara memakai file asli.`;
        const bar = document.createElement('progress');
        bar.max = 1; bar.value = p.progress;
        bar.setAttribute('aria-label', `Progres proxy ${a.name}`);
        li.append(bar);
      } else if (p.state === 'failed') {
        status.textContent = p.error || 'Proxy gagal dibuat.';
        status.className = 'meta error';
        const retry = document.createElement('button');
        retry.type = 'button';
        retry.textContent = 'Coba buat proxy lagi';
        retry.addEventListener('click', () => call('retry_proxy', { assetId: a.id }));
        row.append(retry);
      }
    } else {
      status.textContent = 'Audio saja, tidak perlu proxy.';
    }
    li.append(status);
    const ins = document.createElement('button');
    ins.type = 'button';
    ins.textContent = 'Sisipkan di playhead';
    ins.title = `Sisipkan ${a.name} di ${tc(playhead)} dan geser materi setelahnya`;
    ins.disabled = a.offline;
    ins.addEventListener('click', () => call('insert_asset', { assetId: a.id, atFrame: playhead }));
    row.prepend(ins);
    li.append(row);
    ul.append(li);
  }
}

$('import-btn').addEventListener('click', async () => {
  let paths = await pick({ multiple: true, title: 'Impor media' });
  if (!paths) return;
  if (!Array.isArray(paths)) paths = [paths];
  const r = await call('import_media', { paths });
  if (r.import_errors && r.import_errors.length) {
    toast(r.import_errors.map((e) => `${e.path}: ${e.error}`).join(' | '));
  }
});

// ---------- track headers ----------
function renderHeads() {
  const h = $('tl-heads');
  h.textContent = '';
  for (const t of S.tracks) {
    const d = document.createElement('div');
    d.className = 'tl-head';
    const n = document.createElement('span');
    n.className = 'tname';
    n.textContent = t.name;
    const lock = document.createElement('button');
    lock.type = 'button';
    lock.textContent = 'Kunci';
    lock.setAttribute('aria-pressed', String(t.locked));
    lock.setAttribute('aria-label', `Kunci track ${t.name}`);
    lock.addEventListener('click', () => call('set_track', { trackId: t.id, locked: !t.locked }));
    const mute = document.createElement('button');
    mute.type = 'button';
    mute.textContent = t.kind === 'video' ? 'Sembunyi' : 'Bisu';
    mute.setAttribute('aria-pressed', String(t.muted));
    mute.setAttribute('aria-label', `${t.kind === 'video' ? 'Sembunyikan' : 'Bisukan'} track ${t.name}`);
    mute.addEventListener('click', () => call('set_track', { trackId: t.id, muted: !t.muted }));
    d.append(n, lock, mute);
    h.append(d);
  }
}

// ---------- viewer ----------
const screen = $('screen');
const sctx = screen.getContext('2d');
let inflight = false, pending = null, lastShown = -1;
const fetchMs = [], decodeMs = [];
let frameErr = null, loadingTimer = null;

function frameUrl(k) {
  return isWindows ? `http://alur.localhost/frame/${k}` : `alur://localhost/frame/${k}`;
}
function note(text) {
  const n = $('screen-note');
  n.textContent = text || '';
  n.hidden = !text;
}
function viewerNote() {
  if (frameErr) return note('Frame tidak bisa ditampilkan: ' + frameErr);
  if (S && S.duration_frames === 0) return note('Timeline masih kosong. Sisipkan media dari panel Media.');
  note('');
}
// Native viewer: the backend draws into a GPU surface under this page and
// the .screen panel is transparent; only the panel rectangle and the wanted
// frame number cross the bridge. Otherwise frames come over alur:// into the
// canvas (Linux, or when the GPU surface could not be created).
let nativeViewer = false;
function reportViewerRect() {
  const r = document.querySelector('.screen').getBoundingClientRect();
  const d = window.devicePixelRatio || 1;
  invoke('viewer_rect', { x: r.left * d, y: r.top * d, w: r.width * d, h: r.height * d, pageH: window.innerHeight * d });
}
invoke('viewer_info').then((v) => {
  nativeViewer = !!v.native;
  window.__ALUR_VIEWER = v;
  if (!nativeViewer) return;
  document.documentElement.classList.add('native');
  new ResizeObserver(reportViewerRect).observe(document.querySelector('.screen'));
  window.addEventListener('resize', reportViewerRect);
  reportViewerRect();
  if (S && S.open) requestFrame(playhead);
});
function showNative(k, t0) {
  return invoke('viewer_show', { k }).then((r) => {
    decodeMs.push(r.decode_ms);
    fetchMs.push(performance.now() - t0);
  });
}
function requestFrame(k) {
  if (!S || !S.open) return;
  if (inflight) { pending = k; return; }
  inflight = true;
  const t0 = performance.now();
  clearTimeout(loadingTimer);
  loadingTimer = setTimeout(() => note('Memuat frame ' + tc(k) + ' ...'), 300);
  const job = nativeViewer ? showNative(k, t0) : fetch(frameUrl(k)).then(async (r) => {
    if (!r.ok) throw new Error(r.headers.get('X-Error') || ('HTTP ' + r.status));
    const w = +r.headers.get('X-Width'), h = +r.headers.get('X-Height');
    const buf = await r.arrayBuffer();
    if (w && h && buf.byteLength === w * h * 4) {
      if (screen.width !== w) { screen.width = w; screen.height = h; }
      sctx.putImageData(new ImageData(new Uint8ClampedArray(buf), w, h), 0, 0);
    }
    fetchMs.push(performance.now() - t0);
    decodeMs.push(+r.headers.get('X-Decode-Ms'));
  });
  job.then(() => {
    if (playing) shownDuringPlay.add(k);
    lastShown = k;
    frameErr = null;
  }).catch((e) => { frameErr = e.message || String(e); })
    .finally(() => {
      clearTimeout(loadingTimer);
      viewerNote();
      inflight = false;
      if (pending !== null) { const p = pending; pending = null; requestFrame(p); }
    });
}

// Audio: when an output device is open, forward playback is driven by the
// samples the device has played (picture follows sound). Without audio,
// or in reverse, the wall clock drives it.
let audioOk = false, audioClock = false, audioPos = null, audioPosAt = 0, audioPolling = false;
invoke('audio_info').then((a) => {
  audioOk = !!a.ok;
  $('audio-note').textContent = a.ok ? `Audio: ${a.device}, ${a.rate / 1000} kHz` : `Audio tidak tersedia: ${a.error}`;
});
function pollAudio() {
  if (audioPolling) return;
  audioPolling = true;
  invoke('audio_pos').then((p) => { audioPos = p; audioPosAt = performance.now(); }).finally(() => { audioPolling = false; });
}

// playback: target frame follows the audio or wall clock; frames that are
// not ready in time are skipped and counted.
let playT0 = 0, playStart = 0, wanted = 0, lastTarget = -1;
const shownDuringPlay = new Set();
function play(dir) {
  if (!S || S.duration_frames === 0) return;
  if (playing === dir) return;
  playing = dir;
  playT0 = performance.now();
  playStart = playhead;
  wanted = 0; shownDuringPlay.clear(); lastTarget = -1;
  fetchMs.length = 0; decodeMs.length = 0;
  audioClock = audioOk && dir === 1;
  audioPos = null;
  if (audioClock) invoke('audio_play', { fromFrame: playhead }).catch((e) => { audioClock = false; toast(String(e)); });
  $('play').innerHTML = '&#10074;&#10074;';
  $('play').setAttribute('aria-label', 'Jeda');
  requestAnimationFrame(tick);
}
function stop() {
  if (!playing) return;
  playing = 0;
  if (audioClock) invoke('audio_stop');
  $('play').innerHTML = '&#9654;';
  $('play').setAttribute('aria-label', 'Putar');
  const pq = (arr, p) => { const s = [...arr].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.round((s.length - 1) * p))] : null; };
  const q = (p) => pq(fetchMs, p);
  invoke('report_metrics', { m: { kind: 'playback', wanted, shown: shownDuringPlay.size, dropped: wanted - shownDuringPlay.size, native: nativeViewer, width: nativeViewer ? 1280 : screen.width, height: nativeViewer ? 720 : screen.height, fetch_ms_p50: q(0.5), fetch_ms_p95: q(0.95), engine_ms_p50: pq(decodeMs, 0.5), engine_ms_p95: pq(decodeMs, 0.95), audio_clock: audioClock, audio_underruns: audioPos ? audioPos.underruns : null } });
}
function tick() {
  if (!playing) return;
  let target;
  if (audioClock) {
    pollAudio();
    // until the device has started, hold the first frame. The device
    // position arrives in callback-sized steps; between reports it is
    // extrapolated at the frame rate so frames are asked for evenly.
    target = audioPos && audioPos.running
      ? Math.floor(audioPos.frame + (performance.now() - audioPosAt) / 1000 * fpsNum())
      : playStart;
  } else {
    const elapsed = (performance.now() - playT0) / 1000;
    target = playStart + playing * Math.floor(elapsed * fpsNum());
  }
  if (target >= S.duration_frames || target < 0) {
    playhead = Math.max(0, Math.min(S.duration_frames - 1, target));
    stop();
    drawTimeline();
    return;
  }
  if (target !== lastTarget) { wanted += 1; lastTarget = target; }
  playhead = target;
  $('timecode').textContent = tc(playhead);
  if (!inflight) requestFrame(target);
  drawTimeline();
  requestAnimationFrame(tick);
}

function seek(k) {
  if (!S) return;
  playhead = Math.max(0, Math.min(Math.max(0, S.duration_frames - 1), k));
  $('timecode').textContent = tc(playhead);
  drawTimeline();
  requestFrame(playhead);
  renderBinTitles();
}
function renderBinTitles() {
  for (const b of document.querySelectorAll('.bin-item button')) {
    if (b.textContent === 'Sisipkan di playhead') b.title = b.title.replace(/di \d\d:\d\d:\d\d:\d\d/, 'di ' + tc(playhead));
  }
}

$('play').addEventListener('click', () => (playing ? stop() : play(1)));
$('step-back').addEventListener('click', () => { stop(); seek(playhead - 1); });
$('step-fwd').addEventListener('click', () => { stop(); seek(playhead + 1); });

// ---------- timeline ----------
const tl = $('tl');
const RULER = 24, ROW = 56;
function fit() {
  const w = tl.clientWidth || 800;
  pxPerFrame = S && S.duration_frames > 0 ? (w - 20) / S.duration_frames : 1;
  scrollFrame = 0;
  updateScroll();
}
function updateScroll() {
  const vis = (tl.clientWidth || 800) / pxPerFrame;
  const max = Math.max(0, (S ? S.duration_frames : 0) - vis);
  const sc = $('tl-scroll');
  sc.max = String(Math.ceil(max));
  scrollFrame = Math.min(scrollFrame, max);
  sc.value = String(Math.floor(scrollFrame));
  sc.disabled = max <= 0;
}
function zoom(f) {
  fitMode = false;
  const center = playhead;
  pxPerFrame = Math.max(0.02, Math.min(40, pxPerFrame * f));
  const vis = tl.clientWidth / pxPerFrame;
  scrollFrame = Math.max(0, center - vis / 2);
  updateScroll();
  drawTimeline();
}
$('zoom-in').addEventListener('click', () => zoom(1.6));
$('zoom-out').addEventListener('click', () => zoom(1 / 1.6));
$('zoom-fit').addEventListener('click', () => { fitMode = true; fit(); drawTimeline(); });
$('tl-scroll').addEventListener('input', (e) => { scrollFrame = +e.target.value; drawTimeline(); });

function drawTimeline() {
  if (!S || !S.open) return;
  const dpr = window.devicePixelRatio || 1;
  const w = tl.clientWidth, h = tl.clientHeight;
  if (tl.width !== w * dpr || tl.height !== h * dpr) { tl.width = w * dpr; tl.height = h * dpr; }
  const c = tl.getContext('2d');
  c.setTransform(dpr, 0, 0, dpr, 0, 0);
  c.clearRect(0, 0, w, h);
  const x = (f) => (f - scrollFrame) * pxPerFrame;
  const css = getComputedStyle(document.documentElement);
  const col = (n) => css.getPropertyValue(n).trim();
  // ruler
  c.fillStyle = col('--panel-2');
  c.fillRect(0, 0, w, RULER);
  c.fillStyle = col('--muted');
  c.font = '11px system-ui, sans-serif';
  const fps = fpsNum();
  const steps = [1, 5, 10, 25, 50, 125, 250, 750, 1500, 4500, 9000];
  const minPx = 90;
  const step = steps.find((s) => s * pxPerFrame >= minPx) || 9000;
  const first = Math.floor(scrollFrame / step) * step;
  for (let f = first; x(f) < w; f += step) {
    c.fillRect(x(f), RULER - 8, 1, 8);
    c.fillText(tc(f), x(f) + 3, 14);
  }
  // in/out range
  if (markIn !== null || markOut !== null) {
    const a = markIn ?? 0, b = markOut ?? S.duration_frames;
    c.fillStyle = 'rgba(240,179,74,0.16)';
    c.fillRect(x(a), RULER, (b - a) * pxPerFrame, h - RULER);
    c.fillStyle = col('--accent');
    if (markIn !== null) c.fillRect(x(markIn), 0, 2, h);
    if (markOut !== null) c.fillRect(x(markOut) - 2, 0, 2, h);
  }
  // tracks
  S.tracks.forEach((t, i) => {
    const y = RULER + i * ROW;
    c.fillStyle = col('--line');
    c.fillRect(0, y + ROW - 1, w, 1);
    for (const cl of t.clips) {
      const x0 = x(cl.start), cw = cl.frames * pxPerFrame;
      if (x0 > w || x0 + cw < 0) continue; // draw only the visible range
      c.fillStyle = t.kind === 'video' ? col('--clip-v') : col('--clip-a');
      c.globalAlpha = t.muted ? 0.45 : 1;
      c.fillRect(x0 + 1, y + 4, Math.max(1, cw - 2), ROW - 9);
      c.globalAlpha = 1;
      if (cl.id === selectedClip) {
        c.strokeStyle = col('--text');
        c.lineWidth = 2;
        c.strokeRect(x0 + 2, y + 5, Math.max(1, cw - 4), ROW - 11);
      }
      if (cw > 40) {
        c.fillStyle = col('--text');
        c.save();
        c.beginPath();
        c.rect(x0 + 1, y + 4, cw - 2, ROW - 9);
        c.clip();
        c.fillText(cl.name, x0 + 6, y + 20);
        c.restore();
      }
    }
    if (t.locked) {
      c.fillStyle = 'rgba(0,0,0,0.35)';
      c.fillRect(0, y, w, ROW - 1);
    }
  });
  if (S.duration_frames === 0) {
    c.fillStyle = col('--muted');
    c.font = '13px system-ui, sans-serif';
    c.fillText('Timeline kosong. Pilih media di panel kiri lalu tekan "Sisipkan di playhead".', 12, RULER + 34);
  }
  // playhead
  c.fillStyle = col('--accent');
  c.fillRect(x(playhead), 0, 2, h);
}

function frameAtX(px) { return Math.round(px / pxPerFrame + scrollFrame); }
tl.addEventListener('mousedown', (e) => {
  if (!S) return;
  const r = tl.getBoundingClientRect();
  const px = e.clientX - r.left, py = e.clientY - r.top;
  const f = frameAtX(px);
  stop();
  const ti = Math.floor((py - RULER) / ROW);
  selectedClip = null;
  if (py > RULER && S.tracks[ti]) {
    const cl = S.tracks[ti].clips.find((c) => f >= c.start && f < c.start + c.frames);
    if (cl) selectedClip = cl.id;
  }
  $('del-clip-btn').disabled = !selectedClip;
  seek(f);
  tl.focus();
});
new ResizeObserver(() => { if (fitMode) fit(); else updateScroll(); drawTimeline(); }).observe($('tl-wrap'));

// ---------- edit commands ----------
function updateInOut() {
  const ok = markIn !== null && markOut !== null && markOut > markIn;
  $('ripple-btn').disabled = !ok;
  $('ripple-btn').title = ok ? 'Hapus rentang In sampai Out dan rapatkan (Shift+Delete)' : 'Tandai In dan Out dulu (I lalu O)';
  $('inout').textContent = (markIn !== null ? 'In ' + tc(markIn) : 'In belum ditandai') + ' · ' + (markOut !== null ? 'Out ' + tc(markOut) : 'Out belum ditandai');
  $('del-clip-btn').disabled = !selectedClip;
  $('sel-hint').hidden = !selectedClip;
}
function setIn() { markIn = playhead; if (markOut !== null && markOut <= markIn) markOut = null; updateInOut(); drawTimeline(); }
function setOut() { markOut = playhead; if (markIn !== null && markIn >= markOut) markIn = null; updateInOut(); drawTimeline(); }
async function rippleInOut() {
  if (markIn === null || markOut === null) return;
  await call('ripple_delete', { inFrame: markIn, outFrame: markOut });
  playhead = markIn; markIn = markOut = null; updateInOut(); seek(playhead);
}
// keyboard selection: the clip under the playhead on the first video
// (ArrowUp) or first audio (ArrowDown) track
function selectAtPlayhead(kind) {
  const t = S.tracks.find((x) => x.kind === kind);
  const cl = t && t.clips.find((c) => playhead >= c.start && playhead < c.start + c.frames);
  selectedClip = cl ? cl.id : null;
  if (!cl) toast('Tidak ada klip ' + (kind === 'video' ? 'video' : 'audio') + ' di playhead.');
  updateInOut(); drawTimeline();
}
async function trimSelected(op, frames) {
  if (!selectedClip) { toast('Pilih klip dulu: klik klip, atau Panah atas/bawah untuk klip di playhead.'); return; }
  await call('trim_clip', { op, clipId: selectedClip, frames });
  seek(playhead);
}
async function deleteSelected(ripple) {
  if (!selectedClip) return;
  await call('delete_clip', { clipId: selectedClip, ripple });
  selectedClip = null; updateInOut();
}
$('blade-btn').addEventListener('click', () => call('blade', { atFrame: playhead }));
$('in-btn').addEventListener('click', setIn);
$('out-btn').addEventListener('click', setOut);
$('ripple-btn').addEventListener('click', rippleInOut);
$('del-clip-btn').addEventListener('click', () => deleteSelected(false));
$('undo-btn').addEventListener('click', () => call('undo'));
$('redo-btn').addEventListener('click', () => call('redo'));

// ---------- keyboard ----------
document.addEventListener('keydown', (e) => {
  if (!S || !S.open) return;
  const tag = (e.target.tagName || '').toLowerCase();
  if (tag === 'input' || tag === 'textarea') return;
  const mod = e.ctrlKey || e.metaKey;
  const k = e.key;
  // Space/Enter on a focused button keep their native meaning
  if (tag === 'button' && (k === ' ' || k === 'Enter')) return;
  let handled = true;
  if (mod && k.toLowerCase() === 'z' && e.shiftKey) call('redo');
  else if (mod && k.toLowerCase() === 'z') call('undo');
  else if (mod && k.toLowerCase() === 's') call('save');
  else if (mod) handled = false;
  else if (k === ' ') (playing ? stop() : play(1));
  else if (k === 'l' || k === 'L') play(1);
  else if (k === 'k' || k === 'K') stop();
  else if (k === 'j' || k === 'J') play(-1);
  else if (k === 'ArrowRight') { stop(); seek(playhead + (e.shiftKey ? Math.round(fpsNum()) : 1)); }
  else if (k === 'ArrowLeft') { stop(); seek(playhead - (e.shiftKey ? Math.round(fpsNum()) : 1)); }
  else if (k === 'Home') { stop(); seek(0); }
  else if (k === 'End') { stop(); seek(S.duration_frames - 1); }
  else if (k === 'i' || k === 'I') setIn();
  else if (k === 'o' || k === 'O') setOut();
  else if (k === 'b' || k === 'B') call('blade', { atFrame: playhead });
  else if (k === 'Delete' || k === 'Backspace') {
    if (e.shiftKey && markIn !== null && markOut !== null) rippleInOut();
    else if (selectedClip) deleteSelected(e.shiftKey);
    else handled = false;
  }
  else if (k === 'ArrowUp') selectAtPlayhead('video');
  else if (k === 'ArrowDown') selectAtPlayhead('audio');
  else if (e.code === 'Comma' || e.code === 'Period') {
    const n = (e.code === 'Comma' ? -1 : 1) * (e.shiftKey ? 10 : 1);
    trimSelected(e.altKey ? 'slip' : 'slide', n);
  }
  else if (e.code === 'BracketLeft' || e.code === 'BracketRight') trimSelected('roll', (e.code === 'BracketLeft' ? -1 : 1) * (e.shiftKey ? 10 : 1));
  else if (k === '+' || k === '=') zoom(1.6);
  else if (k === '-') zoom(1 / 1.6);
  else if (k === '0') { fitMode = true; fit(); drawTimeline(); }
  else if (k === 'Escape') { markIn = markOut = null; selectedClip = null; updateInOut(); drawTimeline(); }
  else handled = false;
  if (handled) e.preventDefault();
});

// ---------- boot ----------
T.event.listen('state', (ev) => apply(ev.payload));
invoke('get_state').then(apply);
