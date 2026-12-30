// Color screen: wheels, basic settings, curve and LUT for the selected
// picture clip, scopes measured on the corrected frame.
'use strict';

const NEUTRAL = { enabled: true, exposure: 0, contrast: 0, saturation: 1, temperature: 0, tint: 0, shadows: [0, 0, 0], mids: [0, 0, 0], highlights: [0, 0, 0], curve: [0, 0.25, 0.5, 0.75, 1], lut: null };
const isNeutral = (g) => !g || JSON.stringify({ ...NEUTRAL, ...g, enabled: true }) === JSON.stringify(NEUTRAL);
let gradeClip = null;  // clip being corrected
let grade = null;      // its values, live while a control moves
let compareAt = null;  // 0..1, or null when off

function pictureClips() {
  const out = [];
  for (const t of S.tracks) if (t.kind === 'video') for (const c of t.clips) if (!c.compound) out.push({ c, t });
  return out.sort((a, b) => a.c.start - b.c.start);
}
function topClipAt(f) {
  const hits = S.tracks.filter((t) => t.kind === 'video' && !t.muted).map((t) => ({ t, c: clipAt(t, f) })).filter((x) => x.c);
  return hits.length ? hits[hits.length - 1] : null;
}
function pickGradeClip() {
  const list = pictureClips();
  const cur = list.find((x) => x.c.id === selectedClip);
  if (cur) return cur;
  const top = topClipAt(playhead);
  return top && !top.c.compound ? top : null;
}
function commitGrade() {
  if (!gradeClip) return;
  return call('set_grade', { clipId: gradeClip, grade: isNeutral(grade) && grade.enabled ? null : grade });
}
function draftGrade() { setDraft({ op: 'set_clip_grade', clip_id: gradeClip, grade }, true); drawWheels(); drawCurve(); }

// ---------- wheels ----------
const WHEELS = [['shadows', 'Bayangan'], ['mids', 'Tengah'], ['highlights', 'Terang']];
const WHEEL_MAX = 0.6;
const toPuck = ([r, g, b]) => ({ x: (2 * r - g - b) / 3, y: (g - b) / Math.sqrt(3), l: (r + g + b) / 3 });
const fromPuck = ({ x, y, l }) => [x + l, -x / 2 + y * Math.sqrt(3) / 2 + l, -x / 2 - y * Math.sqrt(3) / 2 + l].map((v) => Math.max(-1, Math.min(1, +v.toFixed(4))));
const wheelEls = {};
for (const [key, name] of WHEELS) {
  const cv = el('canvas', { tabIndex: 0 });
  cv.setAttribute('role', 'application');
  cv.setAttribute('aria-label', `Roda ${name}. Tombol panah menggeser warna, 0 mengembalikan ke tengah.`);
  const light = el('input', { type: 'range', min: '-0.4', max: '0.4', step: '0.01', title: `Terang ${name}` });
  light.setAttribute('aria-label', `Terang ${name}`);
  const out = el('output');
  $('wheels').append(el('div', { className: 'wheel' }, el('strong', {}, name), cv, light, out));
  wheelEls[key] = { cv, light, out };
  const move = (p) => {
    const n = Math.hypot(p.x, p.y);
    if (n > WHEEL_MAX) { p.x *= WHEEL_MAX / n; p.y *= WHEEL_MAX / n; }
    grade[key] = fromPuck(p);
  };
  const at = (e) => {
    const r = cv.getBoundingClientRect(), R = r.width / 2 - 9;
    return { x: (e.clientX - r.left - r.width / 2) / R * WHEEL_MAX, y: -(e.clientY - r.top - r.height / 2) / R * WHEEL_MAX, l: toPuck(grade[key]).l };
  };
  cv.addEventListener('pointerdown', (e) => { if (!grade || e.button) return; cv.setPointerCapture(e.pointerId); move(at(e)); draftGrade(); });
  cv.addEventListener('pointermove', (e) => { if (grade && cv.hasPointerCapture(e.pointerId)) { move(at(e)); draftGrade(); } });
  cv.addEventListener('pointerup', (e) => { if (cv.hasPointerCapture(e.pointerId)) { cv.releasePointerCapture(e.pointerId); commitGrade(); } });
  cv.addEventListener('dblclick', () => { move({ x: 0, y: 0, l: toPuck(grade[key]).l }); commitGrade(); });
  cv.addEventListener('keydown', (e) => {
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
    if (!grade || (!d && e.key !== '0')) return;
    e.preventDefault(); e.stopPropagation();
    const p = toPuck(grade[key]), n = e.shiftKey ? 0.05 : 0.01;
    move(d ? { x: p.x + d[0] * n, y: p.y + d[1] * n, l: p.l } : { x: 0, y: 0, l: p.l });
    commitGrade();
  });
  light.addEventListener('input', () => { const p = toPuck(grade[key]); grade[key] = fromPuck({ ...p, l: +light.value }); draftGrade(); });
  light.addEventListener('change', commitGrade);
}
function drawWheels() {
  if (!grade) return;
  for (const [key] of WHEELS) {
    const { cv, light, out } = wheelEls[key];
    const { c, w } = sized(cv);
    if (!w) return;
    const m = w / 2, R = m - 9, p = toPuck(grade[key]);
    // canvas angles run clockwise from the right, hues here the other way
    const ring = c.createConicGradient(0, m, m);
    for (let i = 0; i <= 12; i += 1) ring.addColorStop(i / 12, `hsl(${(360 - i * 30) % 360} 75% 52%)`);
    c.fillStyle = ring; c.beginPath(); c.arc(m, m, m - 1, 0, 7); c.fill();
    // the hues fade to neutral towards the middle, where nothing changes
    const mid = c.createRadialGradient(m, m, 0, m, m, m - 6);
    mid.addColorStop(0, '#2a2c35'); mid.addColorStop(0.55, '#2a2c35d9'); mid.addColorStop(1, '#2a2c3566');
    c.fillStyle = mid; c.beginPath(); c.arc(m, m, m - 5, 0, 7); c.fill();
    c.strokeStyle = '#ffffff33'; c.lineWidth = 1;
    c.beginPath(); c.moveTo(8, m); c.lineTo(w - 8, m); c.moveTo(m, 8); c.lineTo(m, w - 8); c.stroke();
    c.strokeStyle = COL.text; c.lineWidth = 2;
    c.beginPath(); c.arc(m + p.x / WHEEL_MAX * R, m - p.y / WHEEL_MAX * R, 5, 0, 7); c.stroke();
    light.value = String(p.l);
    out.replaceChildren(...['Merah', 'Hijau', 'Biru'].map((n, i) => el('span', { title: n }, signed(grade[key][i]))));
  }
}

// ---------- basic settings ----------
const BASIC = [['exposure', 'Exposure', -3, 3, 0.01], ['contrast', 'Kontras', -1, 1, 0.01], ['saturation', 'Saturasi', 0, 2, 0.01], ['temperature', 'Suhu', -1, 1, 0.01], ['tint', 'Tint', -1, 1, 0.01]];
const basicEls = {};
for (const [key, name, min, max, step] of BASIC) {
  const range = el('input', { type: 'range', id: 'g-' + key, min: String(min), max: String(max), step: String(step) });
  const num = el('input', { type: 'number', min: String(min), max: String(max), step: String(step) });
  num.setAttribute('aria-label', `${name}, angka`);
  $('basic').append(el('div', { className: 'fx-row' }, el('label', { htmlFor: 'g-' + key }, name), range, num));
  basicEls[key] = { range, num };
  range.addEventListener('input', () => { grade[key] = +range.value; num.value = String(+range.value); draftGrade(); });
  range.addEventListener('change', commitGrade);
  range.addEventListener('dblclick', () => { grade[key] = NEUTRAL[key]; commitGrade(); });
  num.addEventListener('change', () => {
    const v = parseFloat(num.value);
    if (Number.isFinite(v)) grade[key] = Math.max(min, Math.min(max, v));
    commitGrade();
  });
}

// ---------- curve ----------
const curveCv = $('curve');
let curvePt = 2, curveDrag = false;
function toneAt(p, x) {
  const d = [0, 1, 2, 3].map((i) => (p[i + 1] - p[i]) * 4);
  const s = (i) => (i === 0 ? d[0] : i === 4 ? d[3] : d[i - 1] * d[i] <= 0 ? 0 : 2 * d[i - 1] * d[i] / (d[i - 1] + d[i]));
  const i = Math.min(3, Math.floor(x * 4)), t = x * 4 - i, t2 = t * t, t3 = t2 * t;
  return Math.max(0, Math.min(1, (2 * t3 - 3 * t2 + 1) * p[i] + (t3 - 2 * t2 + t) * 0.25 * s(i) + (3 * t2 - 2 * t3) * p[i + 1] + (t3 - t2) * 0.25 * s(i + 1)));
}
function drawCurve() {
  if (!grade || ws !== 'color') return;
  const { c, w, h } = sized(curveCv);
  c.fillStyle = COL.gap; c.fillRect(0, 0, w, h);
  c.strokeStyle = COL.line; c.lineWidth = 1;
  c.beginPath();
  for (let i = 1; i < 4; i += 1) { c.moveTo(w * i / 4, 0); c.lineTo(w * i / 4, h); c.moveTo(0, h * i / 4); c.lineTo(w, h * i / 4); }
  c.moveTo(0, h); c.lineTo(w, 0); c.stroke();
  c.strokeStyle = COL.text; c.lineWidth = 2;
  c.beginPath();
  for (let x = 0; x <= w; x += 2) { const y = h - toneAt(grade.curve, Math.min(1, x / w)) * h; if (x) c.lineTo(x, y); else c.moveTo(x, y); }
  c.stroke();
  grade.curve.forEach((v, i) => {
    c.beginPath(); c.arc(w * i / 4, h - v * h, i === curvePt ? 5 : 4, 0, 7);
    c.fillStyle = i === curvePt && document.activeElement === curveCv ? COL['accent-text'] : COL.text; c.fill();
  });
}
function curveSet(y) { grade.curve[curvePt] = +Math.max(0, Math.min(1, y)).toFixed(3); }
curveCv.addEventListener('pointerdown', (e) => {
  if (!grade || e.button) return;
  const r = curveCv.getBoundingClientRect();
  curvePt = Math.round((e.clientX - r.left) / r.width * 4);
  curveDrag = true;
  curveCv.setPointerCapture(e.pointerId);
  curveSet(1 - (e.clientY - r.top) / r.height); draftGrade();
});
curveCv.addEventListener('pointermove', (e) => {
  if (!curveDrag) return;
  const r = curveCv.getBoundingClientRect();
  curveSet(1 - (e.clientY - r.top) / r.height); draftGrade();
});
curveCv.addEventListener('pointerup', () => { if (curveDrag) { curveDrag = false; commitGrade(); } });
curveCv.addEventListener('focus', drawCurve);
curveCv.addEventListener('blur', drawCurve);
curveCv.addEventListener('keydown', (e) => {
  if (!grade || !e.key.startsWith('Arrow')) return;
  e.preventDefault(); e.stopPropagation();
  if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { curvePt = Math.max(0, Math.min(4, curvePt + (e.key === 'ArrowLeft' ? -1 : 1))); drawCurve(); return; }
  curveSet(grade.curve[curvePt] + (e.key === 'ArrowUp' ? 1 : -1) * (e.shiftKey ? 0.05 : 0.01));
  commitGrade();
});
$('curve-reset').addEventListener('click', () => { grade.curve = [...NEUTRAL.curve]; commitGrade(); });

// ---------- LUT ----------
function renderLuts() {
  const ul = $('lut-list'), q = $('lut-search').value.trim().toLowerCase();
  const focus = ul.contains(document.activeElement) ? document.activeElement.dataset.name : null;
  ul.textContent = '';
  const cur = gradeClip && findClip(gradeClip), ref = cur && !cur.offline && cur.thumb;
  const add = (name, text, state, bad, index) => {
    const b = el('button', { type: 'button', className: (grade && grade.lut === name) ? 'on' : '', disabled: bad && !(grade && grade.lut === name) });
    const cv = el('canvas', { width: 160, height: 90 });
    cv.setAttribute('aria-hidden', 'true');
    if (!bad && ref) cv.dataset.ref = `lut/${ref.asset}/${ref.frame}/${index}`;
    b.dataset.name = name;
    b.append(cv, el('span', { className: bad ? 'error' : '' }, text));
    if (state) b.append(el('span', { className: 'muted' }, state));
    b.setAttribute('aria-pressed', String(!!grade && grade.lut === name));
    b.addEventListener('click', () => { grade.lut = grade.lut === name ? null : name; commitGrade(); });
    ul.append(el('li', {}, b));
    if (focus === name) b.focus({ preventScroll: true });
  };
  S.luts.forEach((l, i) => { if (l.name.toLowerCase().includes(q)) add(l.name, l.name.replace(/\.cube$/i, ''), l.error || (grade && grade.lut === l.name ? 'Dipakai' : ''), !!l.error, i); });
  if (grade && grade.lut && !S.luts.some((l) => l.name === grade.lut)) add(grade.lut, grade.lut, 'Filenya tidak ada di folder luts. Klik untuk melepasnya.', true);
  if (!ul.children.length) ul.append(el('li', { className: 'muted wide' }, S.luts.length ? 'Tidak ada LUT dengan nama itu.' : 'Belum ada LUT di proyek ini. Impor file .cube untuk memakainya.'));
}
$('lut-search').addEventListener('input', () => { renderLuts(); renderWaitingThumbs(); });
$('lut-import').addEventListener('click', async () => {
  const path = await pick({ multiple: false, title: 'Impor LUT', filters: [{ name: 'LUT 3D', extensions: ['cube'] }] });
  if (path) call('import_lut', { path });
});

// ---------- before and after ----------
function pictureRect() {
  const box = document.querySelector('.screen').getBoundingClientRect();
  const k = Math.min(box.width / S.size[0], box.height / S.size[1]);
  const w = S.size[0] * k, h = S.size[1] * k;
  return { x: (box.width - w) / 2, y: (box.height - h) / 2, w, h, left: box.left };
}
function setCompare(at) {
  if (at === null && compareAt === null) return;
  compareAt = at;
  $('compare-btn').setAttribute('aria-pressed', String(at !== null));
  $('compare').hidden = at === null;
  placeCompare();
  invoke('set_compare', { at }).then(() => requestFrame(playhead));
}
function placeCompare() {
  if (compareAt === null) return;
  const r = pictureRect(), s = $('compare').style;
  s.left = `${r.x + r.w * compareAt - 1}px`; s.top = `${r.y}px`; s.height = `${r.h}px`;
  $('compare').setAttribute('aria-valuenow', String(Math.round(compareAt * 100)));
}
onResize(document.querySelector('.screen'), placeCompare);
onResize($('parade'), () => { if (S && S.open && ws === 'color') screens.color.moved(); });
$('compare-btn').addEventListener('click', () => setCompare(compareAt === null ? 0.5 : null));
$('compare').addEventListener('pointerdown', (e) => $('compare').setPointerCapture(e.pointerId));
$('compare').addEventListener('pointermove', (e) => {
  if (!$('compare').hasPointerCapture(e.pointerId)) return;
  const r = pictureRect();
  setCompare(Math.max(0.02, Math.min(0.98, (e.clientX - r.left - r.x) / r.w)));
});
$('compare').addEventListener('keydown', (e) => {
  if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
  e.preventDefault(); e.stopPropagation();
  setCompare(Math.max(0.02, Math.min(0.98, compareAt + (e.key === 'ArrowLeft' ? -0.02 : 0.02))));
});
$('grade-on').addEventListener('click', () => { grade.enabled = !grade.enabled; commitGrade(); });
$('grade-reset').addEventListener('click', () => { grade = structuredClone(NEUTRAL); commitGrade(); });

// ---------- clip strip ----------
function renderStrip() {
  const ol = $('strip-list'), list = pictureClips();
  const focus = ol.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  const scroll = ol.scrollLeft;
  ol.textContent = '';
  if (!list.length) ol.append(el('li', { className: 'empty' }, 'Belum ada klip gambar di timeline.'));
  for (const { c } of list) {
    const n = beatAt(c.start);
    const b = el('button', { type: 'button', className: c.id === gradeClip ? 'current' : '', title: c.name });
    b.dataset.id = c.id;
    b.setAttribute('aria-pressed', String(c.id === gradeClip));
    b.append(thumbCanvas(c.offline ? null : c.thumb), el('span', { className: 'strip-cap' },
      el('b', {}, c.name), el('span', { className: 'muted' }, n >= 0 ? `${n + 1} ${S.story[n].title}` : tc(c.start)),
      el('span', { className: 'muted' }, c.offline ? 'File pindah' : isNeutral(c.grade) ? 'Belum' : c.grade.enabled ? 'Dikoreksi' : 'Koreksi mati')));
    b.addEventListener('click', () => { stop(); selectedClip = c.id; if (playhead < c.start || playhead >= c.start + c.frames) seek(c.start); renderColor(); requestFrame(playhead); });
    ol.append(el('li', {}, b));
    if (focus === c.id) b.focus({ preventScroll: true });
  }
  ol.scrollLeft = scroll;
  renderWaitingThumbs();
}
function copyGrade(all) {
  const cur = findClip(gradeClip);
  const to = pictureClips().map((x) => x.c).filter((c) => c.id !== cur.id && (all || c.asset_id === cur.asset_id)).map((c) => c.id);
  call('copy_attributes', { from: cur.id, to, place: false }).then((r) => r && toast(`Koreksi disalin ke ${to.length} klip.`, true));
}
$('copy-same').addEventListener('click', () => copyGrade(false));
$('copy-all').addEventListener('click', () => copyGrade(true));

// ---------- scopes ----------
const loadScope = smallLoader((im) => { if (ws === 'color') { drawParade(im); drawVector(im); } });
function density(cv, W, H, plot) {
  cv.width = W; cv.height = H;
  const c = cv.getContext('2d'), out = c.createImageData(W, H), n = new Float32Array(W * H * 3);
  plot((x, y, ch) => { if (x >= 0 && x < W && y >= 0 && y < H) n[((y | 0) * W + (x | 0)) * 3 + ch] += 1; });
  // brightness follows how full the plot is, so a busy picture keeps its shape
  let sum = 0, used = 0;
  for (const v of n) if (v) { sum += v; used += 1; }
  const top = Math.max(3, Math.sqrt(used ? sum / used : 0) * 2.2);
  for (let i = 0; i < W * H; i += 1) {
    const v = [0, 1, 2].map((k) => Math.min(1, Math.sqrt(n[i * 3 + k]) / top));
    const w = Math.max(...v) * 0.35;
    out.data[i * 4] = 22 + 233 * Math.min(1, v[0] + w * (v[0] ? 0 : 1)); out.data[i * 4 + 1] = 22 + 233 * Math.min(1, v[1] + w * (v[1] ? 0 : 1)); out.data[i * 4 + 2] = 22 + 233 * Math.min(1, v[2] + w * (v[2] ? 0 : 1));
    out.data[i * 4 + 3] = 255;
  }
  c.putImageData(out, 0, 0);
  return c;
}
function drawParade(im) {
  const box = $('parade').getBoundingClientRect(), col = Math.max(40, Math.floor(box.width / 3)), W = col * 3, H = Math.max(60, Math.round(box.height)), k = (H - 1) / 255;
  const c = density($('parade'), W, H, (put) => {
    if (!im) return;
    for (let y = 0; y < im.height; y += 1) for (let x = 0; x < im.width; x += 1) {
      const i = (y * im.width + x) * 4;
      for (let ch = 0; ch < 3; ch += 1) put(ch * col + 4 + x * (col - 8) / im.width, H - 1 - im.data[i + ch] * k, ch);
    }
  });
  c.fillStyle = COL.muted; c.font = FONT;
  c.fillText('100', 4, 13); c.fillText('0', 4, H - 5);
}
function drawVector(im) {
  const N = 256, k = 118 / 0.5;
  const pos = (r, g, b) => {
    const y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    return [N / 2 + (b - y) / 1.8556 * k, N / 2 - (r - y) / 1.5748 * k];
  };
  const c = density($('vector'), N, N, (put) => {
    if (!im) return;
    for (let i = 0; i < im.data.length; i += 8) {
      const [x, y] = pos(im.data[i] / 255, im.data[i + 1] / 255, im.data[i + 2] / 255);
      put(x, y, 0); put(x, y, 1); put(x, y, 2);
    }
  });
  c.strokeStyle = COL.muted; c.lineWidth = 1;
  c.beginPath(); c.arc(N / 2, N / 2, 118, 0, 7); c.moveTo(10, N / 2); c.lineTo(N - 10, N / 2); c.moveTo(N / 2, 10); c.lineTo(N / 2, N - 10); c.stroke();
  // 123 degrees: the hue skin of every tone sits close to
  const a = 123 * Math.PI / 180;
  c.strokeStyle = COL.text;
  c.beginPath(); c.moveTo(N / 2, N / 2); c.lineTo(N / 2 + Math.cos(a) * 118, N / 2 - Math.sin(a) * 118); c.stroke();
}

function renderColor() {
  const cur = pickGradeClip();
  const locked = cur && cur.t.locked;
  gradeClip = cur ? cur.c.id : null;
  grade = cur ? structuredClone(cur.c.grade || NEUTRAL) : null;
  const why = !cur ? 'Pilih klip gambar di deretan bawah untuk mengoreksi warnanya.' : locked ? `Track ${cur.t.name} terkunci. Buka kuncinya di layar Edit.` : '';
  $('grade-none').textContent = why;
  $('grade-none').hidden = !why;
  for (const id of ['pane-basic', 'pane-curve', 'wheels', 'lut-list']) $(id).inert = !!why;
  for (const id of ['compare-btn', 'grade-on', 'grade-reset', 'copy-same', 'copy-all', 'curve-reset']) $(id).disabled = !!why;
  if (cur) {
    const n = pictureClips().findIndex((x) => x.c.id === cur.c.id) + 1;
    $('viewer-info').textContent = `Klip ${n}, ${cur.c.name}, Rec.709`;
    $('copy-same').textContent = `Salin ke klip ${cur.c.name} lain`;
    $('copy-same').disabled = locked || !pictureClips().some((x) => x.c.id !== cur.c.id && x.c.asset_id === cur.c.asset_id);
    $('copy-all').disabled = locked || pictureClips().length < 2;
    $('grade-on').setAttribute('aria-pressed', String(grade.enabled));
    $('grade-on').textContent = grade.enabled ? 'Aktif' : 'Mati';
    for (const [key] of BASIC) { basicEls[key].range.value = String(grade[key]); if (document.activeElement !== basicEls[key].num) basicEls[key].num.value = String(+grade[key].toFixed(2)); }
    drawWheels(); drawCurve();
  }
  renderLuts();
  renderStrip();
}
screens.color.render = renderColor;
screens.color.open = () => { requestAnimationFrame(() => { drawWheels(); drawCurve(); placeCompare(); }); };
screens.color.moved = () => {
  if (S.duration_frames) loadScope('small/' + playhead); else { drawParade(null); drawVector(null); }
  const top = topClipAt(playhead);
  // the playhead decides which clip is corrected
  const now = findClip(gradeClip);
  if (!playing && top && !top.c.compound && !(now && playhead >= now.start && playhead < now.start + now.frames)) { selectedClip = top.c.id; renderColor(); }
};
