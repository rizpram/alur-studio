// Story screen: rundown on the left, what is said on the timeline in the
// middle, pauses that can be tightened on the right.
'use strict';

let transcripts = {}, transcriptsFor = null, rdEdit = null, finding = false;
async function loadTranscripts() {
  const key = S.path + S.assets.map((a) => a.id + a.transcript).join();
  if (key === transcriptsFor) return;
  transcriptsFor = key;
  transcripts = await invoke('get_transcript').catch(() => ({}));
  renderStory();
}
// Sections in story order, then planned parts without footage in place.
function sections() {
  const out = S.story.map((b, i) => ({ id: b.id, title: b.title, n: i + 1, start: b.start, end: i + 1 < S.story.length ? S.story[i + 1].start : Math.max(S.duration_frames, b.start), plan: S.rundown.find((r) => r.id === b.id) }));
  S.rundown.forEach((r, i) => {
    if (S.story.some((b) => b.id === r.id)) return;
    const before = S.rundown.slice(0, i).reverse().find((x) => out.some((o) => o.id === x.id));
    out.splice(before ? out.findIndex((o) => o.id === before.id) + 1 : 0, 0, { id: r.id, title: r.title, plan: r, missing: true });
  });
  return out;
}

// ---------- rundown ----------
function renderRundown() {
  const list = sections(), ol = $('rd-list');
  const focus = ol.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  ol.textContent = '';
  $('rd-empty').hidden = S.rundown.length > 0;
  let want = 0, have = 0;
  list.forEach((s, i) => {
    const secs = s.missing ? 0 : Math.round((s.end - s.start) / fpsNum());
    if (s.plan && s.plan.target_s) want += s.plan.target_s;
    have += secs;
    const here = !s.missing && playhead >= s.start && playhead < s.end;
    const lock = !s.missing && lockOver(s.start, s.end);
    const b = el('button', { type: 'button', className: `rd-row${here ? ' here' : ''}${rdEdit === s.id ? ' current' : ''}` },
      s.missing ? el('span', { className: 'muted' }, String(i + 1)) : el('b', {}, String(i + 1)), el('span', {}, s.title),
      el('span', { className: 'muted' }, s.missing ? s.plan.target_s ? `Target ${s.plan.target_s} dtk` : '' : `${shortTime(s.start)} - ${shortTime(s.end)}`), el('span', { title: s.plan && s.plan.target_s ? `Target ${s.plan.target_s} detik` : '' }, s.missing ? '' : `${secs} dtk`),
      el('span', { className: s.missing ? 'st-warn' : 'st-ok', role: 'img', title: s.missing ? 'Belum ada rekaman' : lock ? 'Sudah ada rekaman, terkunci' : 'Sudah ada rekaman' }, icon(s.missing ? 'warn' : 'ok'), ...(lock ? [icon('lock')] : [])));
    b.lastChild.setAttribute('aria-label', b.lastChild.title);
    b.dataset.id = s.id;
    b.addEventListener('click', () => { if (!s.missing) { stop(); seek(s.start); } openRundown(s.plan ? s.id : null); });
    ol.append(el('li', {}, b));
    if (focus === s.id) b.focus({ preventScroll: true });
  });
  const n = S.rundown.length, gone = list.filter((s) => s.missing).length;
  $('rd-note').textContent = n ? `${n} bagian, ${gone ? `${gone} belum punya rekaman` : 'semua sudah punya rekaman'}.` : '';
  const holes = list.map((s, i) => s.missing && `${i + 1} ${s.title}`).filter(Boolean);
  $('gap-box').hidden = !holes.length;
  $('gap-text').textContent = `${holes.length} bagian belum punya rekaman: ${holes.join(', ')}.`;
  renderPaper(list);
  $('quotes-total').textContent = want ? `${have} dari ${want} dtk` : have ? `${have} dtk` : '';
  $('quotes-total').title = want ? 'Isi dari target seluruh rundown' : '';
}
// The script of the part under the playhead, and whether AI may touch it.
let paperFor = null;
function renderPaper(list) {
  const s = list.find((x) => !x.missing && playhead >= x.start && playhead < x.end);
  paperFor = s && s.plan ? s.id : null;
  $('rd-paper').hidden = !paperFor || !$('rd-form').hidden;
  if (paperFor) {
    $('paper-title').textContent = s.title;
    $('paper-text').textContent = s.plan.note || 'Belum ada naskah untuk bagian ini. Tekan Ubah untuk menulisnya.';
    $('paper-text').classList.toggle('blank', !s.plan.note);
  }
  const lock = s && lockOver(s.start, s.end);
  $('story-lock').hidden = !s;
  if (!s) return;
  $('story-lock-text').textContent = `Bagian ${s.n}: ${lock ? 'terkunci dari Alur AI' : 'boleh diubah Alur AI'}`;
  $('story-lock-btn').textContent = lock ? 'Buka kunci' : 'Kunci';
  $('story-lock-btn').onclick = () => call('story_lock', { lockId: lock ? lock.id : null, inFrame: s.start, outFrame: s.end, label: s.title });
}
$('paper-edit').addEventListener('click', () => { openRundown(paperFor); $('rd-text').focus(); });
function openRundown(id) {
  rdEdit = id;
  const r = S.rundown.find((x) => x.id === id);
  $('rd-form').hidden = !r;
  if (r) { $('rd-title').value = r.title; $('rd-target').value = r.target_s ?? ''; $('rd-text').value = r.note; }
  renderRundown();
}
async function putRundown(items) { return call('set_rundown', { items }); }
$('rd-add').addEventListener('click', async () => {
  const r = await putRundown([...S.rundown, { id: null, title: 'Bagian baru', note: '', target_s: null }]);
  if (r) { openRundown(r.rundown[r.rundown.length - 1].id); $('rd-title').select(); }
});
$('rd-import').addEventListener('click', async () => {
  const path = await pick({ multiple: false, title: 'Impor naskah', filters: [{ name: 'Naskah', extensions: ['txt', 'md', 'csv'] }] });
  if (!path) return;
  openRundown(null);
  const r = await call('import_rundown', { path });
  if (r) toast(`${r.rundown.length} bagian diimpor. Urungkan untuk kembali ke rundown sebelumnya.`, true);
});
$('rd-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const t = parseInt($('rd-target').value, 10);
  const title = $('rd-title').value.trim(), id = rdEdit;
  const ok = await putRundown(S.rundown.map((r) => (r.id === id ? { ...r, title, note: $('rd-text').value.trim(), target_s: t > 0 ? t : null } : r)));
  // the section on the timeline carries the same name
  const beat = ok && S.story.find((b) => b.id === id);
  if (beat && beat.title !== title) await call('story_beat', { beatId: id, atFrame: beat.start, title });
});
function moveRundown(d) {
  const i = S.rundown.findIndex((r) => r.id === rdEdit), j = i + d;
  if (i < 0 || j < 0 || j >= S.rundown.length) return;
  const list = [...S.rundown];
  [list[i], list[j]] = [list[j], list[i]];
  putRundown(list);
}
$('rd-up').addEventListener('click', () => moveRundown(-1));
$('rd-down').addEventListener('click', () => moveRundown(1));
$('rd-close').addEventListener('click', () => openRundown(null));
$('rd-remove').addEventListener('click', async () => { const id = rdEdit; openRundown(null); if (await putRundown(S.rundown.filter((r) => r.id !== id))) toast('Bagian dihapus dari rundown. Klipnya tetap di timeline.', true); });
$('rd-gaps').addEventListener('click', async () => {
  const folder = await pick({ directory: true, multiple: false, title: 'Folder untuk daftar rekaman kurang' });
  if (!folder) return;
  const p = await call('save_gaps', { folder });
  if (p) toast(`Daftar disimpan di ${p}`, true);
});

// ---------- quotes ----------
// Lines spoken in the clips of a section, once per recording, in timeline
// order; the first audio track wins, then the picture.
function linesIn(s) {
  const out = [];
  const tracks = [S.tracks.find((t) => t.kind === 'audio'), ...S.tracks.filter((t) => t.kind === 'video')].filter(Boolean);
  const taken = [];
  for (const t of tracks) for (const c of t.clips) {
    const lines = transcripts[c.asset_id];
    if (!lines || c.compound || c.speed <= 0 || c.start >= s.end || c.start + c.frames <= s.start) continue;
    const fps = fpsNum(), a = c.source_in / fps, b = (c.source_in + sourceOffset(c, c.frames)) / fps;
    for (let [from, to, text, words] of lines) {
      if (to <= a || from >= b) continue;
      if (words.length) {
        // only what this clip really holds of the sentence
        const held = words.filter((w) => (w[0] + w[1]) / 2 >= a && (w[0] + w[1]) / 2 < b);
        if (!held.length) continue;
        from = held[0][0]; text = held.map((w) => w[2]).join(' ');
      }
      const at = c.start + Math.round(clipTimeAt(c, (Math.max(from, a) - a) * fps));
      if (at < s.start || at >= s.end || taken.some((x) => Math.abs(x - at) < 2)) continue;
      taken.push(at);
      out.push({ at, text, clip: c, src: from });
    }
  }
  return out.sort((x, y) => x.at - y.at);
}
function renderQuotes() {
  const ul = $('quote-list');
  if (finding) { renderFind(); return; }
  ul.textContent = '';
  const list = sections();
  const any = S.assets.some((a) => a.transcript);
  $('quotes-empty').textContent = list.length ? '' : 'Susunan kutipan muncul setelah ada rundown atau bagian cerita. Tekan Tambah bagian di kiri, atau M di layar Edit.';
  list.forEach((s, i) => {
    const li = el('li', { className: `quote${s.missing ? ' gap' : ''}${!s.missing && playhead >= s.start && playhead < s.end ? ' here' : ''}` });
    const lines = s.missing ? [] : linesIn(s);
    const top = !s.missing && (lines[0] ? lines[0].clip : null);
    const v = !s.missing && S.tracks.filter((t) => t.kind === 'video').map((t) => clipAt(t, s.start)).filter(Boolean).pop();
    const h = el('h3', {}, el('b', {}, String(i + 1)), s.title);
    if (top) h.append(el('span', { className: 'tnum' }, `${top.name} ${tc(Math.round(lines[0].src * fpsNum()))}`));
    const body = el('div', {}, h);
    if (lines.length) {
      const p = el('p');
      for (const l of lines) {
        const b = el('button', { type: 'button', className: 'say', title: `Putar dari ${tc(l.at)}` }, l.text);
        b.addEventListener('click', () => { stop(); seek(l.at); });
        p.append(b, ' ');
      }
      body.append(p);
    } else body.append(el('p', { className: s.missing ? 'error' : 'muted' }, s.missing ? 'Belum ada rekaman untuk bagian ini.' : any ? 'Tidak ada ucapan yang tertulis di transkrip untuk bagian ini.' : 'Buat atau impor transkrip rekaman untuk melihat ucapannya di sini. Tekan Cari di transkrip.'));
    const pic = thumbCanvas(v && !v.offline ? v.thumb : null);
    if (s.missing) pic.className = '';
    li.append(pic, body);
    if (s.missing && any) {
      const b = el('button', { type: 'button' }, 'Cari di transkrip');
      b.addEventListener('click', () => { setFinding(true); $('find-section').value = s.id; $('find-text').value = ''; renderFind(); $('find-text').focus(); });
      li.append(b);
    } else li.append(el('span', { className: 'muted tnum' }, s.missing ? '' : `${Math.round((s.end - s.start) / fpsNum())} dtk`));
    ul.append(li);
  });
  renderWaitingThumbs();
}
// Recordings that can get a transcript. Left alone when nothing changed, so
// an open list does not close.
let recordings = '';
function fillRecordings() {
  const tr = $('tr-asset'), was = tr.value;
  const list = S.assets.filter((x) => x.has_audio).map((a) => [a.id, a.transcript ? `${a.name}, ${a.transcript} baris` : `${a.name}, belum ada transkrip`]);
  if (recordings === JSON.stringify(list)) return;
  recordings = JSON.stringify(list);
  tr.textContent = '';
  for (const [id, text] of list) tr.append(el('option', { value: id, selected: id === was }, text));
  $('tr-import').disabled = !list.length;
}
function setFinding(on) {
  finding = on;
  $('find-toggle').setAttribute('aria-pressed', String(on));
  $('find-box').hidden = !on;
  if (on) {
    const keep = $('find-section').value;
    $('find-section').textContent = '';
    sections().forEach((s, i) => $('find-section').append(el('option', { value: s.id, selected: s.id === keep }, `${i + 1} ${s.title}`)));
    fillRecordings();
    renderTranscribing();
  }
  renderQuotes();
}
// Picking part of a sentence: first word, then last word.
let picking = null; // { line, a, b }, indexes of words
function pickedRange(words, a, b) {
  // a breath of room on both sides, never into the neighbouring word
  const room = (gap) => Math.max(0, Math.min(0.08, gap / 2));
  const [from, to] = [words[a][0], words[b][1]];
  return [from - (a ? room(from - words[a - 1][1]) : Math.min(0.08, from)), to + (b + 1 < words.length ? room(words[b + 1][0] - to) : 0.08)];
}
function pickWord(i) {
  const p = picking;
  if (p.a === null || p.a !== p.b) p.a = p.b = i;
  else { p.a = Math.min(p.a, i); p.b = Math.max(p.b, i); }
  renderFind();
  const b = document.querySelectorAll('.picks .say')[i];
  if (b) b.focus({ preventScroll: true });
}
function renderFind() {
  const q = $('find-text').value.trim().toLowerCase(), ul = $('quote-list');
  ul.textContent = '';
  const hits = [];
  for (const a of S.assets) for (const l of transcripts[a.id] || []) if (!q || l[2].toLowerCase().includes(q)) hits.push([a, l]);
  const any = Object.keys(transcripts).length;
  $('quotes-empty').textContent = !any ? 'Belum ada transkrip. Pilih rekamannya, lalu tekan Buat transkrip atau impor file .srt atau .vtt.' : !hits.length ? `Tidak ada ucapan yang memuat "${$('find-text').value.trim()}".` : hits.length > 200 ? `Menampilkan 200 dari ${hits.length} kalimat. Ketik kata untuk mempersempit.` : '';
  for (const [a, line] of hits.slice(0, 200)) {
    let [from, to, text, words] = line;
    const chosen = picking && picking.line === line ? picking : null;
    if (chosen && chosen.a !== null) [from, to] = pickedRange(words, chosen.a, chosen.b);
    const p = el('p');
    const i = q ? text.toLowerCase().indexOf(q) : -1;
    if (chosen) {
      p.className = 'picks';
      words.forEach((w, n) => {
        const b = el('button', { type: 'button', className: 'say', 'aria-pressed': String(chosen.a !== null && n >= chosen.a && n <= chosen.b) }, w[2]);
        b.addEventListener('click', () => pickWord(n));
        p.append(b, ' ');
      });
    } else if (i < 0) p.textContent = text; else p.append(text.slice(0, i), el('mark', {}, text.slice(i, i + q.length)), text.slice(i + q.length));
    const add = el('button', { type: 'button', disabled: !$('find-section').options.length || a.offline }, chosen && chosen.a !== null ? 'Tambahkan pilihan' : 'Tambahkan');
    const acts = el('div', { className: 'acts' }, add);
    if (words.length > 1) {
      const b = el('button', { type: 'button', 'aria-pressed': String(!!chosen), title: 'Pakai sebagian kalimat: klik kata pertama, lalu kata terakhir' }, chosen ? 'Pakai semua kata' : 'Pilih kata');
      b.addEventListener('click', () => { picking = chosen ? null : { line, a: null, b: null }; renderFind(); });
      acts.append(b);
    }
    add.addEventListener('click', async () => {
      const id = $('find-section').value;
      const r = await call('add_quote', { assetId: a.id, fromS: from, toS: to, section: id, videoTrack: target.video, audioTrack: target.audio });
      if (r) toast(`Ditambahkan ke ${$('find-section').selectedOptions[0].textContent}.`, true);
    });
    ul.append(el('li', { className: 'quote' }, thumbCanvas(a.has_video && !a.offline ? { asset: a.id, frame: Math.round(from * fpsNum()) } : null),
      el('div', {}, el('h3', {}, a.name, el('span', { className: 'tnum' }, `${tc(Math.round(from * fpsNum()))}, ${comma(to - from)} dtk`)), p), acts));
  }
  renderWaitingThumbs();
}
$('find-toggle').addEventListener('click', () => setFinding(!finding));
$('find-text').addEventListener('input', renderFind);
$('tr-import').addEventListener('click', async () => {
  const id = $('tr-asset').value;
  const path = await pick({ multiple: false, title: 'Impor transkrip', filters: [{ name: 'Teks berwaktu', extensions: ['srt', 'vtt'] }] });
  if (path && await call('import_transcript', { assetId: id, path })) { await loadTranscripts(); setFinding(true); }
});

// ---------- stretches without speech ----------
let pauses = null, pausesFor = null;
function renderPauses() {
  const ul = $('pause-list');
  if (pauses && pausesFor !== S.revision) pauses = null;
  ul.textContent = '';
  $('pause-do').hidden = !pauses || !pauses.slices.length;
  $('pause-music').hidden = $('pause-do').hidden || !pauses.music.length;
  $('pause-sum').textContent = '';
  drawTimeline();
  if (!pauses) return;
  if (!pauses.slices.length) { $('pause-sum').textContent = 'Tidak ada bagian tanpa ucapan sepanjang itu.'; return; }
  for (const p of pauses.slices) {
    const c = el('input', { type: 'checkbox', checked: p.on });
    c.addEventListener('change', () => { p.on = c.checked; sumPauses(); });
    const n = beatAt(p.start);
    const go = el('button', { type: 'button', className: 'link', title: 'Lihat di timeline' }, `${n >= 0 ? `Bagian ${n + 1}, ` : ''}${tc(p.start)}`);
    go.addEventListener('click', (e) => { e.preventDefault(); stop(); seek(Math.max(0, p.start - Math.round(fpsNum()))); });
    const row = el('label', {}, c, go, el('span', { className: 'tnum muted' }, `${comma((p.end - p.start) / fpsNum())} dtk`));
    if (p.kind === 'sound') row.append(el('span', { className: 'kind' }, 'Ada suara: tepuk tangan, musik, atau suara lain'));
    ul.append(el('li', {}, row));
  }
  sumPauses();
}
function sumPauses() {
  const on = pauses.slices.filter((p) => p.on), d = on.reduce((a, p) => a + p.end - p.start, 0);
  $('pause-sum').textContent = (pauses.no_speech ? 'Tidak terdengar ucapan di timeline ini, jadi tidak ada yang dipilih otomatis. ' : '')
    + (on.length ? `${tc(S.duration_frames)} jadi ${tc(S.duration_frames - d)}.` : 'Pilih minimal satu bagian.');
  $('pause-cut').disabled = $('pause-split').disabled = !on.length;
  drawTimeline();
}
$('pause-find').addEventListener('click', async () => {
  const min = parseFloat($('pause-min').value), keep = parseFloat($('pause-keep').value);
  if (!(min >= 0.6)) { toast('Isi jeda minimal 0,6 detik atau lebih.'); return; }
  if (!(keep >= 0 && keep < min)) { toast('Sisa jeda harus lebih pendek dari jeda minimal.'); return; }
  $('pause-find').disabled = true;
  const r = await call('find_pauses', { options: { min_s: min, keep_s: keep, quiet_db: +$('pause-quiet').value } });
  $('pause-find').disabled = false;
  if (!r) return;
  // sounds are only shown: whether applause goes is up to the editor
  for (const p of r.slices) p.on = p.kind === 'pause' && !r.no_speech;
  pauses = r; pausesFor = r.revision;
  renderPauses();
});
async function applyPauses(split) {
  const on = pauses.slices.filter((p) => p.on);
  const steady = $('pause-steady').checked ? pauses.music : [];
  if (!await call('cut_pauses', { ranges: on.map((p) => [p.start, p.end]), steady, split })) return;
  toast(split ? `Klip dibelah di ${on.length} bagian. Urungkan untuk menyatukannya lagi.` : `${on.length} bagian dipotong. Urungkan mengembalikan semuanya.`, true);
  seek(playhead);
}
$('pause-cut').addEventListener('click', () => applyPauses(false));
$('pause-split').addEventListener('click', () => applyPauses(true));
layoutParts.pauses = {
  get: () => ({ min: $('pause-min').value, keep: $('pause-keep').value, quiet: $('pause-quiet').value }),
  set: (v) => { if (v.min) $('pause-min').value = v.min; if (v.keep) $('pause-keep').value = v.keep; if ([...$('pause-quiet').options].some((o) => o.value === v.quiet)) $('pause-quiet').value = v.quiet; },
};
for (const id of ['pause-min', 'pause-keep', 'pause-quiet']) $(id).addEventListener('change', saveLayout);

let storyHere = -2;
function renderStory() {
  if (finding) { fillRecordings(); renderTranscribing(); }
  if (ws !== 'story') return;
  loadTranscripts();
  if (rdEdit && !S.rundown.some((r) => r.id === rdEdit)) { rdEdit = null; $('rd-form').hidden = true; }
  storyHere = beatAt(playhead);
  renderRundown(); renderQuotes(); renderPauses();
}
screens.story.render = renderStory;
screens.story.moved = () => { const n = beatAt(playhead); if (n !== storyHere) { storyHere = n; renderRundown(); if (!finding) renderQuotes(); } };
