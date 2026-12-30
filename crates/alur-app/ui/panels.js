// Media bin, inspector, versions and status bar.
'use strict';

// ---------- media bin ----------
function assetStatus(a) {
  if (a.offline) return { short: 'File pindah', bad: true, long: `${a.file} tidak ada di lokasi semula. Cari foldernya lewat bar bawah, atau pilih filenya di sini.`, gone: true };
  if (!a.has_video) return { short: 'Siap' };
  const p = a.proxy;
  if (p.state === 'queued') return { short: 'Antre proxy' };
  if (p.state === 'running') return { short: `Proxy ${Math.round(p.progress * 100)}%` };
  if (p.state === 'failed') return { short: 'Proxy gagal', bad: true, long: p.error || 'Proxy gagal dibuat.', retry: true };
  return { short: 'Siap' };
}
let binWant = 'all'; // which part of the media is listed
const ICON = {
  all: 'M2 3.5h12v9H2zM2 6h12',
  fav: 'm8 2.2 1.8 3.7 4.1.6-3 2.9.7 4L8 11.5l-3.6 1.9.7-4-3-2.9 4.1-.6z',
  video: 'M2 4h8.5v8H2zM10.5 7 14 5v6l-3.5-2',
  audio: 'M2.5 6.5v3M5.3 4v8M8 2.5v11M10.7 5v6M13.5 6.5v3',
  folder: 'M1.5 4V13h13V5.2H7.8L6.4 3.5H1.5z',
  eye: 'M1.5 8C4 3.8 12 3.8 14.5 8 12 12.2 4 12.2 1.5 8zM8 6.2a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6z',
  hidden: 'M1.5 8C4 3.8 12 3.8 14.5 8 12 12.2 4 12.2 1.5 8zM2.5 13.5l11-11',
  ok: 'M2.5 8.5 6 12l7.5-8',
  warn: 'M8 2 15 14H1zM8 6.5v3.5M8 11.6v.9',
  lock: 'M4 7V5a4 4 0 0 1 8 0v2M3 7h10v7H3z',
  sound: 'M2 6v4h2.5L8 13V3L4.5 6zM10.5 5.5a3.5 3.5 0 0 1 0 5M12.5 3.5a6.3 6.3 0 0 1 0 9',
  text: 'M2 3.5h12v9H2zM4.5 8.2h7M4.5 10.3h4',
};
function icon(name) {
  const ns = 'http://www.w3.org/2000/svg', s = document.createElementNS(ns, 'svg'), p = document.createElementNS(ns, 'path');
  s.setAttribute('viewBox', '0 0 16 16'); s.setAttribute('aria-hidden', 'true');
  p.setAttribute('d', ICON[name]);
  s.append(p);
  return s;
}
function renderBin() {
  const q = $('bin-search').value.trim().toLowerCase();
  const folders = [...new Set(S.assets.map((a) => a.bin).filter(Boolean))].sort((a, b) => a.localeCompare(b));
  $('bin-names').textContent = '';
  for (const f of folders) $('bin-names').append(el('option', { value: f }));
  if (binWant.startsWith('bin:') && !folders.includes(binWant.slice(4))) binWant = 'all';
  const keepIn = (a, want) => (want === 'fav' ? a.favorite : want === 'video' ? a.has_video : want === 'audio' ? !a.has_video : want.startsWith('bin:') ? a.bin === want.slice(4) : true);
  const list = S.assets.filter((a) => a.name.toLowerCase().includes(q) && keepIn(a, binWant));
  // Proxy progress brings a new state several times a second. A button that is
  // replaced between press and release loses its click, so what is still right
  // stays in the page.
  const parts = [['all', 'Semua'], ['fav', 'Favorit'], ['video', 'Video'], ['audio', 'Audio'], ...folders.map((f) => ['bin:' + f, f])].map(([v, t]) => [v, t, S.assets.filter((a) => keepIn(a, v)).length]);
  const box = $('bin-folders'), held = box.contains(document.activeElement) ? document.activeElement.dataset.bin : null;
  const same = box.dataset.shown === JSON.stringify([parts, binWant]);
  if (!same) { box.textContent = ''; box.dataset.shown = JSON.stringify([parts, binWant]); }
  for (const [v, t, n] of same ? [] : parts) {
    const b = el('button', { type: 'button', title: t }, icon(v.startsWith('bin:') ? 'folder' : v), el('span', {}, t), el('span', { className: 'n' }, String(n)));
    b.dataset.bin = v;
    b.setAttribute('aria-pressed', String(v === binWant));
    b.addEventListener('click', () => { binWant = v; renderBin(); });
    box.append(el('li', {}, b));
    if (held === v) b.focus();
  }
  const ul = $('bin-list');
  const focus = ul.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  const old = new Map([...ul.querySelectorAll('.bin-item')].map((b) => [b.dataset.id, b]));
  $('bin-empty').hidden = S.assets.length > 0;
  $('bin-nomatch').hidden = !(S.assets.length && !list.length);
  $('bin-nomatch').textContent = q ? `Tidak ada media bernama "${$('bin-search').value.trim()}"${binWant === 'all' ? '' : ' di pilihan ini'}.` : binWant === 'fav' ? 'Belum ada favorit. Pilih media, lalu tekan Favorit.' : 'Tidak ada media di pilihan ini.';
  if (selectedAsset && !assetById(selectedAsset)) selectedAsset = null;
  const rows = list.map((a) => {
    let b = old.get(a.id);
    // a file that went missing or came back gets a new picture
    if (!b || b.dataset.offline !== String(!!a.offline)) b = binRow(a);
    const st = assetStatus(a), put = (e, text) => { if (e.textContent !== text) e.textContent = text; };
    b.title = a.name;
    put(b.querySelector('.bin-name'), a.name);
    put(b.querySelector('.bin-time'), shortTime(a.duration_frames));
    const status = b.querySelector('.bin-status');
    put(status, st.short);
    status.className = 'bin-status ' + (st.bad ? 'error' : 'muted');
    b.setAttribute('aria-pressed', String(a.id === selectedAsset));
    return b;
  });
  const now = [...ul.querySelectorAll('.bin-item')];
  if (now.length !== rows.length || rows.some((b, i) => b !== now[i])) {
    ul.replaceChildren(...rows.map((b) => el('li', {}, b)));
    const b = focus && rows.find((x) => x.dataset.id === focus);
    if (b) b.focus();
  }
  renderBinThumbs();
  renderBinDetail();
}
function binRow(a) {
  const pic = el('canvas', { className: 'bin-thumb' + (a.offline ? ' missing' : ''), width: 160, height: 90 });
  pic.dataset.asset = a.id;
  pic.setAttribute('aria-hidden', 'true');
  const b = el('button', { type: 'button', className: 'bin-item' },
    pic, el('span', { className: 'bin-name' }), el('span', { className: 'bin-time tnum' }), el('span', { className: 'bin-status' }));
  b.dataset.id = a.id;
  b.dataset.offline = String(!!a.offline);
  b.addEventListener('click', () => { selectedAsset = a.id; renderBin(); renderInspector(); showPicked(); });
  b.addEventListener('dblclick', () => place(false));
  return b;
}
// the details below take room, which must not hide what was just picked
function showPicked() { const b = $('bin-list').querySelector('[aria-pressed="true"]'); if (b) b.scrollIntoView({ block: 'nearest' }); }
function renderBinThumbs() {
  if (!S || !S.open) return;
  for (const pic of document.querySelectorAll('.bin-thumb')) {
    const a = assetById(pic.dataset.asset);
    if (!a || a.offline || pic.dataset.done) continue;
    const c = pic.getContext('2d');
    if (a.has_video) {
      const im = thumb(a.id, Math.min(25, Math.floor(a.duration_frames / 2)));
      if (!im) continue;
      c.drawImage(im, 0, 0, 160, 90);
    } else {
      const p = wave(a.id);
      if (!p) continue;
      c.fillStyle = COL['clip-audio']; c.fillRect(0, 0, 160, 90);
      c.fillStyle = COL.wave;
      const n = p.length / 160;
      for (let x = 0; x < 160; x += 1) {
        let m = 0;
        for (let i = Math.floor(x * n); i < (x + 1) * n; i += 1) if (p[i] > m) m = p[i];
        const v = Math.max(1, m / 255 * 78);
        c.fillRect(x, 45 - v / 2, 1, v);
      }
    }
    pic.dataset.done = '1';
  }
}
function trackShort(id) { const t = S.tracks.find((x) => x.id === id); return t ? t.name.split(' ')[0] : null; }
function renderBinDetail() {
  const a = selectedAsset && assetById(selectedAsset);
  $('bin-detail').hidden = !a;
  if (!a) return;
  const st = assetStatus(a);
  $('bin-meta').textContent = [a.video, a.has_audio ? 'dengan audio' : a.has_video ? 'tanpa audio' : '', tc(a.duration_frames)].filter(Boolean).join(' · ');
  $('bin-problem').hidden = !st.long;
  $('bin-problem').textContent = st.long || '';
  $('retry-btn').hidden = !st.retry;
  $('relink-file-btn').hidden = !st.gone;
  $('insert-btn').hidden = $('overwrite-btn').hidden = !!st.gone;
  $('target-note').hidden = !!st.gone;
  const to = [a.has_video && trackShort(target.video), a.has_audio && trackShort(target.audio)].filter(Boolean);
  $('target-note').textContent = to.length ? `Tujuan: ${to.join(' dan ')}. Klik nama track untuk menggantinya.` : 'Belum ada track tujuan. Klik nama track, misalnya V1.';
  $('fav-btn').setAttribute('aria-pressed', String(a.favorite));
  if (document.activeElement !== $('bin-name') || $('bin-name').dataset.for !== a.id) $('bin-name').value = a.bin || '';
  $('bin-name').dataset.for = a.id;
  for (const id of ['insert-btn', 'overwrite-btn']) $(id).disabled = a.offline || !to.length;
}
function place(overwrite) {
  if (!selectedAsset) return;
  const a = assetById(selectedAsset);
  if (a.offline) return;
  call('insert_asset', { assetId: a.id, atFrame: playhead, videoTrack: target.video, audioTrack: target.audio, overwrite });
}
$('insert-btn').addEventListener('click', () => place(false));
$('overwrite-btn').addEventListener('click', () => place(true));
$('retry-btn').addEventListener('click', () => call('retry_proxy', { assetId: selectedAsset }));
$('bin-search').addEventListener('input', renderBin);
$('fav-btn').addEventListener('click', () => call('set_asset_meta', { assetId: selectedAsset, favorite: !assetById(selectedAsset).favorite }));
$('bin-name').addEventListener('change', (e) => call('set_asset_meta', { assetId: e.target.dataset.for, bin: e.target.value.trim() }));
$('import-btn').addEventListener('click', async () => {
  let paths = await pick({ multiple: true, title: 'Impor media' });
  if (!paths) return;
  if (!Array.isArray(paths)) paths = [paths];
  const r = await call('import_media', { paths });
  if (r && r.import_errors && r.import_errors.length) {
    toast(r.import_errors.map((e) => `${e.path}: ${e.error}`).join(' | '));
  }
});

// ---------- inspector ----------
function facts(dl, pairs) {
  dl.textContent = '';
  for (const [k, v] of pairs) dl.append(el('dt', {}, k), el('dd', {}, v));
}
function select(id) {
  if (id !== selectedClip) closeCompoundForm();
  selectedClip = id;
  selectedText = null;
  renderInspector();
  drawTimeline();
}
function replaceProblem(cl, track) {
  const a = selectedAsset && assetById(selectedAsset);
  if (cl.compound) return 'Buka compound dulu untuk mengganti isinya.';
  if (!a) return 'Pilih media pengganti di panel Media.';
  if (a.offline) return 'File media itu pindah, jadi belum bisa dipakai.';
  if (!(track.kind === 'video' ? a.has_video : a.has_audio)) return `${a.name} tidak punya ${track.kind === 'video' ? 'gambar' : 'audio'}.`;
  if (a.duration_frames < cl.frames) return `${a.name} lebih pendek dari klip ini.`;
  return null;
}
const TEXT_NOTE = {
  title: 'Besar di tengah gambar.',
  lower_third: 'Kiri bawah. Baris pertama nama, baris berikutnya lebih kecil untuk jabatan.',
  caption: 'Bawah tengah. Di Deliver dipilih per versi: masuk ke gambar atau jadi file SRT.',
  chart: 'Satu baris per batang, misalnya "Jakarta: 45%". Baris pertama tanpa angka jadi judul.',
  counter: 'Baris pertama angkanya, misalnya "Rp 1.250.000". Baris berikutnya keterangan.',
};
function selectText(id) { select(null); selectedText = id; renderInspector(); drawTimeline(); }
const TEXT_MOTIONS = [['none', 'Diam'], ['fade', 'Muncul pelan'], ['rise', 'Naik per baris'], ['slide', 'Geser dari kiri'], ['type', 'Diketik'], ['words', 'Kata demi kata'], ['highlight', 'Sorot kata']];
const NUMBER_MOTIONS = [['none', 'Diam'], ['grow', 'Tumbuh dari nol']];
const hexOf = (c) => '#' + c.map((v) => v.toString(16).padStart(2, '0')).join('');
function motionNote(t) {
  if (t.style === 'caption' && (t.motion === 'words' || t.motion === 'highlight')) return 'Waktu tiap kata dikira-kira dari panjang katanya.';
  return t.motion === 'none' ? '' : 'Keluar dengan memudar.';
}
const currentText = () => S.subtitles.find((t) => t.id === selectedText);
function renderText(t) {
  const e = $('text-body');
  if (document.activeElement !== e) e.value = t.text;
  $('text-style').value = t.style;
  $('text-note').textContent = TEXT_NOTE[t.style];
  const numbers = t.style === 'chart' || t.style === 'counter', m = $('text-motion');
  if (m.dataset.numbers !== String(numbers)) {
    m.dataset.numbers = String(numbers);
    m.replaceChildren(...(numbers ? NUMBER_MOTIONS : TEXT_MOTIONS).map(([v, l]) => el('option', { value: v }, l)));
  }
  m.value = t.motion;
  $('text-accent-row').hidden = t.style !== 'chart' && t.motion !== 'highlight';
  $('text-accent').value = hexOf(t.accent);
  $('motion-note').textContent = motionNote(t);
  facts($('text-facts'), [['Mulai', tc(t.start)], ['Selesai', tc(t.end)]]);
  if (document.activeElement !== $('text-len')) $('text-len').value = String(+((t.end - t.start) / fpsNum()).toFixed(2));
}
function saveText(change) {
  const t = { ...currentText(), ...change };
  return call('set_text', { id: t.id, text: t.text, style: t.style, motion: t.motion, accent: t.accent, start: t.start, end: t.end });
}
const TITLES = [
  ['title', 'Judul', 'Judul baru', 'none', ''], ['lower_third', 'Nama', 'Nama lengkap\nJabatan', 'slide', 'low'], ['caption', 'Subtitle', 'Subtitle baru', 'none', 'cap'],
  ['chart', 'Grafik batang', 'Judul grafik\nContoh A: 40\nContoh B: 25', 'grow', 'bars'], ['counter', 'Angka berjalan', '100\nKeterangan', 'grow', ''],
];
for (const [style, name, , , look] of TITLES) {
  const face = el('span', { className: `face ${look}` }, ...(look === 'bars' ? [el('i'), el('i'), el('i')] : [style === 'counter' ? '100' : style === 'caption' ? 'Baris subtitle' : name]));
  face.setAttribute('aria-hidden', 'true');
  const b = el('button', { type: 'button' }, face, el('b', {}, name));
  b.addEventListener('click', () => addTitle(style));
  $('title-list').append(el('li', {}, b));
}
async function addTitle(style = 'title') {
  const [, , text, motion] = TITLES.find((t) => t[0] === style);
  const old = new Set(S.subtitles.map((t) => t.id));
  const r = await call('set_text', { id: null, text, style, motion, accent: [242, 178, 51], start: playhead, end: playhead + Math.round(3 * fpsNum()) });
  if (!r) return;
  showTab('clip');
  selectText(r.subtitles.find((t) => !old.has(t.id)).id);
  $('text-body').focus(); $('text-body').select();
}
$('title-btn').addEventListener('click', () => addTitle());
$('text-body').addEventListener('change', (e) => { if (e.target.value.trim()) saveText({ text: e.target.value }); else { e.target.value = currentText().text; toast('Teks tidak boleh kosong. Pakai Hapus teks untuk membuangnya.'); } });
// A chart or counter needs numbers: a text without them gets rows to type over.
$('text-style').addEventListener('change', async (e) => {
  const style = e.target.value, t = currentText(), first = t.text.split('\n')[0];
  const change = { style };
  if (style === 'chart' && !/:.*\d/.test(t.text)) change.text = `${first}\nContoh A: 40\nContoh B: 25`;
  if (style === 'counter' && !/\d/.test(first)) change.text = `100\n${t.text}`;
  if ((style === 'chart' || style === 'counter') && t.motion === 'none') change.motion = 'grow';
  if (!await saveText(change)) renderInspector();
});
$('text-motion').addEventListener('change', (e) => saveText({ motion: e.target.value }));
$('text-accent').addEventListener('change', (e) => saveText({ accent: [1, 3, 5].map((i) => parseInt(e.target.value.slice(i, i + 2), 16)) }));
$('text-play').addEventListener('click', () => { stop(); seek(currentText().start); play(1); });
$('auto-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const r = await call('auto_motion', { moving: $('auto-moving').checked, titles: $('auto-titles').checked });
  if (!r) return;
  const { moved, titles } = r.auto_motion;
  const parts = [titles && `${titles} judul ditambahkan`, moved && `${moved} teks digerakkan`].filter(Boolean).join(', ');
  toast(`${parts[0].toUpperCase()}${parts.slice(1)}. Tekan Urungkan untuk membatalkan.`, true);
  requestFrame(playhead);
});
$('text-len').addEventListener('change', (e) => { const n = Math.round(parseFloat(e.target.value) * fpsNum()); if (n > 0) saveText({ end: currentText().start + n }); });
$('text-in').addEventListener('click', () => saveText({ start: playhead }));
$('text-out').addEventListener('click', () => saveText({ end: playhead }));
$('text-del').addEventListener('click', () => saveText({ text: '' }));
// a field left empty shows its real value again; nothing else is redrawn here,
// because a button changed between press and release loses its click
$('pane-clip').addEventListener('focusout', (e) => { if (e.target.type === 'number' && e.target.value === '') setTimeout(() => S && S.open && renderInspector()); });
function renderInspector() {
  const text = currentText();
  if (!text) selectedText = null;
  $('text-pane').hidden = !text;
  if (text) { $('clip-none').hidden = $('clip-pane').hidden = true; renderText(text); return; }
  const cl = selectedClip && findClip(selectedClip);
  if (selectedClip && !cl) { selectedClip = null; closeCompoundForm(); }
  $('clip-none').hidden = !!cl;
  $('clip-pane').hidden = !cl;
  if (!cl) {
    facts($('seq-facts'), [['Sequence', S.sequence], ['Ukuran', S.size.join(' x ')], ['Frame rate', `${+fpsNum().toFixed(3)} fps`], ['Durasi', tc(S.duration_frames)]]);
    renderShape();
    renderArchiveSize();
    return;
  }
  const t = trackOf(cl.id);
  $('clip-name').textContent = cl.name;
  $('clip-kind').textContent = cl.compound ? `Compound clip berisi ${cl.compound} klip` : cl.offline ? 'File asli pindah' : `${t.kind === 'video' ? 'Video' : 'Audio'} di ${t.name}${cl.linked ? ', terhubung dengan pasangannya' : ''}`;
  const lock = lockOver(cl.start, cl.start + cl.frames);
  $('clip-lock').hidden = !lock;
  if (lock) $('clip-lock-text').textContent = `Terkunci dari Alur AI, ${((lock.end - lock.start) / fpsNum()).toFixed(1).replace('.', ',')} detik`;
  facts($('clip-facts'), [['Mulai', tc(cl.start)], ['Durasi', tc(cl.frames)], [cl.compound ? 'Masuk isi' : 'Masuk sumber', tc(cl.source_in)]]);
  $('gain-block').hidden = t.kind !== 'audio';
  if (document.activeElement !== $('gain')) $('gain').value = String(+cl.gain_db.toFixed(2));
  for (const [id, v] of [['fade-in', cl.fade_in], ['fade-out', cl.fade_out]]) {
    if (document.activeElement !== $(id)) $(id).value = String(+(v / fpsNum()).toFixed(2));
    $(id).disabled = t.locked;
    $(id).max = String(cl.frames / fpsNum());
  }
  const video = t.kind === 'video', held = cl.speed === 0;
  $('speed-block').hidden = !!cl.compound;
  if (document.activeElement !== $('speed')) $('speed').value = held ? '' : String(+(Math.abs(cl.speed) * 100).toFixed(1));
  $('speed-back').checked = cl.speed < 0;
  $('speed').disabled = $('speed-back').disabled = t.locked || held;
  const ramped = cl.ramp.length > 0;
  $('ramp-on').checked = ramped;
  $('ramp-on').disabled = t.locked || held || cl.speed < 0;
  $('ramp-row').hidden = !ramped;
  $('speed-row').hidden = $('speed-back-row').hidden = ramped;
  if (ramped) for (const [id, at] of [['ramp-from', 0], ['ramp-to', cl.frames]]) {
    if (document.activeElement !== $(id)) $(id).value = String(rampPercent(cl, at));
    $(id).disabled = t.locked;
  }
  $('freeze-btn').hidden = !video || held;
  $('freeze-btn').disabled = t.locked;
  $('speed-note').textContent = held ? 'Gambar diam. Tarik ujung klip untuk mengatur lamanya.'
    : `${cl.speed < 0 ? 'Matikan Putar mundur untuk memakai kecepatan bertahap. ' : ''}Klip sesudahnya ikut bergeser${cl.linked || !video ? ', dan nada suara ikut berubah' : ''}.`;
  $('place-block').hidden = $('blend-row').hidden = !video;
  $('blend-note').hidden = !video;
  if (video) {
    renderFraming(cl, t);
    renderPlace(cl, t);
    const chroma = cl.chroma || { color: [60, 160, 70], similarity: 0.15, smoothness: 0.08 };
    $('chroma-block').hidden = !!cl.compound;
    $('chroma-on').checked = !!cl.chroma;
    $('chroma-on').disabled = t.locked;
    const hex = '#' + chroma.color.map((v) => v.toString(16).padStart(2, '0')).join('');
    if (document.activeElement !== $('chroma-color')) $('chroma-color').value = hex;
    for (const [id, v] of [['chroma-similarity', chroma.similarity], ['chroma-smoothness', chroma.smoothness]]) {
      if (document.activeElement !== $(id)) $(id).value = String(+(v * 100).toFixed(1));
      $(id).disabled = t.locked || !cl.chroma;
    }
    $('chroma-color').disabled = t.locked || !cl.chroma;
    $('chroma-note').textContent = cl.compound
      ? 'Chroma key belum berlaku untuk compound clip. Buka dulu klipnya.'
      : 'Warna yang cocok menjadi transparan dan gambar di track bawahnya terlihat.';
    const prev = t.clips.find((x) => x.start + x.frames === cl.start);
    const why = !prev ? 'Lebur butuh klip lain yang menempel di depannya pada track yang sama.' : prev.compound ? 'Klip di depannya compound. Buka dulu untuk memakai lebur.' : '';
    if (document.activeElement !== $('blend')) $('blend').value = String(+(cl.dissolve / fpsNum()).toFixed(2));
    $('blend').disabled = t.locked || (!!why && !cl.dissolve);
    $('blend').max = String(cl.frames / fpsNum());
    $('blend-note').textContent = why || `Lebur dari ${prev.name} memakai sisa rekamannya setelah titik potong.`;
  }
  const from = attrFrom && findClip(attrFrom);
  $('copy-attr').disabled = !!cl.compound;
  $('paste-attr').disabled = !from || from.id === cl.id || t.locked || trackOf(from.id).kind !== t.kind;
  $('paste-attr').textContent = from ? `Tempel setelan dari ${from.name}` : 'Tempel setelan';
  $('paste-attr').title = from ? '' : 'Salin setelan klip lain dulu';
  $('gain').disabled = t.locked;
  const why = replaceProblem(cl, t);
  const a = selectedAsset && assetById(selectedAsset);
  $('replace-btn').textContent = a && !cl.compound ? `Ganti dengan ${a.name}` : 'Ganti media';
  $('replace-btn').disabled = !!why || t.locked;
  $('replace-note').textContent = why || 'Posisi dan durasi klip tetap, media baru dipakai dari awal.';
  $('compound-btn').hidden = !!cl.compound || !$('compound-form').hidden;
  $('expand-btn').hidden = !cl.compound;
  $('lock-btn').textContent = lock ? 'Buka kunci Alur AI' : 'Kunci dari Alur AI';
  for (const id of ['compound-btn', 'expand-btn', 'del-clip-btn']) $(id).disabled = t.locked;
}
$('replace-btn').addEventListener('click', async () => {
  if (await call('replace_clip', { clipId: selectedClip, assetId: selectedAsset })) seek(playhead);
});
$('gain').addEventListener('change', (e) => {
  const v = parseFloat(e.target.value);
  if (Number.isFinite(v)) call('set_clip_gain', { clipId: selectedClip, gainDb: v });
  else renderInspector();
});
for (const id of ['fade-in', 'fade-out']) {
  $(id).addEventListener('change', () => {
    const [a, b] = ['fade-in', 'fade-out'].map((x) => Math.round(parseFloat($(x).value) * fpsNum()));
    if (a >= 0 && b >= 0) call('set_clip_fades', { clipId: selectedClip, fadeIn: a, fadeOut: b }).then((r) => r || renderInspector());
    else renderInspector();
  });
}
const FULL = { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1, crop: [0, 0, 0, 0], mask: null, blend: 'normal' };
const PLACE = [['x', 100], ['y', 100], ['scale', 100], ['rotation', 1], ['opacity', 100]];
const MASK = ['x', 'y', 'w', 'h', 'feather'];
const placeOf = (cl) => cl.keys.length ? placeAt(cl, playhead) : cl.place || FULL;
// The same sum as `place_at` in the engine; it fills the fields, the engine draws.
function placeAt(cl, f) {
  const i = cl.keys.findLastIndex((k) => k.at <= f), a = cl.keys[i], b = cl.keys[i + 1];
  if (!a) return b.place;
  if (!b) return a.place;
  let k = (f - a.at) / (b.at - a.at);
  if (!cl.keys_linear) k = k * k * (3 - 2 * k);
  const mix = (x, y) => x + (y - x) * k, p = a.place, q = b.place, out = { crop: p.crop.map((v, j) => mix(v, q.crop[j])), mask: p.mask, blend: p.blend };
  for (const [n] of PLACE) out[n] = mix(p[n], q[n]);
  if (p.mask && q.mask && p.mask.shape === q.mask.shape && p.mask.invert === q.mask.invert) {
    out.mask = { ...p.mask };
    for (const n of MASK) out.mask[n] = mix(p.mask[n], q.mask[n]);
  }
  return out;
}
const covers = (cl) => playhead >= cl.start && playhead < cl.start + cl.frames;
function renderPlace(cl, t) {
  const p = placeOf(cl), away = cl.keys.length > 0 && !covers(cl);
  const show = (id, v) => {
    const e = $(id);
    if (document.activeElement !== e || playing) e.value = String(+v.toFixed(1));
    e.disabled = t.locked || away;
  };
  for (const [k, f] of PLACE) show('pl-' + k, p[k] * f);
  p.crop.forEach((v, i) => show('pl-crop' + i, v * 100));
  $('pl-blend').value = p.blend;
  $('mask-shape').value = p.mask ? p.mask.shape : '';
  $('pl-blend').disabled = $('mask-shape').disabled = $('mk-invert').disabled = t.locked || away;
  $('mask-block').hidden = !p.mask;
  if (p.mask) { for (const k of MASK) show('mk-' + k, p.mask[k] * 100); $('mk-invert').checked = p.mask.invert; }
  const here = cl.keys.find((k) => k.at === playhead), inside = cl.keys.filter((k) => k.at >= cl.start && k.at < cl.start + cl.frames);
  $('key-btn').textContent = here ? 'Hapus keyframe di sini' : 'Pasang keyframe di sini';
  $('key-btn').disabled = t.locked || !covers(cl);
  $('key-prev').disabled = !inside.some((k) => k.at < playhead);
  $('key-next').disabled = !inside.some((k) => k.at > playhead);
  $('key-ease').hidden = cl.keys.length < 2;
  $('key-linear').value = cl.keys_linear ? '1' : '';
  $('key-linear').disabled = t.locked;
  $('key-note').textContent = !covers(cl) ? 'Taruh playhead di dalam klip untuk mengatur keyframe.'
    : cl.keys.length ? `${cl.keys.length} keyframe. Mengubah nilai di atas memasang keyframe di playhead.`
    : 'Tanpa keyframe, setelan ini berlaku untuk seluruh klip.';
  $('pl-reset').disabled = (!cl.place && !cl.keys.length) || t.locked;
}
function readPlace() {
  const n = (id, f = 100) => parseFloat($(id).value) / f;
  const p = { crop: [0, 1, 2, 3].map((i) => n('pl-crop' + i)), mask: null, blend: $('pl-blend').value };
  for (const [k, f] of PLACE) p[k] = n('pl-' + k, f);
  const shape = $('mask-shape').value;
  if (shape) {
    // a mask that was not there yet starts in the middle
    const old = placeOf(findClip(selectedClip)).mask;
    p.mask = old ? { shape, invert: $('mk-invert').checked } : { shape, x: 0, y: 0, w: 0.6, h: 0.6, feather: 0.02, invert: false };
    if (old) for (const k of MASK) p.mask[k] = n('mk-' + k);
  }
  return [...p.crop, ...PLACE.map(([k]) => p[k]), ...(p.mask ? MASK.map((k) => p.mask[k]) : [])].every(Number.isFinite) ? p : null;
}
const keyTime = () => findClip(selectedClip).keys.length ? playhead : null;
async function savePlace() {
  const p = readPlace();
  if (!p || !await call('set_place', { clipId: selectedClip, place: p, at: keyTime() })) { setDraft(null, true); renderInspector(); }
}
for (const id of [...PLACE.map(([k]) => 'pl-' + k), ...[0, 1, 2, 3].map((i) => 'pl-crop' + i), ...MASK.map((k) => 'mk-' + k)]) {
  $(id).addEventListener('input', () => {
    const p = readPlace(), at = keyTime();
    if (p && $(id).validity.valid && p.crop[0] + p.crop[2] < 0.99 && p.crop[1] + p.crop[3] < 0.99) setDraft({ op: 'set_clip_place', clip_id: selectedClip, place: p, at: at === null ? null : [at * S.fps[1], S.fps[0]] }, true);
  });
  $(id).addEventListener('change', savePlace);
}
$('pl-blend').addEventListener('change', savePlace);
$('mask-shape').addEventListener('change', savePlace);
$('mk-invert').addEventListener('change', savePlace);
$('key-btn').addEventListener('click', () => {
  const cl = findClip(selectedClip);
  if (cl.keys.some((k) => k.at === playhead)) call('set_keys', { clipId: cl.id, remove: playhead, linear: cl.keys_linear });
  else call('set_place', { clipId: cl.id, place: placeOf(cl), at: playhead });
});
function jumpKey(dir) {
  const cl = findClip(selectedClip), at = cl.keys.map((k) => k.at).filter((f) => f >= cl.start && f < cl.start + cl.frames);
  const to = dir > 0 ? at.find((f) => f > playhead) : at.findLast((f) => f < playhead);
  if (to !== undefined) { stop(); seek(to); }
}
$('key-prev').addEventListener('click', () => jumpKey(-1));
$('key-next').addEventListener('click', () => jumpKey(1));
$('key-linear').addEventListener('change', (e) => call('set_keys', { clipId: selectedClip, remove: null, linear: e.target.value === '1' }));
$('pl-reset').addEventListener('click', () => call('set_place', { clipId: selectedClip, place: null, at: null }));
async function saveChroma() {
  if (!$('chroma-on').checked) {
    if (await call('set_chroma', { clipId: selectedClip, key: null })) seek(playhead);
    else renderInspector();
    return;
  }
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec($('chroma-color').value);
  const similarity = parseFloat($('chroma-similarity').value) / 100;
  const smoothness = parseFloat($('chroma-smoothness').value) / 100;
  if (!m || !Number.isFinite(similarity) || !Number.isFinite(smoothness)
      || similarity < 0 || similarity > 1 || smoothness < 0 || smoothness > 1) {
    renderInspector();
    return;
  }
  const key = { color: [1, 2, 3].map((i) => parseInt(m[i], 16)), similarity, smoothness };
  if (await call('set_chroma', { clipId: selectedClip, key })) seek(playhead);
  else renderInspector();
}
$('chroma-on').addEventListener('change', saveChroma);
for (const id of ['chroma-color', 'chroma-similarity', 'chroma-smoothness']) $(id).addEventListener('change', saveChroma);

async function saveSpeed() {
  const percent = parseFloat($('speed').value);
  if (!Number.isFinite(percent) || !await call('set_speed', { clipId: selectedClip, percent, reverse: $('speed-back').checked })) renderInspector();
  else seek(playhead);
}
$('speed').addEventListener('change', saveSpeed);
$('speed-back').addEventListener('change', saveSpeed);
async function saveRamp(from, to) {
  if (!Number.isFinite(from) || !Number.isFinite(to) || !await call('set_speed_ramp', { clipId: selectedClip, from, to })) renderInspector();
  else seek(playhead);
}
// on: starts at the speed the clip has, so nothing jumps; off: its average
$('ramp-on').addEventListener('change', (e) => {
  const now = +(findClip(selectedClip).speed * 100).toFixed(1);
  if (e.target.checked) saveRamp(now, now);
  else { $('speed').value = String(now); $('speed-back').checked = false; saveSpeed(); }
});
for (const id of ['ramp-from', 'ramp-to']) $(id).addEventListener('change', () => saveRamp(parseFloat($('ramp-from').value), parseFloat($('ramp-to').value)));
$('freeze-btn').addEventListener('click', async () => {
  if (await call('freeze_frame', { clipId: selectedClip, at: playhead, frames: Math.round(2 * fpsNum()) })) seek(playhead);
});
$('blend').addEventListener('change', async () => {
  const v = Math.round(parseFloat($('blend').value) * fpsNum());
  if (!(v >= 0) || !await call('set_dissolve', { clipId: selectedClip, frames: v })) renderInspector();
});
let attrFrom = null; // clip whose settings are copied
$('copy-attr').addEventListener('click', () => { attrFrom = selectedClip; renderInspector(); toast(`Setelan ${findClip(attrFrom).name} disalin. Pilih klip lain, lalu Tempel setelan.`, true); });
$('paste-attr').addEventListener('click', () => call('copy_attributes', { from: attrFrom, to: [selectedClip], place: true }));
$('del-clip-btn').addEventListener('click', () => deleteSelected(false));
$('lock-btn').addEventListener('click', () => {
  const cl = findClip(selectedClip), lock = lockOver(cl.start, cl.start + cl.frames);
  call('story_lock', { lockId: lock ? lock.id : null, inFrame: cl.start, outFrame: cl.start + cl.frames, label: cl.name });
});

function openCompoundForm() {
  const cl = selectedClip && findClip(selectedClip);
  if (!cl) { toast('Pilih klip dulu untuk dijadikan compound.'); return; }
  if (cl.compound) { toast('Klip ini sudah compound.'); return; }
  showTab('clip');
  $('compound-form').hidden = false;
  $('compound-btn').hidden = true;
  $('compound-name').value = cl.name;
  $('compound-name').select();
}
function closeCompoundForm() { $('compound-form').hidden = true; }
$('compound-btn').addEventListener('click', openCompoundForm);
$('compound-cancel').addEventListener('click', () => { closeCompoundForm(); renderInspector(); $('compound-btn').focus(); });
$('compound-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const at = findClip(selectedClip).start;
  const r = await call('compound_clip', { clipId: selectedClip, name: $('compound-name').value });
  if (!r) return;
  closeCompoundForm();
  const made = r.tracks.flatMap((t) => t.clips).find((c) => c.compound && c.start === at);
  select(made ? made.id : null);
  tl.focus();
});
$('expand-btn').addEventListener('click', async () => {
  const cl = findClip(selectedClip), track = trackOf(cl.id).id;
  const r = await call('expand_compound', { clipId: cl.id });
  if (!r) return;
  const back = r.tracks.find((t) => t.id === track).clips.find((c) => c.start === cl.start);
  select(back ? back.id : null);
});

// ---------- tabs ----------
const TABS = [['clip', 'versions'], ['media', 'titles'], ['basic', 'curve']];
function showTab(name) {
  for (const t of TABS.find((g) => g.includes(name))) {
    const on = t === name;
    $('tab-' + t).setAttribute('aria-selected', String(on));
    $('tab-' + t).tabIndex = on ? 0 : -1;
    $('pane-' + t).hidden = !on;
  }
}
for (const group of TABS) for (const t of group) {
  $('tab-' + t).addEventListener('click', () => showTab(t));
  $('tab-' + t).addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.stopPropagation();
    const n = group[(group.indexOf(t) + (e.key === 'ArrowRight' ? 1 : -1) + group.length) % group.length];
    showTab(n);
    $('tab-' + n).focus();
  });
}

// ---------- versions ----------
let confirmDelete = null, versionsShown = null;
function renderVersions(force) {
  const key = JSON.stringify([S.snapshots, confirmDelete]);
  if (key === versionsShown && !force) return;
  versionsShown = key;
  $('tab-versions').textContent = S.snapshots.length ? `Versi (${S.snapshots.length})` : 'Versi';
  $('version-empty').hidden = S.snapshots.length > 0;
  const ul = $('version-list');
  ul.textContent = '';
  for (const v of S.snapshots) {
    const when = new Date(v.created_unix * 1000).toLocaleString('id-ID', { dateStyle: 'medium', timeStyle: 'short' });
    const row = el('div', { className: 'row' });
    const button = (text, fn) => { const b = el('button', { type: 'button', ariaLabel: `${text}: ${v.name}` }, text); b.addEventListener('click', fn); row.append(b); return b; };
    if (confirmDelete === v.id) {
      const yes = button('Hapus selamanya', async () => { confirmDelete = null; await call('delete_snapshot', { snapshotId: v.id }); $('version-name').focus(); });
      button('Batal', () => { confirmDelete = null; renderVersions(); });
      setTimeout(() => yes.focus());
    } else {
      button('Pulihkan', async () => {
        if (!await call('restore_snapshot', { snapshotId: v.id })) return;
        seek(playhead);
        toast(`Timeline kembali ke versi "${v.name}". Tekan Urungkan untuk membatalkan.`, true);
      });
      button('Hapus', () => { confirmDelete = v.id; renderVersions(); });
    }
    ul.append(el('li', {}, el('span', { className: 'version-name' }, v.name), el('span', { className: 'muted' }, when), row));
  }
}
$('version-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const err = $('version-error');
  err.hidden = true;
  try {
    apply(await invoke('create_snapshot', { name: $('version-name').value, note: null }));
    $('version-name').value = '';
  } catch (x) { err.textContent = String(x); err.hidden = false; $('version-name').focus(); }
});

// ---------- status bar ----------
function renderStatus() {
  const run = S.assets.find((a) => a.proxy.state === 'running' && !a.offline);
  const queued = S.assets.filter((a) => a.proxy.state === 'queued').length;
  const failed = S.assets.filter((a) => a.proxy.state === 'failed').length;
  const job = S.exports.find((j) => j.state === 'running');
  const video = S.assets.some((a) => a.has_video);
  $('status-proxy').textContent = job ? `Mengekspor ${job.name}, ${Math.floor(job.progress * 100)}%` : run ? `Membuat proxy: ${run.name}, ${Math.round(run.proxy.progress * 100)}%${queued ? `, ${queued} antre` : ''}`
    : queued ? `${queued} proxy antre` : failed ? `${failed} proxy gagal, preview memakai file asli` : video ? 'Semua proxy siap' : '';
  const gone = S.assets.filter((a) => a.offline).length;
  $('status-missing').hidden = !gone;
  $('status-missing').textContent = `${gone} file pindah lokasi.`;
  $('relink-btn').hidden = !gone || working;
}

// ---------- relink ----------
let working = false;
// Progress of a folder search or an archive; null when it has ended.
function renderWork(w) {
  working = !!w;
  $('status-work').hidden = $('work-stop').hidden = !w;
  $('archive-btn').disabled = working;
  if (w && w.kind === 'relink') $('status-work').textContent = `Mencari: ${w.files.toLocaleString('id-ID')} file diperiksa`;
  if (w && w.kind === 'archive') $('status-work').textContent = `Membuat arsip: ${w.name}, ${bytes(w.done)} dari ${bytes(w.total)}`;
  if (w && w.kind === 'loudness') $('status-work').textContent = `Mengukur loudness, ${Math.floor(w.progress * 100)}%`;
  if (w && w.kind === 'listen') $('status-work').textContent = `Mendengarkan ${w.name}, ${Math.floor(w.progress * 100)}%`;
  if (w && w.kind === 'automix') $('status-work').textContent = `Menghitung mix, ${Math.floor(w.progress * 100)}%`;
  if (w && w.kind === 'sync') $('status-work').textContent = `Mencocokkan suara ${w.name}`;
  if (S && S.open) renderStatus();
}
$('work-stop').addEventListener('click', () => invoke('stop_work'));
function relinked() { forgetMedia(); renderBin(); drawTimeline(); requestFrame(playhead); }
$('relink-btn').addEventListener('click', async () => {
  const folder = await pick({ directory: true, multiple: false, title: 'Folder tempat mencari file yang pindah' });
  if (!folder) return;
  const r = await call('relink_folder', { folder });
  if (!r) return;
  const { found, missing, other_content: other, unreadable, cancelled } = r.relink;
  if (found) relinked();
  const lines = [found ? `${found} file ditemukan dan terhubung lagi.` : 'Tidak ada file yang cocok di folder itu.'];
  if (cancelled) lines.push('Pencarian dihentikan sebelum selesai.');
  const absent = missing.filter((n) => !other.includes(n));
  if (absent.length) lines.push(`Belum ditemukan: ${absent.join(', ')}.`);
  if (other.length) lines.push(`Namanya ada tetapi isinya berbeda, jadi tidak dipakai: ${other.join(', ')}.`);
  if (unreadable) lines.push(`${unreadable} folder tidak bisa dibaca.`);
  toast(lines.join(' '), !missing.length);
});
$('relink-file-btn').addEventListener('click', async () => {
  const path = await pick({ multiple: false, title: `Pilih ${assetById(selectedAsset).file}` });
  if (path && await call('relink_file', { assetId: selectedAsset, path })) relinked();
});

// ---------- archive ----------
function bytes(n) {
  const u = ['B', 'kB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (n >= 1000 && i < u.length - 1) { n /= 1000; i += 1; }
  return `${n.toLocaleString('id-ID', { maximumFractionDigits: n < 10 && i ? 1 : 0 })} ${u[i]}`;
}
async function renderArchiveSize() {
  const r = await invoke('archive_size').catch(() => null);
  if (!r) return;
  const x = $('archive-used').checked ? r.used : r.all;
  $('archive-size').textContent = `${x.files} file, ${bytes(x.bytes)}`;
}
$('archive-used').addEventListener('change', renderArchiveSize);
$('archive-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const folder = await pick({ directory: true, multiple: false, title: 'Folder untuk arsip' });
  if (!folder) return;
  const r = await call('make_archive', { folder, usedOnly: $('archive-used').checked });
  if (r) toast(`Arsip selesai: ${r.files} file, ${bytes(r.bytes)}, di ${r.path}`, true);
});
