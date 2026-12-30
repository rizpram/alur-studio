// Mix screen: one strip per audio track and the master, effects of the
// selected track, and loudness measured on the finished mix.
'use strict';

const FADER_MIN = -60, FADER_MAX = 6;
// taller steps near 0 dB, where the work happens
const faderPos = (db) => (db <= FADER_MIN ? 0 : db < -12 ? 0.55 * (db + 60) / 48 : 0.55 + 0.45 * (db + 12) / 18);
const faderDb = (p) => (p <= 0 ? FADER_MIN : p < 0.55 ? p / 0.55 * 48 - 60 : (p - 0.55) / 0.45 * 18 - 12);
const dbText = (db) => (db <= FADER_MIN ? 'Mati' : `${signed(db, 1)} dB`);
let mixTrack = null; // track id, or 'master'
const meterCh = new Map(); // track index or 'master' -> { db, hold }

function audioTracks() { return S.tracks.map((t, index) => ({ t, index })).filter((x) => x.t.kind === 'audio'); }
// tracks where someone speaks; the others drop under them
function speaks(t) { const l = audioTracks(); return l.some((x) => x.t.fx.speech) ? t.fx.speech : l[0].t.id === t.id; }
function fxSummary(fx, speech) {
  const out = [];
  if (fx.low_cut != null) out.push('Potong nada rendah');
  if (fx.eq) out.push('EQ');
  if (fx.compressor) out.push('Compressor');
  if (fx.duck_db != null && !speech) out.push('Turun saat dialog');
  return (out.join(', ') || 'Belum ada efek') + (fx.bypass && out.length ? ' (dilewati)' : '');
}
function fader(name, value, input, change) {
  const knob = el('i'), f = el('div', { className: 'fader', tabIndex: 0 }, knob);
  let v = value;
  const show = () => {
    knob.style.bottom = `${faderPos(v) * 100}%`;
    f.setAttribute('aria-valuenow', v.toFixed(1)); f.setAttribute('aria-valuetext', dbText(v));
  };
  for (const [k, x] of [['role', 'slider'], ['aria-orientation', 'vertical'], ['aria-label', `Volume ${name}`], ['aria-valuemin', FADER_MIN], ['aria-valuemax', FADER_MAX]]) f.setAttribute(k, x);
  const at = (e) => { const r = f.getBoundingClientRect(); v = Math.round(faderDb(Math.max(0, Math.min(1, (r.bottom - e.clientY) / r.height))) * 10) / 10; show(); input(v); };
  f.addEventListener('pointerdown', (e) => { if (e.button) return; f.setPointerCapture(e.pointerId); at(e); });
  f.addEventListener('pointermove', (e) => { if (f.hasPointerCapture(e.pointerId)) at(e); });
  f.addEventListener('pointerup', (e) => { if (f.hasPointerCapture(e.pointerId)) { f.releasePointerCapture(e.pointerId); change(v); } });
  f.addEventListener('dblclick', () => { v = 0; show(); change(v); });
  f.addEventListener('keydown', (e) => {
    const d = { ArrowUp: 0.5, ArrowDown: -0.5, PageUp: 3, PageDown: -3 }[e.key];
    if (!d) return;
    e.preventDefault(); e.stopPropagation();
    v = Math.max(FADER_MIN, Math.min(FADER_MAX, v + d)); show(); change(v);
  });
  show();
  return f;
}
function strip(o) {
  const out = el('output', {}, dbText(o.gain));
  const scale = el('div', { className: 'ch-scale' });
  scale.setAttribute('aria-hidden', 'true');
  for (const db of [6, 0, -12, -24, -48]) { const s = el('span', {}, db > 0 ? `+${db}` : String(db)); s.style.bottom = `${faderPos(db) * 100}%`; scale.append(s); }
  const cv = el('canvas');
  cv.dataset.meter = o.meter;
  cv.setAttribute('aria-hidden', 'true');
  const pick = el('button', { type: 'button', className: 'ch-name', title: `Tampilkan efek ${o.name}` }, el('b', {}, o.name), el('span', { className: 'muted' }, o.short));
  pick.addEventListener('click', () => { mixTrack = o.id; renderMix(); });
  pick.dataset.key = `pick${o.id}`;
  const f = fader(o.name, o.gain, (v) => { out.textContent = dbText(v); o.input(v); }, o.change);
  f.dataset.key = `fader${o.id}`;
  return el('section', { className: `ch${o.id === mixTrack ? ' current' : ''}${o.id === 'master' ? ' master' : ''}` }, pick,
    el('p', { className: 'ch-fx' }, o.fx), el('div', { className: 'ch-mid' }, scale, f, cv), o.pan || el('div', { className: 'ch-pan' }), el('div', { className: 'ch-foot' }, out, ...(o.buttons || [])));
}
function renderStrips() {
  const box = $('strips');
  // a rebuild under the pointer would drop the drag
  if (box.querySelector('.fader') && [...box.querySelectorAll('.fader')].some((f) => f.matches(':active'))) return;
  const focus = box.contains(document.activeElement) ? document.activeElement.dataset.key : null;
  box.textContent = '';
  const flag = (t, key, text, on, title) => {
    const b = el('button', { type: 'button', className: 'flag', title }, text);
    b.dataset.key = key + t.id;
    b.setAttribute('aria-pressed', String(on)); b.setAttribute('aria-label', `${title}, ${t.name}`);
    b.addEventListener('click', () => call('set_track', { trackId: t.id, [key]: !on }));
    return b;
  };
  audioTracks().forEach(({ t, index }) => {
    const sp = t.name.indexOf(' ');
    const pan = el('input', { type: 'range', min: '-1', max: '1', step: '0.05', value: String(t.pan) });
    const panText = (v) => (Math.abs(v) < 0.025 ? 'Tengah' : `${v < 0 ? 'Kiri' : 'Kanan'} ${Math.round(Math.abs(v) * 100)}`);
    const side = el('span', {}, panText(t.pan));
    pan.setAttribute('aria-label', `Pan ${t.name}`);
    pan.dataset.key = 'pan' + t.id;
    pan.addEventListener('input', () => { side.textContent = panText(+pan.value); setDraft({ op: 'set_track_mix', track_id: t.id, gain_db: null, pan: +pan.value, fx: null }); });
    pan.addEventListener('change', () => call('set_track_mix', { trackId: t.id, pan: +pan.value }));
    pan.addEventListener('dblclick', () => call('set_track_mix', { trackId: t.id, pan: 0 }));
    box.append(strip({
      id: t.id, name: sp < 0 ? t.name : t.name.slice(sp + 1), short: sp < 0 ? '' : t.name.slice(0, sp), meter: index, gain: Math.max(FADER_MIN, Math.min(FADER_MAX, t.gain_db)), fx: fxSummary(t.fx, speaks(t)),
      pan: el('div', { className: 'ch-pan' }, side, pan),
      buttons: [flag(t, 'muted', 'M', t.muted, 'Bisukan'), flag(t, 'solo', 'S', t.solo, 'Dengar track ini saja')],
      input: (v) => setDraft({ op: 'set_track_mix', track_id: t.id, gain_db: v <= FADER_MIN ? -96 : v, pan: null, fx: null }),
      change: (v) => call('set_track_mix', { trackId: t.id, gainDb: v <= FADER_MIN ? -96 : v }),
    }));
  });
  const m = S.master;
  box.append(strip({
    id: 'master', name: 'Master', short: 'Semua track', meter: 'master', gain: m.gain_db, fx: m.limiter_db == null ? 'Limiter mati' : `Limiter ${comma(m.limiter_db)} dBFS`,
    input: (v) => setDraft({ op: 'set_master', master: { ...m, gain_db: v } }), change: (v) => call('set_master', { master: { ...m, gain_db: v } }),
  }));
  if (focus) for (const e of box.querySelectorAll('[data-key]')) if (e.dataset.key === focus) e.focus({ preventScroll: true });
  drawStripMeters();
}

// ---------- meters ----------
function meterLevels(l) {
  const now = performance.now();
  const feed = (key, pair) => {
    const m = meterCh.get(key) || { db: [-Infinity, -Infinity], hold: [-Infinity, -Infinity], at: now };
    for (let i = 0; i < 2; i += 1) {
      const db = pair[i] > 0 ? 20 * Math.log10(pair[i]) : -Infinity;
      m.db[i] = Math.max(db, m.db[i] - (now - m.at) * 0.02);
      m.hold[i] = Math.max(m.hold[i], db);
    }
    m.at = now;
    meterCh.set(key, m);
  };
  feed('master', l.master);
  for (const [i, p] of l.tracks) feed(i, p);
  drawStripMeters();
  drawMeter();
}
function drawBars(cv, m, scale = faderPos) {
  const { c, w, h } = sized(cv);
  if (!h) return;
  const bw = (w - 2) / 2;
  for (let i = 0; i < 2; i += 1) {
    const x = i * (bw + 2);
    c.fillStyle = COL.gap; c.fillRect(x, 0, bw, h);
    if (!m) continue;
    const pos = (db) => Math.max(0, Math.min(1, scale(Math.max(FADER_MIN, db))));
    const y = pos(m.db[i]) * h;
    c.fillStyle = COL.wave; c.fillRect(x, h - y, bw, y);
    if (m.hold[i] > FADER_MIN) { c.fillStyle = m.hold[i] >= 0 ? COL.danger : COL.text; c.fillRect(x, Math.max(0, h - pos(m.hold[i]) * h), bw, 2); }
  }
}
function drawStripMeters() {
  if (ws !== 'mix') return;
  for (const cv of document.querySelectorAll('#strips canvas')) drawBars(cv, meterCh.get(cv.dataset.meter === 'master' ? 'master' : +cv.dataset.meter));
}
onResize($('strips'), drawStripMeters);

// ---------- effects ----------
function fxCheck(name, on, toggle, ...rows) {
  const c = el('input', { type: 'checkbox', checked: on });
  c.addEventListener('change', () => toggle(c.checked));
  const box = el('div', { className: 'fx-block' }, el('label', { className: 'check' }, c, name));
  if (on) box.append(...rows);
  return box;
}
function renderFx() {
  const body = $('fx-body');
  if (body.contains(document.activeElement) && document.activeElement.dataset.drag) return;
  const focus = body.contains(document.activeElement) ? [...body.querySelectorAll('input')].indexOf(document.activeElement) : -1;
  body.textContent = '';
  const master = mixTrack === 'master';
  $('fx-bypass').hidden = master;
  const row = (id, name, o, v) => { const r = rangeRow(id, name, o); r.set(v); return r; };
  if (master) {
    $('fx-title').textContent = 'Efek master';
    const m = S.master, lim = (v) => ({ op: 'set_master', master: { ...m, limiter_db: v } });
    body.append(fxCheck('Limiter', m.limiter_db != null, (on) => call('set_master', { master: { ...m, limiter_db: on ? -1 : null } }),
      row('fx-lim', 'Batas', { min: -12, max: 0, step: 0.1, rest: -1, format: (v) => `${comma(v)} dB`, input: (v) => setDraft(lim(v)), change: (v) => call('set_master', { master: { ...m, limiter_db: v } }) }, m.limiter_db ?? -1)),
    el('p', { className: 'muted' }, 'Limiter menahan puncak supaya tidak pecah saat diekspor.'));
  } else {
    const list = audioTracks(), i = list.findIndex((x) => x.t.id === mixTrack), t = list[i].t, fx = t.fx;
    $('fx-title').textContent = `Efek ${t.name}`;
    $('fx-bypass').setAttribute('aria-pressed', String(fx.bypass));
    const put = (p) => call('set_track_mix', { trackId: t.id, fx: { ...fx, ...p } });
    const draft = (p) => setDraft({ op: 'set_track_mix', track_id: t.id, gain_db: null, pan: null, fx: { ...fx, ...p } });
    const field = (id, name, min, max, step, rest, value, format, make) => row(id, name, { min, max, step, rest, format, input: (v) => draft(make(v)), change: (v) => put(make(v)) }, value);
    const db = (v) => `${signed(v, 1)} dB`;
    body.append(fxCheck('Potong nada rendah', fx.low_cut != null, (on) => put({ low_cut: on ? 90 : null }),
      field('fx-cut', 'Di bawah', 20, 400, 5, 90, fx.low_cut ?? 90, (v) => `${v} Hz`, (v) => ({ low_cut: v }))));
    const eq = fx.eq || { low: 0, mid: 0, high: 0 };
    body.append(fxCheck('EQ', !!fx.eq, (on) => put({ eq: on ? eq : null }),
      ...[['low', 'Rendah, 120 Hz'], ['mid', 'Tengah, 2,5 kHz'], ['high', 'Tinggi, 8 kHz']].map(([k, n]) => field('fx-' + k, n, -12, 12, 0.5, 0, eq[k], db, (v) => ({ eq: { ...eq, [k]: v } })))));
    const c = fx.compressor || { threshold_db: -18, ratio: 3, makeup_db: 0 };
    body.append(fxCheck('Compressor', !!fx.compressor, (on) => put({ compressor: on ? c : null }),
      field('fx-thr', 'Ambang', -48, 0, 1, -18, c.threshold_db, (v) => `${v} dB`, (v) => ({ compressor: { ...c, threshold_db: v } })),
      field('fx-ratio', 'Rasio', 1, 12, 0.5, 3, c.ratio, (v) => `${comma(v)}:1`, (v) => ({ compressor: { ...c, ratio: v } })),
      field('fx-make', 'Tambah', 0, 18, 0.5, 0, c.makeup_db, db, (v) => ({ compressor: { ...c, makeup_db: v } }))));
    if (!speaks(t)) body.append(fxCheck(`Turun saat ${list.filter((x) => speaks(x.t)).map((x) => x.t.name).join(', ')} bersuara`, fx.duck_db != null, (on) => put({ duck_db: on ? 12 : null }),
      field('fx-duck', 'Turun', 1, 30, 1, 12, fx.duck_db ?? 12, (v) => `${v} dB`, (v) => ({ duck_db: v }))));
  }
  if (focus >= 0) { const e = body.querySelectorAll('input')[focus]; if (e) e.focus({ preventScroll: true }); }
}
$('fx-bypass').addEventListener('click', () => { const t = S.tracks.find((x) => x.id === mixTrack); call('set_track_mix', { trackId: t.id, fx: { ...t.fx, bypass: !t.fx.bypass } }); });

// ---------- loudness ----------
const lufs = (v) => (v == null ? 'Tidak terdengar' : `${comma(v)} LUFS`);
function renderLoudness() {
  const m = S.loudness, target = +$('loud-target').value;
  const r = m && m.result;
  facts($('loud-facts'), r ? [['Rata-rata', lufs(r.integrated)], ['Rentang', `${comma(r.range)} LU`], ['Puncak', r.true_peak == null ? 'Tidak ada' : `${comma(r.true_peak)} dBTP`]] : []);
  $('loud-btn').textContent = r ? 'Ukur ulang' : 'Ukur';
  let text = 'Belum diukur. Pengukuran membaca seluruh suara timeline, atau rentang In sampai Out.';
  if (r) {
    const d = r.integrated == null ? null : r.integrated - target;
    text = d == null ? 'Suaranya terlalu pelan untuk dinilai.' : Math.abs(d) < 0.5 ? 'Sesuai target.' : `${d < 0 ? 'Kurang' : 'Lebih'} ${comma(Math.abs(d))} LU dari target.`;
    if (m.from > 0 || m.to < S.duration_frames) text += ` Diukur dari ${tc(m.from)} sampai ${tc(m.to)}.`;
    if (m.revision !== S.revision) text += ' Timeline sudah berubah sejak diukur.';
    if (r.clipped) text += ' Ada suara yang pecah.';
  }
  $('loud-note').textContent = text;
}
function workRange() {
  const a = markIn ?? 0, b = markOut ?? S.duration_frames;
  return b > a ? [a, b] : [0, S.duration_frames];
}
async function measureLoudness() {
  const [from, to] = workRange();
  $('loud-btn').disabled = true;
  await call('measure_loudness', { from, to });
  $('loud-btn').disabled = false;
}
$('loud-btn').addEventListener('click', measureLoudness);
$('loud-target').addEventListener('change', () => { renderLoudness(); saveLayout(); });

// ---------- automatic mix ----------
const ROLES = [['speech', 'Dialog'], ['music', 'Musik'], ['ambience', 'Suasana'], ['off', 'Jangan ubah']];
let mixRoles = {}, mixReport = null, mixing = false; // roles the user chose, by track id
function renderAuto() {
  const ul = $('mix-report');
  if (mixReport && (mixReport.path !== S.path || !mixReport.tracks.every((r) => S.tracks.some((t) => t.id === r.track)))) mixReport = null;
  const old = mixReport && mixReport.revision !== S.revision;
  $('mix-auto').textContent = mixReport ? 'Mix ulang' : 'Mix otomatis';
  $('mix-auto').disabled = mixing || !S.duration_frames;
  $('mix-note').textContent = mixReport ? (mixReport.changed ? 'Isi track diganti. Tekan Mix ulang untuk memakainya.' : old ? 'Mix sudah diubah sejak dihitung.' : 'Semua angka bisa diubah di mixer. Urungkan mengembalikan mix sebelumnya.')
    : $('mix-kind').value === 'music' ? 'Hanya menyamakan loudness ke target. Suara musiknya tidak diolah.'
      : 'Menyamakan volume dialog, menurunkan musik saat ada yang bicara, lalu menuju target. EQ dan pan tetap.';
  ul.textContent = '';
  for (const r of mixReport ? mixReport.tracks : []) {
    const t = S.tracks.find((x) => x.id === r.track);
    const pickRole = el('select', { disabled: t.locked }, ...ROLES.map(([v, n]) => el('option', { value: v, selected: v === (mixRoles[t.id] || r.role) }, n)));
    pickRole.setAttribute('aria-label', `Isi ${t.name}`);
    pickRole.addEventListener('change', () => { mixRoles[t.id] = pickRole.value; mixReport.changed = true; renderAuto(); saveLayout(); });
    const did = [];
    if (r.clips) did.push(Math.abs(r.clips[0] - r.clips[1]) < 0.1 ? `Klip ${signed(r.clips[0], 1)} dB` : `Klip ${signed(r.clips[0], 1)} sampai ${signed(r.clips[1], 1)} dB`);
    if (r.role !== 'off' && r.gain_db) did.push(`fader ${signed(r.gain_db, 1)} dB`);
    if (r.role !== 'off' && r.duck_db != null) did.push(`turun ${r.duck_db} dB saat ada yang bicara`);
    ul.append(el('li', {}, el('b', {}, t.name), pickRole, el('p', { className: 'muted' }, t.locked ? 'Terkunci, tidak diubah' : r.role === 'off' ? 'Tidak diubah' : did.join(', '))));
  }
}
$('mix-auto').addEventListener('click', async () => {
  mixing = true; renderAuto();
  const r = await call('auto_mix', { kind: $('mix-kind').value, target: +$('loud-target').value, roles: mixRoles });
  mixing = false;
  if (r) {
    mixReport = { tracks: r.auto_mix, revision: r.revision, path: r.path };
    toast(`Mix selesai, ${lufs(r.loudness.result.integrated)}. Urungkan mengembalikan mix sebelumnya.`, true);
  }
  renderAuto();
});
$('mix-kind').addEventListener('change', () => { if (mixReport) mixReport.changed = true; renderAuto(); saveLayout(); });
layoutParts.mix = {
  get: () => ({ target: $('loud-target').value, kind: $('mix-kind').value, roles: mixRoles }),
  set: (v) => {
    for (const [id, x] of [['loud-target', v.target], ['mix-kind', v.kind]]) if ([...$(id).options].some((o) => o.value === x)) $(id).value = x;
    mixRoles = v.roles || {};
  },
};

function renderMix() {
  const ids = audioTracks().map((x) => x.t.id);
  if (mixTrack !== 'master' && !ids.includes(mixTrack)) mixTrack = ids[0] || 'master';
  renderStrips(); renderFx(); renderLoudness(); renderAuto();
}
screens.mix.render = renderMix;
