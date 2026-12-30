// Deliver screen: versions to make, framing per ratio, checks and queue.
'use strict';

const PRESETS = [
  { id: 'yt', label: 'YouTube 1080p', note: '16:9, H.264', kind: 'video', ratio: [16, 9], width: 1920, height: 1080, codec: 'h264', mbps: 16, target: -14, on: true, suffix: '16x9' },
  { id: 'reels', label: 'Reels dan TikTok', note: '9:16, H.264', kind: 'video', ratio: [9, 16], width: 1080, height: 1920, codec: 'h264', mbps: 12, target: -14, burn: true, suffix: '9x16' },
  { id: 'potret', label: 'Feed Instagram 4:5', note: '4:5, H.264', kind: 'video', ratio: [4, 5], width: 1080, height: 1350, codec: 'h264', mbps: 10, target: -14, burn: true, suffix: '4x5' },
  { id: 'feed', label: 'Feed Instagram 1:1', note: '1:1, H.264', kind: 'video', ratio: [1, 1], width: 1080, height: 1080, codec: 'h264', mbps: 8, target: -14, burn: true, suffix: '1x1' },
  { id: 'master', label: 'Master untuk arsip', note: '16:9, ProRes 422 HQ', kind: 'video', ratio: [16, 9], width: 1920, height: 1080, codec: 'prores', mbps: 0, target: null, suffix: 'master' },
  { id: 'stems', label: 'Suara terpisah', note: 'Satu WAV 24-bit per track', kind: 'stems', suffix: 'suara' },
  { id: 'srt', label: 'Subtitle', note: 'SRT', kind: 'srt', suffix: 'subtitle' },
];
const captions = () => S.subtitles.filter((t) => t.style === 'caption');
const CODEC = { h264: 'H.264', hevc: 'H.265', prores: 'ProRes 422 HQ' };
let versions = null, currentVersion = 'yt', deliverFolder = '', deliverRange = 'all', checks = null, freeDisk = null;
function resetVersions() { versions = PRESETS.map((p) => ({ ...p, on: !!p.on, name: `${S.project} ${p.suffix}` })); deliverFolder = ''; deliverRange = 'all'; checks = null; matchVersions(); }
// Of the picture versions, start with the one in the shape of the sequence.
function matchVersions() {
  const fits = versions.find((v) => v.ratio && sameRatio(v.ratio, S.size)) || versions[0];
  for (const v of versions) if (v.ratio) v.on = v === fits;
  currentVersion = fits.id;
}
layoutParts.deliver = {
  get: () => ({ folder: deliverFolder, range: deliverRange, versions: (versions || []).map(({ id, on, name, width, height, codec, mbps, target, burn }) => ({ id, on, name, width, height, codec, mbps, target, burn })) }),
  set: (v) => {
    resetVersions();
    deliverFolder = v.folder || ''; deliverRange = v.range === 'marks' ? 'marks' : 'all';
    for (const x of v.versions || []) { const t = versions.find((y) => y.id === x.id); if (t) Object.assign(t, x); }
  },
};
function deliverSpan() { return deliverRange === 'marks' && markIn !== null && markOut !== null && markOut > markIn ? [markIn, markOut] : [0, S.duration_frames]; }
function specsOf(list) {
  const [from, to] = deliverSpan();
  return list.map((v) => ({ kind: v.kind, label: v.label, name: v.name, folder: deliverFolder, from, to, width: v.width || 0, height: v.height || 0, codec: v.codec || '', mbps: v.mbps || 0, target_lufs: v.target ?? null, burn: !!v.burn }));
}

function renderVersionsList() {
  const ul = $('ver-list');
  const focus = ul.contains(document.activeElement) ? document.activeElement.dataset.key : null;
  ul.textContent = '';
  for (const v of versions) {
    const box = el('input', { type: 'checkbox', checked: v.on });
    box.dataset.key = 'on' + v.id;
    box.setAttribute('aria-label', `Buat ${v.label}`);
    box.addEventListener('change', () => { v.on = box.checked; changedVersions(); });
    const b = el('button', { type: 'button' }, el('strong', {}, v.label), el('span', { className: 'muted' }, v.kind === 'video' ? `${v.ratio.join(':')}, ${CODEC[v.codec]}` : v.note));
    b.dataset.key = 'open' + v.id;
    b.setAttribute('aria-pressed', String(v.id === currentVersion));
    b.className = 'ver-open';
    b.addEventListener('click', () => { currentVersion = v.id; renderDeliver(); });
    const shape = v.kind === 'video' ? el('i', { className: `s${v.ratio[0]}` }) : icon(v.kind === 'srt' ? 'text' : 'audio');
    const li = el('li', { className: 'ver' + (v.id === currentVersion ? ' current' : '') }, box, el('span', { className: 'ver-shape' }, shape), b);
    li.dataset.id = v.id;
    ul.append(li);
  }
  if (focus) for (const e of ul.querySelectorAll('[data-key]')) if (e.dataset.key === focus) e.focus();
}
function changedVersions() { renderDeliver(); runChecks(); saveLayout(); }

function renderSettings() {
  const v = versions.find((x) => x.id === currentVersion), box = $('set-fields');
  $('set-title').textContent = `Setelan ${v.label}`;
  if (box.contains(document.activeElement) && box.dataset.for === v.id && document.activeElement.tagName === 'INPUT') return;
  const focus = box.contains(document.activeElement) ? document.activeElement.id : null;
  box.dataset.for = v.id;
  box.textContent = '';
  const row = (id, name, input) => { input.id = id; box.append(el('label', { htmlFor: id }, name), input); return input; };
  const fixed = (name, text) => box.append(el('span', {}, name), el('span', {}, text));
  const choose = (id, name, options, value, set) => {
    const s = el('select');
    for (const [k, t] of options) s.append(el('option', { value: String(k), selected: String(k) === String(value) }, t));
    s.addEventListener('change', () => { set(s.value); changedVersions(); });
    return row(id, name, s);
  };
  const name = row('set-name', 'Nama file', el('input', { value: v.name, maxLength: 120, autocomplete: 'off' }));
  name.addEventListener('change', () => { v.name = name.value.trim(); changedVersions(); });
  const folder = row('set-folder', 'Folder', el('button', { type: 'button', title: deliverFolder || 'Pilih folder tujuan' }, deliverFolder ? deliverFolder.split(/[\\/]/).filter(Boolean).pop() || deliverFolder : 'Pilih folder'));
  folder.addEventListener('click', async () => {
    const f = await pick({ directory: true, multiple: false, title: 'Folder untuk hasil ekspor' });
    if (f) { deliverFolder = f; changedVersions(); }
  });
  const marked = markIn !== null && markOut !== null && markOut > markIn;
  if (!marked) deliverRange = 'all';
  choose('set-range', 'Rentang', [['all', 'Seluruh timeline'], ...(marked ? [['marks', `${tc(markIn)} sampai ${tc(markOut)}`]] : [])], deliverRange, (x) => { deliverRange = x; });
  if (v.kind === 'video') {
    const [a, b] = v.ratio, short = [720, 1080, 1440, 2160];
    choose('set-size', 'Resolusi', short.map((n) => { const w = a >= b ? Math.round(n * a / b / 2) * 2 : n, h = a >= b ? n : Math.round(n * b / a / 2) * 2; return [`${w}x${h}`, `${w} x ${h}`]; }), `${v.width}x${v.height}`, (x) => { [v.width, v.height] = x.split('x').map(Number); });
    fixed('Frame rate', `${comma(fpsNum(), fpsNum() % 1 ? 3 : 0)} fps, ikut timeline`);
    choose('set-codec', 'Codec', Object.entries(CODEC), v.codec, (x) => { v.codec = x; if (x !== 'prores' && !(v.mbps > 0)) v.mbps = 16; });
    if (v.codec !== 'prores') {
      const m = row('set-mbps', 'Bitrate (Mbps)', el('input', { type: 'number', min: '0.5', max: '400', step: '0.5', value: String(v.mbps) }));
      m.addEventListener('change', () => { const x = parseFloat(m.value); if (x >= 0.5 && x <= 400) v.mbps = x; m.value = String(v.mbps); changedVersions(); });
    }
    fixed('Suara', v.codec === 'prores' ? 'PCM 24-bit, 48 kHz' : 'AAC 320 kbps, 48 kHz');
    choose('set-loud', 'Loudness', [['', 'Apa adanya'], [-14, '-14 LUFS'], [-16, '-16 LUFS'], [-23, '-23 LUFS']], v.target ?? '', (x) => { v.target = x === '' ? null : +x; });
    if (captions().length) choose('set-burn', 'Subtitle', [['1', 'Masuk ke gambar'], ['', 'Tidak dimasukkan']], v.burn ? '1' : '', (x) => { v.burn = x === '1'; });
  } else if (v.kind === 'stems') fixed('Isi', 'Tiap track audio setelah efek dan volumenya, sebelum master');
  else fixed('Isi', `${captions().length} baris subtitle, waktu dihitung dari awal rentang`);
  if (focus && $(focus)) $(focus).focus();
}

// ---------- framing ----------
// Everything outside the main ratio is cut from the sequence picture; the
// window can be dragged, and its place is kept per ratio.
let frameIm = null, frameDrag = null;
const frameBuf = document.createElement('canvas');
function framePos(v) {
  if (frameDrag && frameDrag.id === v.id) return frameDrag;
  const r = S.reframes.find((x) => Math.abs(x.width / x.height - v.ratio[0] / v.ratio[1]) < 0.01);
  return r ? { x: r.x, y: r.y } : { x: 0.5, y: 0.5 };
}
function needsFrame(v) { return v.kind === 'video' && Math.abs(v.ratio[0] / v.ratio[1] - S.size[0] / S.size[1]) > 0.01; }
function renderFrames() {
  const list = versions.filter((v) => needsFrame(v) && (v.on || v.id === currentVersion));
  const key = list.map((v) => v.id).join() + currentVersion;
  const box = $('frames');
  if (box.dataset.key !== key) {
    box.dataset.key = key;
    box.textContent = '';
    for (const v of list) {
      const cv = el('canvas', { tabIndex: 0, title: 'Tarik untuk menggeser bingkai' });
      cv.dataset.id = v.id;
      cv.setAttribute('role', 'slider');
      cv.setAttribute('aria-label', `Bingkai ${v.ratio.join(':')}. Tombol panah menggesernya.`);
      const across = () => v.ratio[0] / v.ratio[1] < S.size[0] / S.size[1] ? 'x' : 'y';
      const move = (at) => { frameDrag = { id: v.id, x: 0.5, y: 0.5, [across()]: Math.max(0, Math.min(1, at)) }; drawFrames(); };
      const save = async () => { const d = frameDrag; await call('set_reframe', { width: v.ratio[0], height: v.ratio[1], x: +d.x.toFixed(4), y: d.y }); frameDrag = null; drawFrames(); };
      let from = null;
      cv.addEventListener('pointerdown', (e) => { cv.setPointerCapture(e.pointerId); from = { x: e.clientX, y: e.clientY, at: framePos(v)[across()] }; });
      cv.addEventListener('pointermove', (e) => {
        if (!from) return;
        const x = across() === 'x', wide = S.size[0] / S.size[1];
        const spare = x ? cv.clientHeight * wide - cv.clientWidth : cv.clientWidth / wide - cv.clientHeight;
        move(from.at - (x ? e.clientX - from.x : e.clientY - from.y) / spare);
      });
      cv.addEventListener('pointerup', () => { from = null; if (frameDrag) save(); });
      cv.addEventListener('keydown', (e) => {
        const step = { ArrowLeft: -0.02, ArrowUp: -0.02, ArrowRight: 0.02, ArrowDown: 0.02 }[e.key];
        if (!step) return;
        e.preventDefault(); e.stopPropagation();
        move(framePos(v)[across()] + step); save();
      });
      box.append(el('figure', { className: v.id === currentVersion ? 'current' : '' }, cv, el('figcaption', {}, el('strong', {}, v.ratio.join(':')), ` ${v.width}x${v.height}`)));
    }
  }
  drawFrames();
}
function drawFrames() {
  if (ws !== 'deliver') return;
  for (const cv of document.querySelectorAll('#frames canvas')) {
    const v = versions.find((x) => x.id === cv.dataset.id), a = v.ratio[0] / v.ratio[1];
    const h = Math.max(60, $('frames').clientHeight - 28 - 24);
    cv.style.width = `${Math.round(Math.min(h * a, 260))}px`;
    cv.style.flex = 'none';
    cv.style.height = `${Math.round(Math.min(h, 260 / a))}px`;
    cv.setAttribute('aria-valuenow', String(Math.round(framePos(v)[a < S.size[0] / S.size[1] ? 'x' : 'y'] * 100)));
    if (!frameIm) continue;
    const { c, w, h: ch } = sized(cv);
    const { width: iw, height: ih } = frameBuf, sw = Math.min(iw, ih * a), sh = Math.min(ih, iw / a), at = framePos(v);
    c.drawImage(frameBuf, (iw - sw) * at.x, (ih - sh) * at.y, sw, sh, 0, 0, w, ch);
  }
}
const loadFrames = smallLoader((im) => { frameIm = im; if (im) { frameBuf.width = im.width; frameBuf.height = im.height; frameBuf.getContext('2d').putImageData(im, 0, 0); } drawFrames(); });
onResize($('frames'), drawFrames);

// ---------- checks ----------
const LEVEL = { hold: 'Tahan', review: 'Tinjau', ok: 'Lolos' };
const FIX = { relink: 'Cari file', mix: 'Buka Mix', color: 'Buka Color', edit: 'Buka Edit', measure: 'Ukur sekarang' };
let checkRun = 0;
async function runChecks() {
  if (!S || !S.open || !versions) return;
  const n = checkRun += 1;
  const [from, to] = deliverSpan();
  const r = await invoke('deliver_checks', { from, to, specs: specsOf(versions.filter((v) => v.on)) }).catch((e) => { toast(String(e)); return null; });
  if (n !== checkRun || !r) return;
  checks = r.checks; freeDisk = r.free;
  renderChecks(); renderQueueButton(); renderStatus();
}
function renderChecks() {
  const ul = $('chk-list');
  ul.textContent = '';
  if (!checks) { ul.append(el('li', { className: 'muted' }, 'Memeriksa timeline')); return; }
  for (const c of checks) {
    const li = el('li', { className: 'chk' }, el('b', { className: c.level === 'hold' ? 'error' : `lv-${c.level}` }, icon(c.level === 'ok' ? 'ok' : 'warn'), LEVEL[c.level]),
      el('span', { className: c.level === 'ok' ? 'muted' : '' }, c.text + (c.at !== null && c.level !== 'ok' ? `, ${tc(c.at)}` : '')));
    if (c.go) {
      const b = el('button', { type: 'button', className: 'link' }, FIX[c.go]);
      b.addEventListener('click', () => {
        if (c.go === 'relink') { $('relink-btn').click(); return; }
        if (c.go === 'measure') { measureLoudness().then(runChecks); return; }
        if (c.at !== null) seek(c.at);
        setWorkspace(c.go);
      });
      li.append(b);
    }
    ul.append(li);
  }
}
$('chk-again').addEventListener('click', runChecks);
function renderQueueButton() {
  const n = versions.filter((v) => v.on).length;
  const hold = (checks || []).find((c) => c.level === 'hold');
  const noName = versions.find((v) => v.on && !v.name);
  const why = !n ? 'Centang minimal satu versi di kiri.' : noName ? `Isi nama file untuk ${noName.label}.` : !deliverFolder ? 'Pilih folder tujuan dulu.' : !checks ? 'Menunggu hasil pemeriksaan.' : hold ? `${hold.text}. Perbaiki dulu, baru bisa diekspor.` : '';
  $('queue-btn').textContent = `Masukkan ${n} versi ke antrean`;
  $('queue-btn').disabled = !!why;
  $('queue-why').textContent = why;
  $('queue-why').classList.toggle('error', !!hold);
  $('queue-why').classList.toggle('muted', !hold);
}
$('queue-btn').addEventListener('click', () => call('queue_exports', { specs: specsOf(versions.filter((v) => v.on)) }));

// ---------- queue ----------
function renderQueue() {
  const ul = $('q-list'), q = S.exports;
  const focus = ul.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  ul.textContent = '';
  $('q-empty').hidden = q.length > 0;
  $('q-clear').hidden = !q.some((j) => !['queued', 'running'].includes(j.state));
  if (q.length) ul.append(el('li', { className: 'q-item q-cols muted' }, ...['#', 'Nama', 'Format', 'Kemajuan', ''].map((n) => el('span', {}, n))));
  q.forEach((j, i) => {
    let mid, act = null;
    const button = (text, fn) => { act = el('button', { type: 'button', className: 'link' }, text); act.dataset.id = j.id; act.addEventListener('click', fn); };
    if (j.state === 'running') {
      const bar = el('div');
      bar.style.width = `${j.progress * 100}%`;
      mid = el('span', { className: 'q-prog tnum' }, el('span', { className: 'bar' }, bar), `${Math.floor(j.progress * 100)}%`);
      button('Batalkan', () => call('cancel_export', { id: j.id }));
    } else if (j.state === 'queued') { mid = el('span', { className: 'muted' }, 'Menunggu giliran'); button('Batalkan', () => call('cancel_export', { id: j.id })); }
    else if (j.state === 'failed') mid = el('span', { className: 'error', title: j.error }, `Gagal: ${j.error}`);
    else if (j.state === 'cancelled') mid = el('span', { className: 'muted' }, 'Dibatalkan');
    else {
      const l = j.loudness && j.loudness.integrated != null ? `, ${comma(j.loudness.integrated)} LUFS` : '';
      mid = el('span', { className: 'muted' }, `Selesai dalam ${j.took_s < 90 ? `${Math.max(1, Math.round(j.took_s))} detik` : `${Math.round(j.took_s / 60)} menit`}${l}`);
      button('Buka folder', () => call('show_folder', { id: j.id }));
    }
    ul.append(el('li', { className: 'q-item' }, el('span', { className: 'muted tnum' }, String(i + 1)), el('span', { title: j.path || '' }, j.name), el('span', { className: 'muted' }, j.label), mid, act || el('span')));
  });
  if (focus) for (const b of ul.querySelectorAll('button')) if (b.dataset.id === focus) b.focus();
}
$('q-clear').addEventListener('click', () => call('clear_exports'));
T.event.listen('exports', (ev) => { if (S && S.open) { S.exports = ev.payload; if (ws === 'deliver') { renderQueue(); renderStatus(); } } });

let checkedFor = null;
function renderDeliver() {
  if (!versions) resetVersions();
  renderVersionsList(); renderSettings(); renderFrames(); renderChecks(); renderQueueButton(); renderQueue();
  // new content needs a new check; proxies finishing do not
  const key = [S.path, S.sequence_id, S.revision, S.assets.filter((a) => a.offline).length, S.luts.length, S.loudness && S.loudness.revision, deliverSpan().join()].join('|');
  if (checkedFor !== key) { checkedFor = key; runChecks(); }
}
screens.deliver.render = renderDeliver;
screens.deliver.moved = () => { if (S.duration_frames) loadFrames('small/' + playhead); };
