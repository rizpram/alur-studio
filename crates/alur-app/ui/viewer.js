// Program viewer, playback clock, preview audio and the master meter.
'use strict';

const screenCanvas = $('screen');
const sctx = screenCanvas.getContext('2d');
let inflight = false, pending = null;
const fetchMs = [], decodeMs = [];
let frameErr = null, loadingTimer = null;

function note(text) {
  const n = $('screen-note');
  n.textContent = text || '';
  n.hidden = !text;
}
function viewerNote() {
  if (frameErr) return note('Frame tidak bisa ditampilkan: ' + frameErr);
  if (S && S.duration_frames === 0) return note('Timeline masih kosong. Pilih media di panel kiri, lalu Sisipkan.');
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
// Both run from boot() in app.js, when the engine has opened its devices.
async function startViewer() {
  const v = await invoke('viewer_info');
  nativeViewer = !!v.native;
  window.__ALUR_VIEWER = v;
  if (!nativeViewer) return;
  document.documentElement.classList.add('native');
  new ResizeObserver(reportViewerRect).observe(document.querySelector('.screen'));
  window.addEventListener('resize', reportViewerRect);
  reportViewerRect();
}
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
  loadingTimer = setTimeout(() => note('Memuat frame ' + tc(k)), 300);
  const job = nativeViewer ? showNative(k, t0) : fetch(alurUrl('frame/' + k)).then(async (r) => {
    if (!r.ok) throw new Error(r.headers.get('X-Error') || ('HTTP ' + r.status));
    const w = +r.headers.get('X-Width'), h = +r.headers.get('X-Height');
    const buf = await r.arrayBuffer();
    if (w && h && buf.byteLength === w * h * 4) {
      if (screenCanvas.width !== w || screenCanvas.height !== h) { screenCanvas.width = w; screenCanvas.height = h; }
      sctx.putImageData(new ImageData(new Uint8ClampedArray(buf), w, h), 0, 0);
    }
    fetchMs.push(performance.now() - t0);
    decodeMs.push(+r.headers.get('X-Decode-Ms'));
  });
  job.then(() => {
    if (playing) shownDuringPlay.add(k);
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
async function startAudio() {
  const a = await invoke('audio_info');
  audioOk = !!a.ok;
  $('audio-note').textContent = a.ok ? `Audio: ${a.device}, ${a.rate / 1000} kHz` : `Audio tidak tersedia: ${a.error}`;
}
function pollAudio() {
  if (audioPolling) return;
  audioPolling = true;
  invoke('audio_pos').then((p) => {
    audioPos = p;
    audioPosAt = performance.now();
    if (playing && p.levels) meterLevels(p.levels);
  }).finally(() => { audioPolling = false; });
}

// Master meter, -60 to 0 dBFS, left and right. The bars fall 20 dB per
// second; the lines hold the loudest level of this playback.
function clearMeters(holdToo) {
  for (const m of meterCh.values()) { m.db = [-Infinity, -Infinity]; if (holdToo) m.hold = [-Infinity, -Infinity]; }
  drawStripMeters();
  drawMeter();
}
function drawMeter() {
  const m = meterCh.get('master'), hold = m ? Math.max(...m.hold) : -Infinity;
  drawBars($('meter-bars'), m, (db) => (db + 60) / 60);
  $('meter-text').textContent = hold > -60 ? `${comma(hold)} dB` : 'Stereo';
  $('meter').setAttribute('aria-label', hold > -60 ? `Meter master stereo, puncak ${comma(hold)} dB` : 'Meter master stereo');
}
onResize($('meter-bars'), () => { if (S && S.open) drawMeter(); });

// In to Out, or the whole timeline, over and over.
let loop = false;
function setLoop(on) { loop = on; $('loop-btn').setAttribute('aria-pressed', String(on)); }
$('loop-btn').addEventListener('click', () => { setLoop(!loop); saveLayout(); });

// playback: target frame follows the audio or wall clock; frames that are
// not ready in time are skipped and counted.
let playT0 = 0, playStart = 0, wanted = 0, lastTarget = -1;
const shownDuringPlay = new Set();
const PLAY = 'M4 2.5v11L13 8z', PAUSE = 'M4 3h3v10H4zM9 3h3v10H9z';
function play(dir) {
  if (!S || S.duration_frames === 0) return;
  if (playing === dir) return;
  if (playing) stop();
  if (dir === 1 && (playhead >= S.duration_frames - 1 || (loop && playhead >= workRange()[1]))) { playhead = loop ? workRange()[0] : 0; }
  playing = dir;
  playT0 = performance.now();
  playStart = playhead;
  wanted = 0; shownDuringPlay.clear(); lastTarget = -1;
  fetchMs.length = 0; decodeMs.length = 0;
  clearMeters(true);
  audioClock = audioOk && dir === 1;
  audioPos = null;
  if (audioClock) invoke('audio_play', { fromFrame: playhead }).catch((e) => { audioClock = false; toast(String(e)); });
  $('play-shape').setAttribute('d', PAUSE);
  $('play').setAttribute('aria-label', 'Jeda');
  requestAnimationFrame(tick);
}
function stop() {
  if (!playing) return;
  playing = 0;
  if (audioClock) invoke('audio_stop');
  clearMeters(false);
  $('play-shape').setAttribute('d', PLAY);
  $('play').setAttribute('aria-label', 'Putar');
  playheadMoved();
  drawTimeline(); // film strips load only while stopped
  const pq = (arr, p) => { const s = [...arr].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.round((s.length - 1) * p))] : null; };
  const px = 720 / Math.min(...S.size);
  invoke('report_metrics', { m: { kind: 'playback', wanted, shown: shownDuringPlay.size, dropped: wanted - shownDuringPlay.size, native: nativeViewer, width: nativeViewer ? Math.round(S.size[0] * px) : screenCanvas.width, height: nativeViewer ? Math.round(S.size[1] * px) : screenCanvas.height, fetch_ms_p50: pq(fetchMs, 0.5), fetch_ms_p95: pq(fetchMs, 0.95), engine_ms_p50: pq(decodeMs, 0.5), engine_ms_p95: pq(decodeMs, 0.95), audio_clock: audioClock, audio_underruns: audioPos ? audioPos.underruns : null, meter_peak_db: ((h) => (Number.isFinite(h) ? h : null))(Math.max(-Infinity, ...((meterCh.get('master') || {}).hold || []))) } });
}
function tick() {
  if (!playing) return;
  let next;
  if (audioClock) {
    pollAudio();
    // until the device has started, hold the first frame. The device
    // position arrives in callback-sized steps; between reports it is
    // extrapolated at the frame rate so frames are asked for evenly.
    next = audioPos && audioPos.running
      ? Math.floor(audioPos.frame + (performance.now() - audioPosAt) / 1000 * fpsNum())
      : playStart;
  } else {
    const elapsed = (performance.now() - playT0) / 1000;
    next = playStart + playing * Math.floor(elapsed * fpsNum());
  }
  const [from, to] = workRange();
  if (loop && playing === 1 && playStart < to && next >= to) {
    stop();
    seek(from);
    play(1);
    return;
  }
  if (next >= S.duration_frames || next < 0) {
    stop();
    seek(next);
    return;
  }
  if (next !== lastTarget) { wanted += 1; lastTarget = next; }
  playhead = next;
  $('timecode').textContent = tc(playhead);
  if (!inflight) requestFrame(next);
  queueTimeline();
  playheadMoved();
  requestAnimationFrame(tick);
}

function seek(k) {
  if (!S) return;
  playhead = Math.max(0, Math.min(Math.max(0, S.duration_frames - 1), k));
  $('timecode').textContent = tc(playhead);
  drawTimeline();
  requestFrame(playhead);
  playheadMoved();
  saveLayout();
}

$('play').addEventListener('click', () => (playing ? stop() : play(1)));
$('quality-btn').addEventListener('click', async () => {
  stop();
  if (await call('set_preview_original', { original: !S.preview_original })) requestFrame(playhead);
});
$('step-back').addEventListener('click', () => { stop(); seek(playhead - 1); });
$('step-fwd').addEventListener('click', () => { stop(); seek(playhead + 1); });
$('go-start').addEventListener('click', () => { stop(); seek(0); });
$('go-end').addEventListener('click', () => { stop(); seek(S.duration_frames - 1); });
