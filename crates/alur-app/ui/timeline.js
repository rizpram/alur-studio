// Timeline: layout, drawing, track heads and pointer editing.
'use strict';

const tl = $('tl'), tlBody = $('tl-body');
const RULER = 22, STORY = 24, ADD_ROW = 28;
const PX_MIN = 0.002, PX_MAX = 40;
let pxPerFrame = 1, scrollFrame = 0, fitMode = true;

const css = getComputedStyle(document.documentElement);
const COL = Object.fromEntries(['gap', 'panel', 'panel-2', 'lane', 'line', 'text', 'muted', 'accent', 'accent-text', 'on-accent', 'play', 'on-play', 'select', 'danger', 'warn', 'ok', 'clip-video', 'clip-title', 'clip-audio', 'wave', 'clip-music', 'wave-music', 'clip-ambience', 'wave-ambience']
  .map((n) => [n, css.getPropertyValue('--' + n).trim()]));
const FONT = '12px "Noto Sans SemiCondensed"', FONT_BOLD = '600 ' + FONT;

// ---------- layout ----------
// Rows from top to bottom: subtitles when there are any, video tracks with
// the topmost first, then audio. Heights keep the ratios from DESIGN.md and
// stretch to the panel; when even 80 % does not fit, the panel scrolls.
let rows = [], tlHeight = 0;
function layout() {
  let list = [];
  if (S.subtitles.length && ws !== 'multicam' && ws !== 'mix') list.push({ subs: true, w: 26 });
  const video = S.tracks.filter((t) => t.kind === 'video');
  const audio = S.tracks.filter((t) => t.kind === 'audio');
  [...video].reverse().forEach((t) => list.push({ track: t, w: t === video[0] ? 72 : 46 }));
  audio.forEach((t, i) => list.push({ track: t, w: i === 0 ? 58 : 40 }));
  // the other screens show only the rows their work needs
  const main = video.find((t) => t.clips.length) || video[0], rowOf = (t) => list.find((r) => r.track === t);
  if (ws === 'mix') list = list.filter((r) => r.track.kind === 'audio');
  if (ws === 'deliver') list = list.filter((r) => r.subs || r.track === main);
  if (ws === 'story') list = list.filter((r) => r.subs || r.track === main || r.track === audio[0]);
  if (ws === 'multicam') list = [...(angleRows() || [rowOf(main)]), rowOf(audio[0])].filter(Boolean);
  const addRow = ws === 'edit' ? ADD_ROW : 0;
  const free = tlBody.clientHeight - RULER - STORY - addRow;
  const total = list.reduce((a, r) => a + r.w, 0) || 1;
  const k = Math.max(0.8, Math.min(ws === 'mix' ? 3 : 1.7, free / total));
  let y = RULER + STORY;
  for (const r of list) { r.y = y; r.h = Math.floor(r.w * k); y += r.h; }
  rows = list;
  tlHeight = Math.max(y + addRow, tlBody.clientHeight);
  tl.style.height = tlHeight + 'px';
  $('tl-heads').style.height = tlHeight + 'px';
}
const xOf = (f) => (f - scrollFrame) * pxPerFrame;
const frameAtX = (px) => Math.round(px / pxPerFrame + scrollFrame);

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
  scrollFrame = Math.max(0, Math.min(scrollFrame, max));
  sc.value = String(Math.floor(scrollFrame));
  sc.disabled = max <= 0;
  $('zoom-range').value = String(100 * Math.log(pxPerFrame / PX_MIN) / Math.log(PX_MAX / PX_MIN));
}
function zoom(f, anchor = playhead) {
  fitMode = false;
  const px = Math.max(0, Math.min(tl.clientWidth, xOf(anchor)));
  pxPerFrame = Math.max(PX_MIN, Math.min(PX_MAX, pxPerFrame * f));
  scrollFrame = anchor - px / pxPerFrame;
  updateScroll();
  drawTimeline();
  saveLayout();
}
function zoomFit() { fitMode = true; fit(); drawTimeline(); saveLayout(); }
$('zoom-in').addEventListener('click', () => zoom(1.6));
$('zoom-out').addEventListener('click', () => zoom(1 / 1.6));
$('zoom-range').addEventListener('input', (e) => zoom(PX_MIN * (PX_MAX / PX_MIN) ** (e.target.value / 100) / pxPerFrame));
$('zoom-fit').addEventListener('click', zoomFit);
$('tl-scroll').addEventListener('input', (e) => { fitMode = false; scrollFrame = +e.target.value; drawTimeline(); saveLayout(); });
tl.addEventListener('wheel', (e) => {
  if (!S) return;
  if (e.ctrlKey || e.metaKey) {
    e.preventDefault();
    zoom(Math.exp(-e.deltaY * 0.004), frameAtX(e.offsetX));
  } else if (e.deltaX || e.shiftKey) {
    e.preventDefault();
    fitMode = false;
    scrollFrame += (e.deltaX || e.deltaY) / pxPerFrame;
    updateScroll();
    drawTimeline();
  }
}, { passive: false });

// ---------- thumbnails and waveforms ----------
// Loaded one at a time so a long timeline does not start dozens of
// decoders; `null` marks a picture that could not be made.
const thumbs = new Map(), peaks = new Map();
const wantedMedia = [], filmWant = [];
let mediaBusy = false;
function wantMedia(map, key, url, decode) {
  if (map.has(key)) return map.get(key);
  map.set(key, undefined);
  wantedMedia.push({ map, key, url, decode });
  pumpMedia();
  return undefined;
}
async function pumpMedia() {
  if (mediaBusy) return;
  mediaBusy = true;
  while (wantedMedia.length || (filmWant.length && !playing)) {
    const strip = !wantedMedia.length, j = wantedMedia.shift() || filmWant.shift();
    try {
      const r = await fetch(alurUrl(j.url));
      if (!r.ok) throw new Error(r.headers.get('X-Error') || String(r.status));
      j.map.set(j.key, j.decode(await r.arrayBuffer()));
    } catch (e) {
      j.map.set(j.key, null);
    }
    drawTimeline();
    if (strip) continue;
    renderBinThumbs();
    renderWaitingThumbs();
  }
  mediaBusy = false;
}
function decodeThumb(buf) {
  const c = document.createElement('canvas');
  c.width = 160; c.height = 90;
  c.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(buf), 160, 90), 0, 0);
  return c;
}
function thumb(asset, frame) { return wantMedia(thumbs, asset + '/' + frame, `thumb/${asset}/${frame}`, decodeThumb); }
function wave(asset) { return wantMedia(peaks, asset, `peaks/${asset}`, (b) => new Uint8Array(b)); }
function forgetMedia() { thumbs.clear(); peaks.clear(); wantedMedia.length = filmWant.length = 0; }
// A picture along a clip. Until it is there, the nearest one already loaded
// stands in; pictures scrolled out of view are dropped from the queue.
function film(asset, frame) {
  const key = `${asset}/${frame}`;
  if (thumbs.has(key)) return thumbs.get(key);
  if (!filmWant.some((j) => j.key === key)) filmWant.push({ map: thumbs, key, url: 'thumb/' + key, decode: decodeThumb });
  return undefined;
}

// ---------- drawing ----------
function label(c, text, x, y, maxW, color) {
  if (maxW < 14) return;
  let s = text;
  if (c.measureText(s).width > maxW) {
    let n = s.length;
    while (n > 1 && c.measureText(s.slice(0, n) + '…').width > maxW) n -= 1;
    s = s.slice(0, n) + '…';
  }
  c.fillStyle = color || COL.text;
  c.fillText(s, x, y);
}
function box(c, x, y, w, h, r = 4) { c.beginPath(); c.roundRect(x, y, Math.max(1, w), h, Math.max(0, Math.min(r, w / 2))); }
// Sound is coloured by what the track holds, read from its name.
function soundColor(t) {
  if (/musik|music|bgm|lagu/i.test(t.name)) return ['clip-music', 'wave-music'];
  if (/suasana|ambien|atmos|sfx|efek/i.test(t.name)) return ['clip-ambience', 'wave-ambience'];
  return ['clip-audio', 'wave'];
}
function drawFilm(c, cl, x0, x1, y, h, w) {
  const iw = h * 16 / 9, fps = fpsNum(), head = thumb(cl.thumb.asset, cl.thumb.frame);
  const grid = Math.max(1, Math.round(2 ** Math.ceil(Math.log2(iw / pxPerFrame / fps)) * fps));
  for (let x = x0 + Math.max(0, Math.floor(-x0 / iw)) * iw; x < Math.min(x1, w); x += iw) {
    const at = (x - x0) / pxPerFrame, src = Math.max(0, cl.source_in + sourceOffset(cl, at));
    const im = x === x0 || cl.compound || !cl.speed ? head : film(cl.asset_id, Math.floor(src / grid) * grid) || head;
    if (im) c.drawImage(im, x, y, iw, h);
    c.fillStyle = COL.gap; c.globalAlpha *= 0.5; c.fillRect(x, y, 1, h); c.globalAlpha *= 2;
  }
}
function drawPadlock(c, x, y) {
  c.fillStyle = COL.text;
  c.fillRect(x, y + 4, 9, 7);
  c.strokeStyle = COL.text; c.lineWidth = 1.5;
  c.beginPath(); c.arc(x + 4.5, y + 4, 2.7, Math.PI, 0); c.stroke();
}
function drawWave(c, cl, x0, x1, y, h, w, color) {
  const p = wave(cl.asset_id);
  if (!p || !cl.speed) return;
  const perFrame = 50 / fpsNum(), gain = Math.pow(10, cl.gain_db / 20);
  const mid = y + h / 2, amp = h / 2 - 2;
  c.fillStyle = COL[color];
  c.beginPath();
  for (let px = Math.max(0, Math.floor(x0)); px < Math.min(w, x1); px += 1) {
    const from = px / pxPerFrame + scrollFrame - cl.start;
    const src = cl.source_in + sourceOffset(cl, from), next = cl.source_in + sourceOffset(cl, from + 1 / pxPerFrame);
    const f0 = Math.min(src, next) * perFrame, f1 = Math.max(src, next) * perFrame;
    let m = 0;
    for (let i = Math.max(0, Math.floor(f0)), n = Math.max(i + 1, Math.ceil(f1)); i < n && i < p.length; i += 1) if (p[i] > m) m = p[i];
    const at = px / pxPerFrame + scrollFrame - cl.start;
    const fade = Math.min(1, cl.fade_in ? at / cl.fade_in : 1, cl.fade_out ? (cl.frames - at) / cl.fade_out : 1);
    const a = Math.max(0.5, Math.min(1, m / 255 * gain * Math.max(0, fade)) * amp);
    c.rect(px, mid - a, 1, 2 * a);
  }
  c.fill();
}
function drawClip(c, t, cl, r, w) {
  const x0 = xOf(cl.start), cw = cl.frames * pxPerFrame, x1 = x0 + cw;
  if (x0 > w || x1 < 0) return; // draw only the visible range
  const y = r.y, h = r.h - 1, bw = Math.max(1, cw - 1);
  const isVideo = t.kind === 'video';
  c.save();
  box(c, x0, y, bw, h); c.clip();
  const alpha = t.muted ? 0.45 : 1;
  c.globalAlpha = alpha;
  if (cl.offline) {
    c.setLineDash([4, 3]); c.strokeStyle = COL.danger; c.lineWidth = 1;
    c.strokeRect(x0 + 0.5, y + 0.5, bw - 1, h - 1);
    c.setLineDash([]);
    label(c, 'File pindah', x0 + 6, y + 14, bw - 10, COL.danger);
    if (h > 34) label(c, cl.name, x0 + 6, y + 29, bw - 10, COL.muted);
    c.restore();
    return;
  }
  const [ground, wave_] = isVideo ? ['clip-video'] : soundColor(t);
  c.fillStyle = COL[ground];
  c.fillRect(x0, y, bw, h);
  // the name sits on a strip of its own, above the pictures or the wave
  const bar = h > 30 ? 16 : 0;
  if (isVideo && cl.thumb && cw > 12) drawFilm(c, cl, x0, x1, y + bar, h - bar, w);
  if (!isVideo && !cl.compound) drawWave(c, cl, x0, x1, y + bar, h - bar, w, wave_);
  // a name whose start is scrolled away moves along with the view
  const tx = Math.max(x0, 0) + 6;
  const room = x1 - tx - 6;
  const pace = cl.ramp.length ? `${rampPercent(cl, 0)}% ke ${rampPercent(cl, cl.frames)}%`.replaceAll('.', ',') : cl.speed === 0 ? 'Gambar diam' : cl.speed !== 1 ? `${+(Math.abs(cl.speed) * 100).toFixed(1)}%${cl.speed < 0 ? ' mundur' : ''}`.replace('.', ',') : '';
  const name = [cl.name, pace, cl.compound && `Compound, ${cl.compound} klip`].filter(Boolean).join(', ');
  if (!bar && room > 14) {
    c.fillStyle = COL[ground];
    c.fillRect(tx - 6, y, Math.min(room, c.measureText(name).width) + 12, 16);
  }
  if (cl.dissolve) {
    // a wedge at the cut: the previous picture still shows here
    c.fillStyle = COL.gap; c.globalAlpha = 0.6;
    c.beginPath(); c.moveTo(x0, y); c.lineTo(x0 + cl.dissolve * pxPerFrame, y); c.lineTo(x0, y + h); c.fill();
    c.globalAlpha = alpha;
  }
  if (cl.fade_in || cl.fade_out) {
    c.strokeStyle = COL.text; c.lineWidth = 1;
    c.beginPath();
    if (cl.fade_in) { c.moveTo(x0, y + h); c.lineTo(x0 + cl.fade_in * pxPerFrame, y); }
    if (cl.fade_out) { c.moveTo(x1 - cl.fade_out * pxPerFrame, y); c.lineTo(x1, y + h); }
    c.stroke();
  }
  if (isVideo) {
    c.fillStyle = COL.text;
    for (const k of cl.keys) {
      const x = xOf(k.at), m = y + h - 7;
      c.beginPath(); c.moveTo(x, m - 4); c.lineTo(x + 4, m); c.lineTo(x, m + 4); c.lineTo(x - 4, m); c.fill();
    }
  }
  label(c, name, tx, y + 12, room);
  if (isVideo && h > 44 && room > 60 && lockOver(cl.start, cl.start + cl.frames)) {
    c.fillStyle = COL.panel; box(c, tx - 2, y + h - 21, Math.min(room, 72), 18); c.fill();
    drawPadlock(c, tx + 3, y + h - 18);
    label(c, 'Terkunci', tx + 17, y + h - 8, room - 20);
  }
  c.restore();
}
function drawStory(c, w) {
  c.font = FONT;
  c.fillStyle = COL.panel; c.fillRect(0, RULER, w, STORY);
  S.story.forEach((b, i) => {
    const end = i + 1 < S.story.length ? S.story[i + 1].start : Math.max(S.duration_frames, b.start);
    const x0 = xOf(b.start), x1 = xOf(end);
    if (x0 > w || x1 < 0) return;
    const here = playhead >= b.start && playhead < end;
    c.save(); box(c, x0 + 1, RULER + 2, x1 - x0 - 2, STORY - 4); c.clip();
    c.fillStyle = COL[here ? 'accent' : 'clip-title']; c.fillRect(x0, RULER, x1 - x0, STORY);
    c.font = FONT_BOLD; c.fillStyle = COL['on-accent']; c.fillText(String(i + 1), x0 + 8, RULER + 16);
    c.font = FONT;
    label(c, b.title, x0 + 22, RULER + 16, x1 - x0 - 28);
    c.restore();
  });
  if (!S.story.length && S.duration_frames) label(c, 'Belum ada bagian cerita. Tekan M di awal setiap bagian.', 8, RULER + 16, w - 16, COL.muted);
  c.fillStyle = COL.gap; c.fillRect(0, RULER + STORY - 1, w, 1);
}
// Proposed cuts, dashed until they are applied.
function drawPauses(c, w) {
  if ((ws !== 'story' && ws !== 'multicam') || !pauses || pausesFor !== S.revision) return;
  c.lineWidth = 1; c.setLineDash([4, 3]);
  for (const p of pauses.slices) {
    const x = xOf(p.start), pw = (p.end - p.start) * pxPerFrame;
    if (x > w || x + pw < 0) continue;
    if (p.on) {
      c.fillStyle = 'rgba(0,0,0,0.5)'; c.fillRect(x, RULER + STORY, pw, tlHeight);
      c.save(); c.beginPath(); c.rect(x, RULER + STORY, pw, tlHeight); c.clip();
      c.setLineDash([]); c.strokeStyle = COL.warn; c.globalAlpha = 0.55; c.beginPath();
      for (let q = Math.max(x, 0) - tlHeight; q < Math.min(x + pw, w); q += 9) { c.moveTo(q, tlHeight); c.lineTo(q + tlHeight, 0); }
      c.stroke(); c.restore();
    }
    c.strokeStyle = p.on ? COL.warn : COL.muted;
    c.strokeRect(x + 0.5, RULER + STORY + 0.5, Math.max(1, pw - 1), tlHeight - RULER - STORY - 2);
  }
  c.setLineDash([]);
}
function drawGhost(c, w) {
  if (!drag || !drag.op || !drag.delta) return;
  const cl = findClip(drag.clipId);
  if (!cl) return;
  const d = drag.delta, op = drag.op;
  c.strokeStyle = COL.select; c.lineWidth = 2; c.setLineDash([5, 3]);
  for (const r of rows) {
    if (!r.track) continue;
    for (const x of rowClips(r)) {
      if (x.id !== cl.id && !(cl.link && x.link === cl.link)) continue;
      let s = x.start, n = x.frames;
      if (op === 'in') { s += d; n -= d; } else if (op === 'in_ripple') n -= d;
      else if (op.startsWith('out')) n += d;
      else if (op === 'slide') s += d;
      if (op === 'roll') { c.beginPath(); c.moveTo(xOf(s + n + d), r.y); c.lineTo(xOf(s + n + d), r.y + r.h); c.stroke(); }
      else c.strokeRect(xOf(s) + 1, r.y + 1, Math.max(1, n * pxPerFrame - 2), r.h - 3);
    }
  }
  c.setLineDash([]);
  const text = `${{ slip: 'Slip', roll: 'Roll', slide: 'Slide' }[op] || (op.endsWith('ripple') ? 'Trim dan rapatkan' : 'Trim')} ${d > 0 ? '+' : ''}${d} frame`;
  c.font = FONT_BOLD;
  const tw = c.measureText(text).width + 10, x = Math.max(0, Math.min(w - tw, drag.x + 10)), y = Math.max(RULER, drag.y - 24);
  c.fillStyle = COL.accent; c.fillRect(x, y, tw, 18);
  c.fillStyle = COL['on-accent']; c.fillText(text, x + 5, y + 13);
  c.font = FONT;
}

// On the Multicam screen each camera has its own row over the same track.
function rowClips(r) { return r.track ? (r.angle ? r.track.clips.filter((c) => c.asset_id === r.angle) : r.track.clips) : []; }

// While playing only the playhead moves, so everything under it is painted
// once and copied until something else changes.
let drawQueued = false, under = null, underKey = '';
function drawTimeline() { underKey = ''; queueTimeline(); }
function queueTimeline() {
  if (drawQueued) return;
  drawQueued = true;
  requestAnimationFrame(() => { drawQueued = false; paintTimeline(); });
}
function paintTimeline() {
  if (!S || !S.open) return;
  const dpr = window.devicePixelRatio || 1;
  const w = tl.clientWidth, h = tlHeight;
  const pw = Math.round(w * dpr), ph = Math.round(h * dpr);
  if (tl.width !== pw || tl.height !== ph) { tl.width = pw; tl.height = ph; }
  const c = tl.getContext('2d');
  const key = [pw, ph, scrollFrame, pxPerFrame, S.revision, selectedClip, selectedText, S.story.findLastIndex((b) => b.start <= playhead)].join('|');
  if (playing && key === underKey) {
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.drawImage(under, 0, 0);
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    drawPlayhead(c, h);
    return;
  }
  c.setTransform(dpr, 0, 0, dpr, 0, 0);
  c.fillStyle = COL.lane; c.fillRect(0, 0, w, h);
  c.font = FONT;
  c.fillStyle = COL.panel; c.fillRect(0, 0, w, RULER);
  const steps = [1, 5, 10, 25, 50, 125, 250, 750, 1500, 4500, 9000, 45000, 90000];
  const step = steps.find((s) => s * pxPerFrame >= 100) || 90000;
  for (let f = Math.floor(scrollFrame / step) * step; xOf(f) < w; f += step) {
    c.fillStyle = COL.muted;
    c.fillRect(xOf(f), 4, 1, RULER - 4);
    c.fillText(step < 25 ? tc(f) : tc(f).slice(0, 8), xOf(f) + 5, 15);
  }
  for (const m of S.markers) {
    const x = xOf(m.at);
    if (x < -5 || x > w + 5) continue;
    c.fillStyle = COL.text;
    c.beginPath(); c.moveTo(x - 4, RULER - 9); c.lineTo(x + 4, RULER - 9); c.lineTo(x + 4, RULER - 4); c.lineTo(x, RULER); c.lineTo(x - 4, RULER - 4); c.fill();
  }
  drawStory(c, w);
  filmWant.length = 0;
  for (const r of rows) {
    c.fillStyle = COL.gap; c.fillRect(0, r.y + r.h - 1, w, 1);
    if (r.subs) {
      for (const s of S.subtitles) {
        const x0 = xOf(s.start), sw = (s.end - s.start) * pxPerFrame - 1;
        if (x0 > w || x0 + sw < 0) continue;
        c.fillStyle = COL['clip-title']; box(c, x0, r.y + 1, sw, r.h - 3); c.fill();
        label(c, s.text, x0 + 5, r.y + r.h / 2 + 4, sw - 8);
        if (s.id === selectedText) { c.strokeStyle = COL.select; c.lineWidth = 2; box(c, x0 + 1, r.y + 2, sw - 2, r.h - 5); c.stroke(); }
      }
      continue;
    }
    if (r.angle) {
      // what this camera recorded while another one is used, dimmed
      for (const cl of r.track.clips) {
        const x = xOf(cl.start), cw = cl.frames * pxPerFrame - 1;
        if (!cl.multicam || cl.asset_id === r.angle || x > w || x + cw < 0) continue;
        c.save(); box(c, x, r.y, cw, r.h - 1); c.clip();
        c.fillStyle = COL['panel-2']; c.fillRect(x, r.y, cw, r.h);
        const from = Math.round((cl.multicam.master_in + r.offset) * fpsNum());
        if (from >= 0) { c.globalAlpha = 0.28; drawFilm(c, { ...cl, asset_id: r.angle, source_in: from, ramp: [], speed: 1, thumb: { asset: r.angle, frame: from } }, x, x + cw, r.y, r.h - 1, w); }
        c.restore();
      }
    }
    for (const cl of rowClips(r)) drawClip(c, r.track, cl, r, w);
    if (r.track.locked) { c.fillStyle = 'rgba(0,0,0,0.35)'; c.fillRect(0, r.y, w, r.h - 1); }
  }
  // selection last, so a neighbour never covers the outline
  const sel = selectedClip && findClip(selectedClip);
  if (sel) {
    c.strokeStyle = COL.select; c.lineWidth = 2;
    for (const r of rows) for (const cl of rowClips(r)) {
      if (cl.id === sel.id || (sel.link && cl.link === sel.link)) { box(c, xOf(cl.start) + 1, r.y + 1, cl.frames * pxPerFrame - 3, r.h - 3); c.stroke(); }
    }
  }
  if (S.duration_frames === 0) label(c, 'Timeline kosong. Pilih media di panel kiri, lalu Sisipkan.', 12, RULER + STORY + 24, w - 24, COL.muted);
  if (markIn !== null || markOut !== null) {
    const a = markIn ?? 0, b = markOut ?? S.duration_frames;
    c.fillStyle = COL.play;
    c.globalAlpha = 0.12; c.fillRect(xOf(a), RULER + STORY, (b - a) * pxPerFrame, h);
    c.globalAlpha = 1;
    c.fillRect(xOf(a), RULER - 3, (b - a) * pxPerFrame, 3);
    if (markIn !== null) c.fillRect(xOf(markIn), 0, 2, h);
    if (markOut !== null) c.fillRect(xOf(markOut) - 2, 0, 2, h);
  }
  pumpMedia();
  drawPauses(c, w);
  drawGhost(c, w);
  if (playing && !drag) {
    under = under || document.createElement('canvas');
    if (under.width !== pw || under.height !== ph) { under.width = pw; under.height = ph; }
    under.getContext('2d').drawImage(tl, 0, 0);
    underKey = key;
  }
  drawPlayhead(c, h);
}
function drawPlayhead(c, h) {
  const px = xOf(playhead);
  c.fillStyle = COL.play;
  c.fillRect(px - 1, 0, 2, h);
  c.beginPath(); c.moveTo(px - 6, 0); c.lineTo(px + 6, 0); c.lineTo(px + 6, 7); c.lineTo(px, 13); c.lineTo(px - 6, 7); c.fill();
}

// ---------- track heads ----------
const LOCK_PATH = 'M4 7V5a4 4 0 0 1 8 0v2h1v7H3V7zm2 0h4V5a2 2 0 0 0-4 0z';
const UNLOCK_PATH = 'M4 7V5a4 4 0 0 1 7.8-1.2l-1.9.6A2 2 0 0 0 6 5v2h7v7H3V7z';
function lockIcon(on) {
  const ns = 'http://www.w3.org/2000/svg';
  const s = document.createElementNS(ns, 'svg'), p = document.createElementNS(ns, 'path');
  s.setAttribute('viewBox', '0 0 16 16'); s.setAttribute('aria-hidden', 'true');
  p.setAttribute('d', on ? LOCK_PATH : UNLOCK_PATH); p.setAttribute('class', 'solid');
  s.append(p);
  return s;
}
function renderHeads() {
  const box = $('tl-heads');
  const focus = document.activeElement && box.contains(document.activeElement) ? document.activeElement.dataset.key : null;
  box.textContent = '';
  const place = (e, y, h) => { e.style.top = y + 'px'; e.style.height = h + 'px'; box.append(e); return e; };
  place(el('div', { className: 'tl-head label-row' }, icon('text'), 'Alur cerita'), RULER, STORY);
  for (const r of rows) {
    if (r.subs) { place(el('div', { className: 'tl-head label-row' }, icon('text'), 'T1 Teks'), r.y, r.h); continue; }
    if (r.angle) {
      place(el('div', { className: `tl-head label-row${multicamAt(playhead)?.c.asset_id === r.angle ? ' on' : ''}` }, icon('video'), el('b', {}, r.name), el('span', { className: 'role', title: r.role }, r.role)), r.y, r.h);
      continue;
    }
    const t = r.track, sp = t.name.indexOf(' ');
    const name = sp < 0 ? t.name : t.name.slice(0, sp), role = sp < 0 ? '' : t.name.slice(sp + 1);
    const btn = (key, text, pressed, title, fn, cls) => {
      const b = el('button', { type: 'button', className: cls || 'flag', title });
      b.dataset.key = t.id + key;
      if (key !== 'fx') b.setAttribute('aria-pressed', String(pressed));
      b.setAttribute('aria-label', `${title}, track ${t.name}`);
      b.append(text);
      b.addEventListener('click', fn);
      return b;
    };
    const isTarget = target[t.kind] === t.id;
    const head = el('div', { className: 'tl-head' },
      btn('target', name, isTarget, isTarget ? 'Tujuan media baru' : 'Jadikan tujuan media baru', () => {
        target[t.kind] = isTarget ? null : t.id;
        renderHeads(); renderBinDetail();
      }, 'tname'),
      el('span', { className: 'role', title: role }, role));
    if (t.kind === 'video') head.append(btn('mute', icon(t.muted ? 'hidden' : 'eye'), !t.muted, 'Tampilkan', () => call('set_track', { trackId: t.id, muted: !t.muted }), 'eye'));
    else head.append(
      btn('mute', 'M', t.muted, 'Bisukan', () => call('set_track', { trackId: t.id, muted: !t.muted })),
      btn('solo', 'S', t.solo, 'Dengar track ini saja', () => call('set_track', { trackId: t.id, solo: !t.solo })),
      ...(ws === 'mix' ? [] : [btn('fx', 'fx', false, 'Buka efek di Mix', () => { mixTrack = t.id; setWorkspace('mix'); }, 'fx')]));
    head.append(btn('lock', lockIcon(t.locked), t.locked, 'Kunci', () => call('set_track', { trackId: t.id, locked: !t.locked })));
    place(head, r.y, r.h);
  }
  if (focus) for (const b of box.querySelectorAll('button')) if (b.dataset.key === focus) b.focus();
  if (ws !== 'edit') return;
  const last = rows[rows.length - 1] || { y: RULER + STORY, h: 0 };
  const add = el('div', { className: 'tl-head add' });
  for (const [video, text] of [[true, '+ Video'], [false, '+ Audio']]) {
    const b = el('button', { type: 'button', title: `Tambah track ${video ? 'video' : 'audio'}` }, text);
    b.dataset.key = 'add' + video;
    b.addEventListener('click', () => call('add_track', { video }));
    add.append(b);
  }
  place(add, last.y + last.h, ADD_ROW);
  if (focus) for (const b of box.querySelectorAll('button')) if (b.dataset.key === focus) b.focus();
}
function relayout() {
  if (!S || !S.open || !tlBody.clientWidth) return;
  layout();
  renderHeads();
  if (fitMode) fit(); else updateScroll();
  drawTimeline();
}
onResize(tlBody, relayout);
document.fonts.load(FONT).then(() => document.fonts.load(FONT_BOLD)).then(drawTimeline);

// ---------- pointer editing ----------
const EDGE = 6;
let drag = null; // { op, clipId, x0, x, y, delta } or { scrub: true }
function hit(e) {
  const r = tl.getBoundingClientRect();
  const x = e.clientX - r.left, y = e.clientY - r.top;
  const row = rows.find((q) => y >= q.y && y < q.y + q.h);
  const h = { x, y, f: frameAtX(x), track: row && row.track, clip: null, edge: null };
  if (!h.track) return h;
  let best = EDGE + 1;
  for (const cl of rowClips(row)) {
    const a = xOf(cl.start), b = xOf(cl.start + cl.frames);
    if (x >= a && x < b) h.clip = cl;
    const reach = Math.min(EDGE, (b - a) / 4);
    // the side the pointer is on wins at a cut between two clips
    if (x >= a && x - a <= reach && x - a < best) { best = x - a; h.edge = { clip: cl, side: 'in' }; }
    if (x <= b && b - x <= reach && b - x < best) { best = b - x; h.edge = { clip: cl, side: 'out' }; }
  }
  return h;
}
function gesture(h, shift) {
  if (!h.track || h.track.locked) return null;
  if (tool === 'select' && h.edge) return { op: h.edge.side + (shift ? '_ripple' : ''), clipId: h.edge.clip.id };
  if (tool === 'roll' && h.edge) {
    if (h.edge.side === 'out') return { op: 'roll', clipId: h.edge.clip.id };
    const left = h.track.clips.find((c) => c.start + c.frames === h.edge.clip.start);
    return left ? { op: 'roll', clipId: left.id } : null;
  }
  if ((tool === 'slip' || tool === 'slide') && h.clip) return { op: tool, clipId: h.clip.id };
  return null;
}
tl.addEventListener('pointerdown', (e) => {
  if (!S || e.button !== 0) return;
  const h = hit(e);
  stop();
  tl.focus();
  tl.setPointerCapture(e.pointerId);
  if (h.y >= RULER && h.y < RULER + STORY) {
    const i = S.story.findLastIndex((b) => b.start <= h.f);
    if (i >= 0) { seek(S.story[i].start); openStoryForm(S.story[i]); return; }
  }
  const onText = rows.find((r) => r.subs && h.y >= r.y && h.y < r.y + r.h) && S.subtitles.findLast((t) => h.f >= t.start && h.f < t.end);
  if (onText && ws === 'edit') { showTab('clip'); selectText(onText.id); return; }
  const g = gesture(h, e.shiftKey);
  if (h.y > RULER) select(g ? g.clipId : h.clip ? h.clip.id : null);
  if (g) {
    drag = { ...g, x0: h.x, x: h.x, y: h.y, delta: 0 };
    return;
  }
  drag = { scrub: true };
  seek(h.f);
});
tl.addEventListener('pointermove', (e) => {
  if (!S) return;
  const h = hit(e);
  if (!drag) {
    const g = gesture(h, false);
    tl.style.cursor = g ? (g.op === 'slip' || g.op === 'slide' ? 'grab' : 'ew-resize') : 'default';
    return;
  }
  if (drag.scrub) { seek(h.f); return; }
  // slipping drags the picture under a fixed window, so it runs backwards
  drag.delta = Math.round((h.x - drag.x0) / pxPerFrame) * (drag.op === 'slip' ? -1 : 1);
  drag.x = h.x; drag.y = h.y;
  drawTimeline();
});
tl.addEventListener('pointerup', async () => {
  const d = drag;
  drag = null;
  if (!d || d.scrub || !d.delta) { drawTimeline(); return; }
  await call('trim_clip', { op: d.op, clipId: d.clipId, frames: d.delta });
  seek(playhead);
});
tl.addEventListener('pointercancel', () => { drag = null; drawTimeline(); });
