// Start screen, state updates, edit commands and keyboard.
'use strict';

$('new-form').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  const name = $('new-name').value.trim();
  const err = $('start-error');
  err.hidden = true;
  if (!name) { err.textContent = 'Isi nama proyek dulu.'; err.hidden = false; return; }
  const folder = await pick({ directory: true, multiple: false, title: 'Folder untuk proyek baru' });
  if (!folder) return;
  try { apply(await invoke('create_project', { folder, name, size: sizeFor(chosenRatio('new-shape'), 1080) })); }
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
        (rec.failed.length ? `, ${rec.failed.length} perubahan gagal diterapkan` : '') + '.', !rec.failed.length && !rec.used_backup);
    }
  } catch (e) { err.textContent = String(e); err.hidden = false; }
});

// ---------- state ----------
let shownState = null;
function apply(snap) {
  if (S && snap.order < S.order) return;
  S = snap;
  $('start').hidden = !!snap.open;
  $('app').hidden = !snap.open;
  if (!snap.open) { $('new-name').focus(); return; }
  let fresh = false;
  if (targetsFor !== snap.path) {
    targetsFor = snap.path;
    for (const kind of ['video', 'audio']) {
      const t = snap.tracks.find((x) => x.kind === kind);
      target[kind] = t ? t.id : null;
    }
    forgetMedia();
    fresh = true;
  }
  sequenceChanged(fresh);
  for (const kind of ['video', 'audio']) if (!snap.tracks.some((t) => t.id === target[kind])) target[kind] = null;
  $('project-name').textContent = snap.project;
  $('ver-btn').textContent = snap.snapshots.length ? `${snap.snapshots.length} versi tersimpan` : 'Simpan versi';
  $('seq-name').textContent = snap.sequence;
  renderSequences();
  const ss = $('save-state');
  ss.classList.toggle('error', !!snap.save_error);
  ss.title = snap.save_error || '';
  ss.textContent = snap.save_error ? snap.save_error : snap.saved ? 'Tersimpan' : 'Menyimpan otomatis';
  $('duration').textContent = tc(snap.duration_frames);
  $('quality-btn').textContent = snap.preview_original ? 'File asli' : 'Proxy';
  $('quality-btn').title = snap.preview_original ? 'Preview dari file asli. Klik untuk memakai proxy yang lebih ringan.' : 'Preview dari proxy. Klik untuk memutar file asli.';
  $('undo-btn').disabled = !snap.can_undo;
  $('redo-btn').disabled = !snap.can_redo;
  playhead = Math.max(0, Math.min(playhead, snap.duration_frames - 1));
  $('timecode').textContent = tc(playhead);
  renderInspector();
  renderBin();
  renderVersions();
  renderStatus();
  renderTranscribing();
  updateInOut();
  if (fresh) newProject();
  else {
    relayout();
    // proxies report progress all the time; rebuilding controls for that
    // would pull them away from under the pointer
    const key = JSON.stringify(snap, (k, v) => (k === 'proxy' || k === 'transcribing' ? undefined : v));
    if (key !== shownState) renderScreen();
    shownState = key;
  }
  if (!playing) { requestFrame(playhead); playheadMoved(); }
}

// ---------- edit commands ----------
function updateInOut() {
  const ok = markIn !== null && markOut !== null && markOut > markIn;
  $('ripple-btn').disabled = !ok;
  $('ripple-btn').title = ok ? 'Hapus rentang In sampai Out dan rapatkan' : 'Tandai In dan Out dulu (I lalu O)';
  $('inout').textContent = [markIn !== null && 'In ' + tc(markIn), markOut !== null && 'Out ' + tc(markOut)].filter(Boolean).join('  ');
  saveLayout();
}
function setIn() { markIn = playhead; if (markOut !== null && markOut <= markIn) markOut = null; updateInOut(); drawTimeline(); }
function setOut() { markOut = playhead; if (markIn !== null && markIn >= markOut) markIn = null; updateInOut(); drawTimeline(); }
async function rippleInOut() {
  if (markIn === null || markOut === null) return;
  if (!await call('ripple_delete', { inFrame: markIn, outFrame: markOut })) return;
  const at = markIn;
  markIn = markOut = null; updateInOut(); seek(at);
}
// Keyboard selection walks the clips under the playhead: up and down through
// the tracks as drawn, starting at the topmost video or the first audio.
function selectAtPlayhead(dir) {
  const under = rows.filter((r) => r.track).map((r) => ({ kind: r.track.kind, clip: clipAt(r.track, playhead) })).filter((x) => x.clip);
  if (!under.length) { select(null); toast('Tidak ada klip di playhead.'); return; }
  const now = under.findIndex((x) => x.clip.id === selectedClip);
  let i;
  if (now >= 0) i = Math.max(0, Math.min(under.length - 1, now + dir));
  else if (dir < 0) i = 0;
  else i = Math.max(0, under.findIndex((x) => x.kind === 'audio'));
  select(under[i].clip.id);
}
async function trimSelected(op, frames) {
  if (!selectedClip) { toast('Pilih klip dulu: klik klip, atau Panah atas dan bawah untuk klip di playhead.'); return; }
  if (await call('trim_clip', { op, clipId: selectedClip, frames })) seek(playhead);
}
function trimToPlayhead(edge, ripple) {
  const cl = selectedClip && findClip(selectedClip);
  if (cl && (playhead < cl.start || playhead >= cl.start + cl.frames)) { toast('Taruh playhead di dalam klip terpilih dulu.'); return; }
  const n = !cl ? 0 : edge === 'in' ? playhead - cl.start : playhead - cl.start - cl.frames;
  if (cl && !n) return;
  trimSelected(edge + (ripple ? '_ripple' : ''), n);
}
async function deleteSelected(ripple) {
  if (selectedText) { await saveText({ text: '' }); return; }
  if (selectedClip) await call('delete_clip', { clipId: selectedClip, ripple });
}
function setTool(t) {
  tool = t;
  for (const b of document.querySelectorAll('[data-tool]')) b.setAttribute('aria-pressed', String(b.dataset.tool === t));
}
for (const b of document.querySelectorAll('[data-tool]')) b.addEventListener('click', () => setTool(b.dataset.tool));

$('blade-btn').addEventListener('click', () => call('blade', { atFrame: playhead }));
$('in-btn').addEventListener('click', setIn);
$('out-btn').addEventListener('click', setOut);
$('ripple-btn').addEventListener('click', rippleInOut);
$('undo-btn').addEventListener('click', () => call('undo'));
$('redo-btn').addEventListener('click', () => call('redo'));

// ---------- story sections ----------
let storyEdit = null; // beat being renamed, or null for a new one
function openStoryForm(beat) {
  storyEdit = beat || null;
  $('story-form').hidden = false;
  $('story-label').textContent = beat ? `Bagian ${S.story.findIndex((b) => b.id === beat.id) + 1}` : `Bagian baru mulai ${tc(playhead)}`;
  $('story-title').value = beat ? beat.title : '';
  $('story-remove').hidden = !beat;
  // the pointer handler that opened the form still has to give up focus
  setTimeout(() => $('story-title').select());
}
function closeStoryForm(back) { $('story-form').hidden = true; if (back !== false) tl.focus(); }
$('story-btn').addEventListener('click', () => openStoryForm(null));
$('story-cancel').addEventListener('click', () => closeStoryForm());
$('story-remove').addEventListener('click', async () => { if (await call('remove_story_beat', { beatId: storyEdit.id })) closeStoryForm(); });
$('story-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  if (await call('story_beat', { beatId: storyEdit && storyEdit.id, atFrame: playhead, title: $('story-title').value })) closeStoryForm();
});

// ---------- markers and subtitles ----------
function toggleMarker() {
  const m = S.markers.find((x) => x.at === playhead);
  return m ? call('remove_marker', { markerId: m.id }) : call('add_marker', { atFrame: playhead, label: '' });
}
function jumpMarker(dir) {
  const at = S.markers.map((m) => m.at).sort((a, b) => a - b);
  const to = dir > 0 ? at.find((f) => f > playhead) : at.reverse().find((f) => f < playhead);
  if (to === undefined) { toast(at.length ? `Tidak ada marker ${dir > 0 ? 'setelah' : 'sebelum'} posisi ini.` : 'Belum ada marker. Tekan Shift+M untuk memasangnya.', true); return; }
  stop(); seek(to);
}
$('marker-btn').addEventListener('click', toggleMarker);
$('subs-btn').addEventListener('click', async () => {
  const path = await pick({ multiple: false, title: 'Impor subtitle', filters: [{ name: 'Subtitle', extensions: ['srt', 'vtt'] }] });
  if (!path) return;
  const r = await call('import_subtitles', { path });
  if (r) toast(`${captions().length} baris subtitle masuk ke track T1.`, true);
});

// ---------- keyboard ----------
document.addEventListener('keydown', (e) => {
  if (!S || !S.open || $('conn-dialog').open) return;
  const tag = (e.target.tagName || '').toLowerCase();
  const mod = e.ctrlKey || e.metaKey;
  const k = e.key;
  if (mod && k >= '1' && k <= '6') { e.preventDefault(); setWorkspace(SCREENS[+k - 1]); return; }
  if (tag === 'select') return;
  if (tag === 'textarea' || (tag === 'input' && !['range', 'checkbox'].includes(e.target.type))) {
    if (k !== 'Escape') return;
    e.preventDefault();
    if (e.target.closest('#story-form')) closeStoryForm();
    else if (e.target.closest('#compound-form')) $('compound-cancel').click();
    else e.target.blur();
    return;
  }
  // Space/Enter on a focused button keep their native meaning
  if ((tag === 'button' || e.target.type === 'checkbox') && (k === ' ' || k === 'Enter')) return;
  if (tag === 'input' && k.startsWith('Arrow')) return;
  let handled = true;
  const low = k.toLowerCase(), editing = ws === 'edit';
  if (mod && low === 'z' && e.shiftKey) call('redo');
  else if (mod && low === 'z') call('undo');
  else if (mod && low === 's') call('save');
  else if (mod) handled = false;
  else if (ws === 'multicam' && k >= '1' && k <= '4' && !e.shiftKey) switchTo(+k - 1);
  else if (k === ' ') (playing ? stop() : play(1));
  else if (low === 'l' && e.shiftKey) $('loop-btn').click();
  else if (low === 'l') play(1);
  else if (low === 'k') stop();
  else if (low === 'j') play(-1);
  else if (k === 'ArrowRight') { stop(); seek(playhead + (e.shiftKey ? Math.round(fpsNum()) : 1)); }
  else if (k === 'ArrowLeft') { stop(); seek(playhead - (e.shiftKey ? Math.round(fpsNum()) : 1)); }
  else if (k === 'Home') { stop(); seek(0); }
  else if (k === 'End') { stop(); seek(S.duration_frames - 1); }
  else if (k === 'PageUp') jumpMarker(-1);
  else if (k === 'PageDown') jumpMarker(1);
  else if (low === 'i') setIn();
  else if (low === 'o') setOut();
  else if (low === 'm' && !e.shiftKey && !document.querySelector('.timeline').hidden) openStoryForm(null);
  else if (k === '+' || k === '=') zoom(1.6);
  else if (k === '-') zoom(1 / 1.6);
  else if (k === '0') zoomFit();
  else if (k === 'ArrowUp') selectAtPlayhead(-1);
  else if (k === 'ArrowDown') selectAtPlayhead(1);
  else if (k === 'Escape') { drag = null; markIn = markOut = null; updateInOut(); select(null); }
  // cutting and trimming belong to the Edit screen
  else if (!editing) handled = false;
  else if (low === 'm') toggleMarker();
  else if (low === 'v') setTool('select');
  else if (low === 'y') setTool('slip');
  else if (low === 'n') setTool('roll');
  else if (low === 'u') setTool('slide');
  else if (low === 't') addTitle();
  else if (low === 'b') call('blade', { atFrame: playhead });
  else if (low === 'q') trimToPlayhead('in', e.shiftKey);
  else if (low === 'w') trimToPlayhead('out', e.shiftKey);
  else if (k === 'Delete' || k === 'Backspace') {
    if (e.shiftKey && markIn !== null && markOut !== null) rippleInOut();
    else if (selectedClip || selectedText) deleteSelected(e.shiftKey);
    else handled = false;
  }
  else if (e.code === 'Comma' || e.code === 'Period') {
    const n = (e.code === 'Comma' ? -1 : 1) * (e.shiftKey ? 10 : 1);
    trimSelected(e.altKey ? 'slip' : 'slide', n);
  }
  else if (e.code === 'BracketLeft' || e.code === 'BracketRight') trimSelected('roll', (e.code === 'BracketLeft' ? -1 : 1) * (e.shiftKey ? 10 : 1));
  else handled = false;
  if (handled) e.preventDefault();
});

// ---------- shortcuts to other screens ----------
$('ver-btn').addEventListener('click', () => { setWorkspace('edit'); showTab('versions'); $('tab-versions').focus(); });
$('ai-pause').addEventListener('click', () => { setWorkspace('story'); $('pause-find').scrollIntoView({ block: 'center' }); $('pause-find').focus(); });
$('ai-transcript').addEventListener('click', () => { setWorkspace('story'); setFinding(true); $('tr-make').focus(); });
$('ai-motion').addEventListener('click', () => { select(null); showTab('clip'); $('auto-form').scrollIntoView({ block: 'center' }); $('auto-btn').focus(); });
$('ai-mix').addEventListener('click', () => { setWorkspace('mix'); $('mix-auto').scrollIntoView({ block: 'center' }); $('mix-auto').focus(); });

// ---------- boot ----------
T.event.listen('state', (ev) => apply(ev.payload));
T.event.listen('work', (ev) => renderWork(ev.payload));
// The bar moves only when a real step has finished.
async function boot() {
  const t0 = performance.now(), steps = 5;
  let done = 0;
  const step = (next) => {
    done += 1;
    $('boot-fill').style.transform = `scaleX(${done / steps})`;
    $('boot-bar').setAttribute('aria-valuenow', String(Math.round(done / steps * 100)));
    if (next) $('boot-text').textContent = next;
  };
  T.app.getVersion().then((v) => { $('boot-version').textContent = $('start-version').textContent = `Versi ${v}`; });
  try {
    const off = await T.event.listen('boot', (ev) => step({ viewer: 'Memeriksa perangkat audio', audio: 'Membaca proyek' }[ev.payload] || 'Membuka ruang kerja'));
    const fonts = Promise.all([FONT, FONT_BOLD, '600 40px Montserrat'].map((f) => document.fonts.load(f))).catch(() => {}).then(() => step());
    $('boot-text').textContent = 'Menyiapkan layar video';
    await Promise.all([invoke('boot'), fonts]);
    off();
    await Promise.all([startViewer(), startAudio()]);
    apply(await invoke('get_state'));
    step();
  } catch (e) {
    $('boot-text').textContent = `Alur Studio tidak bisa dimulai: ${e}`;
    return;
  }
  const ms = Math.round(performance.now() - t0);
  invoke('report_metrics', { m: { kind: 'boot', ms } });
  // a fast start would only flash the splash: keep it up for a second in all
  await new Promise((r) => { setTimeout(r, Math.max(0, 1000 - ms)); });
  $('splash').classList.add('gone');
  setTimeout(() => { $('splash').hidden = true; }, 200);
}
boot();
