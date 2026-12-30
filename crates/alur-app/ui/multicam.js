// Multicam screen: cameras lined up by sound, live switching.
'use strict';

let groupId = null, newGroup = false;
const camGrid = $('cam-grid');

function multicamAt(f) {
  for (const t of S.tracks) if (t.kind === 'video') { const c = clipAt(t, f); if (c && c.multicam) return { t, c }; }
  return null;
}
function activeGroup() {
  const at = multicamAt(playhead);
  const id = at ? at.c.multicam.group : groupId;
  return S.sync_groups.find((g) => g.id === id) || S.sync_groups[0] || null;
}
function cameras(g) { return g.members.map((m) => ({ ...m, a: assetById(m.asset) })).filter((m) => m.a).sort((x, y) => x.a.name.localeCompare(y.a.name)); }

// ---------- camera grid ----------
let gridFor = '';
function renderGrid() {
  const g = activeGroup(), cams = g ? cameras(g) : [];
  const key = cams.map((m) => m.asset + m.a.name + m.a.offline).join() + !!g;
  if (key !== gridFor) {
    gridFor = key;
    camGrid.textContent = '';
    for (let i = 0; i < 4; i += 1) {
      const m = cams[i];
      if (!m) {
        camGrid.append(el('div', { className: 'cam-empty' }, i === cams.length ? (g ? 'Kamera lain bisa ditambahkan dengan membuat grup baru' : 'Belum ada kamera yang disinkronkan. Pilih rekamannya di panel kanan.') : ''));
        continue;
      }
      const cv = el('canvas', { width: SMALL_W, height: SMALL_H });
      const b = el('button', { type: 'button', className: 'cam', title: `Pakai ${m.a.name} dari playhead (${i + 1})` }, cv, el('span', {}));
      b.dataset.asset = m.asset; b.dataset.name = `${i + 1}  ${m.a.name}`;
      b.addEventListener('click', () => switchTo(i));
      camGrid.append(b);
    }
  }
  markCurrent();
}
let marked = '';
function markCurrent() {
  const at = multicamAt(playhead);
  const key = `${at ? at.c.asset_id : ''}|${gridFor}`;
  if (key === marked) return;
  marked = key;
  for (const b of camGrid.querySelectorAll('.cam')) {
    const on = !!at && b.dataset.asset === at.c.asset_id;
    b.classList.toggle('current', on);
    b.setAttribute('aria-pressed', String(on));
    b.lastChild.textContent = b.dataset.name + (on ? ', dipakai' : '');
  }
  const g = activeGroup(), ul = $('cam-list'), held = ul.contains(document.activeElement);
  ul.replaceChildren(...(g ? cameras(g) : []).map((m, i) => {
    const on = !!at && m.asset === at.c.asset_id;
    const b = el('button', { type: 'button', title: `Pakai ${m.a.name} dari playhead (${i + 1})` }, el('span', { className: 'badge' }, String(i + 1)), el('span', {}, m.a.name), el('span', { className: 'muted' }, on ? 'Dipakai' : m.a.offline ? 'File pindah' : ''));
    b.setAttribute('aria-pressed', String(on));
    b.addEventListener('click', () => switchTo(i));
    return el('li', {}, b);
  }));
  if (!g) ul.append(el('li', { className: 'empty' }, 'Kamera muncul di sini setelah disinkronkan.'));
  if (held) { const b = ul.querySelector('[aria-pressed="true"]'); if (b) b.focus(); }
  if (ws === 'multicam') renderHeads();
}
// The cameras show the moment under the playhead; without a multicam clip
// there, the start of what the group shares.
function masterTime(g) {
  const at = multicamAt(playhead);
  if (at) return at.c.multicam.master_in + (playhead - at.c.start) / fpsNum();
  return Math.max(0, ...g.members.map((m) => -m.offset)) + 1;
}
let camBusy = false, camAgain = false;
async function loadCams() {
  if (camBusy) { camAgain = true; return; }
  camBusy = true;
  const g = activeGroup();
  if (g) {
    const t = masterTime(g);
    for (const b of [...camGrid.querySelectorAll('.cam')]) {
      const m = g.members.find((x) => x.asset === b.dataset.asset), ms = m ? Math.round((t + m.offset) * 1000) + 1 : -1;
      const c = b.querySelector('canvas').getContext('2d');
      const a = assetById(b.dataset.asset);
      if (ms < 0 || !a || a.offline) { c.clearRect(0, 0, SMALL_W, SMALL_H); continue; }
      try {
        const r = await fetch(alurUrl(`src/${b.dataset.asset}/${ms}`));
        if (r.ok) c.putImageData(new ImageData(new Uint8ClampedArray(await r.arrayBuffer()), SMALL_W, SMALL_H), 0, 0);
      } catch (e) { /* the next request tries again */ }
    }
  }
  camBusy = false;
  if (camAgain) { camAgain = false; loadCams(); }
}
async function switchTo(i) {
  const g = activeGroup(), cam = g && cameras(g)[i];
  if (!cam) return;
  const at = multicamAt(playhead);
  if (!at) { toast('Taruh playhead di klip multicam dulu, atau pakai Taruh di timeline.'); return; }
  if (at.c.asset_id === cam.asset) return;
  if (at.t.locked) { toast(`Track ${at.t.name} terkunci. Buka kuncinya dulu.`); return; }
  await call('switch_angle', { clipId: at.c.id, assetId: cam.asset, atFrame: playhead });
}

// ---------- sync panel ----------
function renderSync() {
  const g = activeGroup(), has = !!g, form = newGroup || !has;
  $('group-box').hidden = form;
  $('group-form').hidden = !form;
  $('group-cancel').hidden = !has;
  $('group-empty').textContent = '';
  if (form) { renderGroupForm(); return; }
  groupId = g.id;
  $('group-pick').hidden = S.sync_groups.length < 2;
  const sel = $('group-select');
  sel.textContent = '';
  for (const x of S.sync_groups) sel.append(el('option', { value: x.id, selected: x.id === g.id }, x.name));
  const master = assetById(g.master);
  $('sync-master').textContent = master ? master.name : 'Media sudah dihapus';
  const ul = $('sync-list');
  if (ul.contains(document.activeElement) && document.activeElement.tagName === 'INPUT') return;
  ul.textContent = '';
  cameras(g).forEach((m, i) => {
    const input = el('input', { type: 'number', step: '0.1', value: String(+(m.offset * fpsNum()).toFixed(2)), id: `off-${i}` });
    input.addEventListener('change', () => { const v = parseFloat(input.value); input.blur(); if (Number.isFinite(v)) call('set_offset', { group: g.id, assetId: m.asset, frames: v }).then(loadCams); else renderSync(); });
    const again = el('button', { type: 'button' }, 'Sync ulang');
    again.addEventListener('click', () => runSync(g.master, [m.asset], g.id));
    const state = m.confidence == null ? 'Digeser manual' : m.review ? 'Perlu dicek' : 'Cocok';
    const li = el('li', { className: 'sync-cam' }, el('header', {}, el('strong', {}, m.a.name), el('span', { className: m.review ? 'error' : 'muted' }, state)),
      el('div', { className: 'row' }, el('label', { htmlFor: `off-${i}`, className: 'muted' }, 'Geser (frame)'), input, again));
    if (m.checks && m.checks.length === 3) li.append(el('div', { className: 'row tnum muted' }, ...['Awal', 'Tengah', 'Akhir'].map((n, k) => el('span', {}, `${n} ${comma(Math.abs(m.checks[k]) < 0.05 ? 0 : m.checks[k])} fr`))));
    if (m.review && m.checks) li.append(el('p', { className: 'muted' }, Math.abs(m.checks[2] - m.checks[0]) > 0.5 ? 'Makin bergeser sampai akhir rekaman. Potong lalu geser bagian akhirnya, atau sinkronkan per bagian.' : 'Suaranya kurang mirip dengan acuan. Bandingkan gerak bibir sebelum dipakai.'));
    ul.append(li);
  });
  $('group-remove').disabled = S.tracks.some((t) => t.clips.some((c) => c.multicam && c.multicam.group === g.id));
  $('group-remove').title = $('group-remove').disabled ? 'Masih dipakai di timeline' : '';
}
function renderGroupForm() {
  const sound = S.assets.filter((a) => a.has_audio && !a.offline);
  const cams = sound.filter((a) => a.has_video);
  const ok = cams.length > 0 && sound.length > 1;
  $('group-go').disabled = !ok;
  if (!ok) $('group-empty').textContent = 'Butuh satu rekaman suara utama dan minimal satu kamera yang juga merekam suara. Impor dulu di layar Edit.';
  const sel = $('group-master'), keep = sel.value;
  const best = sound.find((a) => a.id === keep) || sound.find((a) => !a.has_video) || sound[0];
  sel.textContent = '';
  for (const a of sound) sel.append(el('option', { value: a.id, selected: a === best }, a.name));
  const box = $('group-cams'), on = new Map([...box.querySelectorAll('input')].map((i) => [i.value, i.checked]));
  for (const e of [...box.querySelectorAll('label')]) e.remove();
  for (const a of cams) {
    if (best && a.id === best.id) continue;
    box.append(el('label', { className: 'check' }, el('input', { type: 'checkbox', value: a.id, checked: on.get(a.id) ?? true }), a.name));
  }
}
$('group-master').addEventListener('change', renderGroupForm);
$('group-select').addEventListener('change', (e) => { groupId = e.target.value; renderMulticam(); loadCams(); });
$('group-new').addEventListener('click', () => { newGroup = true; renderSync(); $('group-master').focus(); });
$('group-cancel').addEventListener('click', () => { newGroup = false; renderSync(); });
$('group-remove').addEventListener('click', () => call('remove_group', { group: activeGroup().id }));
async function runSync(master, cams, group) {
  const before = new Set(S.sync_groups.map((g) => g.id));
  const r = await call('sync_cameras', { master, cameras: cams, group });
  if (!r) return;
  newGroup = false;
  const made = r.sync_groups.find((g) => !before.has(g.id));
  if (made) groupId = made.id;
  renderMulticam(); loadCams();
}
$('group-form').addEventListener('submit', (e) => {
  e.preventDefault();
  const cams = [...$('group-cams').querySelectorAll('input:checked')].map((i) => i.value);
  runSync($('group-master').value, cams, null);
});
$('mc-place').addEventListener('click', async () => {
  const r = await call('place_multicam', { group: activeGroup().id, atFrame: playhead, videoTrack: target.video, audioTrack: target.audio });
  if (r) { zoomFit(); seek(playhead); }
});
function renderMulticam() { renderSync(); renderGrid(); renderPauses(); }
screens.multicam.render = renderMulticam;
screens.multicam.moved = () => { markCurrent(); loadCams(); };
// Timeline rows of this screen: one per camera, only the used parts filled.
function angleRows() {
  const g = activeGroup();
  if (!g) return null;
  const track = S.tracks.find((t) => t.kind === 'video' && t.clips.some((c) => c.multicam && c.multicam.group === g.id));
  return track ? cameras(g).map((m, i) => ({ track, angle: m.asset, name: String(i + 1), role: m.a.name, offset: m.offset, w: 60 })) : null;
}
