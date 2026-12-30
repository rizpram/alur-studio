// Automated click-through of the Edit screen.
// Needs: built alur-app binary, tauri-driver on :4444, a display (Xvfb on Linux),
// and two fixture videos with frame codes (from `alur-spike run`).
//
//   APP=target/debug/alur-app FIXTURE=work/fixture OUT=work/e2e node tests/e2e/clickthrough.mjs
import { remote } from 'webdriverio';
import fs from 'node:fs';
import path from 'node:path';

const APP = path.resolve(process.env.APP || '../../target/debug/alur-app');
const FIX = path.resolve(process.env.FIXTURE || '/home/claude/work/fixture');
const OUT = path.resolve(process.env.OUT || '/home/claude/work/e2e');
fs.rmSync(OUT, { recursive: true, force: true });
fs.mkdirSync(OUT, { recursive: true });
const media = path.join(OUT, 'media');
fs.mkdirSync(media);
for (const f of ['camA.mp4', 'camB.mp4', 'recorder_master.wav']) fs.copyFileSync(path.join(FIX, f), path.join(media, f));
fs.writeFileSync(path.join(media, 'catatan.txt'), 'bukan media');

const log = [];
let failures = 0;
function record(step, ok, detail = '') {
  log.push({ step, ok, detail });
  if (!ok) failures += 1;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${step}${detail ? '  -> ' + detail : ''}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function session() {
  return remote({
    hostname: '127.0.0.1', port: +(process.env.PORT || 4444), logLevel: 'error',
    capabilities: { 'wdio:enforceWebDriverClassic': true, 'tauri:options': { application: APP } },
  });
}
const shot = (b, name) => b.saveScreenshot(path.join(OUT, name + '.png'));
const text = async (b, sel) => (await b.$(sel)).getText();
const visible = async (b, sel) => b.execute((s) => { const e = document.querySelector(s); return !!e && !e.closest('[hidden]') && !e.hidden; }, sel);
async function waitFor(b, fn, ms = 60000, label = '') {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) {
    if (await fn()) return true;
    await sleep(250);
  }
  throw new Error('timeout: ' + label);
}
const track = (st, name) => st.tracks.find((t) => t.name.split(' ')[0] === name);
const head = (b, name, key) => b.execute((n, k) => { const t = S.tracks.find((x) => x.name.split(' ')[0] === n); const e = [...document.querySelectorAll('#tl-heads button')].find((x) => x.dataset.key === t.id + k); e.click(); return true; }, name, key);
const headPressed = (b, name, key) => b.execute((n, k) => { const t = S.tracks.find((x) => x.name.split(' ')[0] === n); return [...document.querySelectorAll('#tl-heads button')].find((x) => x.dataset.key === t.id + k).getAttribute('aria-pressed'); }, name, key);
const pickAsset = async (b, name) => { await (await b.$(`.bin-item[title="${name}"]`)).click(); };
// as a person does it: go to the field, select what is there, type over it
const fill = async (b, sel, v) => { const e = await b.$(sel); await e.scrollIntoView(); await e.click(); await b.execute((x) => document.querySelector(x).select(), sel); for (const c of String(v)) await b.keys(c); };
// pointer position of a frame on a track, relative to the canvas centre
const at = (b, name, f, dy = 0.7) => b.execute((n, f, dy) => { const r = rows.find((x) => x.track && x.track.name.split(' ')[0] === n); const c = document.getElementById('tl').getBoundingClientRect(); return { x: Math.round(c.left + xOf(f)), y: Math.round(c.top + r.y + r.h * dy) }; }, name, f, dy);
async function dragOn(b, name, f0, f1, dx0 = 0, shift = false) {
  const p = await at(b, name, f0), q = await at(b, name, f1);
  if (shift) await b.performActions([{ type: 'key', id: 'k', actions: [{ type: 'keyDown', value: '\uE008' }] }]);
  await b.performActions([{ type: 'pointer', id: 'm', parameters: { pointerType: 'mouse' }, actions: [
    { type: 'pointerMove', duration: 0, x: p.x + dx0, y: p.y }, { type: 'pointerDown', button: 0 },
    { type: 'pointerMove', duration: 100, x: Math.round((p.x + q.x) / 2) + dx0, y: q.y }, { type: 'pointerMove', duration: 100, x: q.x + dx0, y: q.y },
    { type: 'pointerUp', button: 0 }] }]);
  if (shift) await b.performActions([{ type: 'key', id: 'k', actions: [{ type: 'keyUp', value: '\uE008' }] }]);
  await sleep(500);
}
const state = (b) => b.execute(() => window.__TAURI__.core.invoke('get_state'));
// Read the frame code drawn in the viewer canvas (same layout as alur_media::fixture).
const viewerCode = (b) => b.execute(() => {
  const c = document.getElementById('screen');
  const ctx = c.getContext('2d');
  const W = c.width, H = c.height, bits = 32;
  const bw = W / (bits + 8);
  let w = 0;
  for (let bit = 0; bit < bits; bit++) {
    const x0 = Math.floor(bw * (4 + bit)), y0 = Math.floor(H * 0.82), bh = Math.floor(H * 0.06);
    const d = ctx.getImageData(x0 + Math.floor(bw / 2), y0 + Math.floor(bh / 2), 1, 1).data;
    if ((d[0] + d[1] + d[2]) / 3 > 128) w |= (1 << bit);
  }
  w = w >>> 0;
  const payload = w & 0xFFFFFF;
  const chk = (payload ^ (payload >>> 8) ^ (payload >>> 16)) & 0xFF;
  if (chk !== (w >>> 24)) return null;
  return { frame: payload & 0xFFFFF, cam: (payload >>> 20) & 0xF };
});
async function seekTo(b, f) {
  await b.execute((f) => { document.getElementById('tl').focus(); }, f);
  await b.keys('Home');
  // Shift+Right = 1 s, Right = 1 frame
  const secs = Math.floor(f / 25), fr = f % 25;
  for (let i = 0; i < secs; i++) await b.keys(['Shift', 'ArrowRight']);
  for (let i = 0; i < fr; i++) await b.keys('ArrowRight');
  await sleep(300);
}

let b = await session();
try {
  await waitFor(b, () => visible(b, '#start'), 20000, 'start screen');
  await shot(b, '01-start');
  record('Start screen shown with no project', true);

  // empty name -> validation message (native required check first, then ours)
  await b.execute(() => document.getElementById('new-name').removeAttribute('required'));
  await (await b.$('#new-form button[type=submit]')).click();
  await sleep(200);
  record('Create with empty name -> validation', (await text(b, '#start-error')).includes('Isi nama proyek'), await text(b, '#start-error'));

  await (await b.$('#new-name')).setValue('Uji Klik');
  await b.execute((p) => { window.__ALUR_TEST_PICK = p; }, OUT);
  await (await b.$('#new-form button[type=submit]')).click();
  await waitFor(b, () => visible(b, '#app'), 10000, 'app');
  const projPath = path.join(OUT, 'Uji Klik', 'Uji Klik.alur');
  record('Create project -> Edit workspace opens, file written', fs.existsSync(projPath), projPath);
  record('Empty bin explains next step', await visible(b, '#bin-empty'), await text(b, '#bin-empty'));
  record('Empty viewer note', (await text(b, '#screen-note')).includes('Timeline masih kosong'));
  await shot(b, '02-empty-project');

  // import two videos and one non-media file
  await b.execute((p) => { window.__ALUR_TEST_PICK = p; }, [path.join(media, 'camA.mp4'), path.join(media, 'camB.mp4'), path.join(media, 'recorder_master.wav'), path.join(media, 'catatan.txt')]);
  await (await b.$('#import-btn')).click();
  await waitFor(b, async () => (await b.execute((q) => document.querySelectorAll(q).length, '.bin-item')) === 3, 20000, 'bin items');
  const toast1 = await text(b, '#toast');
  record('Import: 2 videos and 1 audio file listed, non-media rejected with reason', toast1.includes('catatan.txt') && toast1.includes('Tidak bisa dibaca'), toast1.slice(0, 120));
  await sleep(1500);
  await shot(b, '03-importing');
  const sawProgress = await b.execute(() => [...document.querySelectorAll('.bin-status')].some((m) => /Proxy \d+%|Antre proxy/.test(m.textContent)) && /Membuat proxy|antre/.test(document.getElementById('status-proxy').textContent));
  record('Proxy progress visible in the bin and the status bar', sawProgress);
  await waitFor(b, async () => (await text(b, '#status-proxy')) === 'Semua proxy siap', 180000, 'proxies');
  record('Both proxies complete', true);

  // insert camA at playhead 0
  await fill(b, '#bin-search', 'camb');
  record('Search narrows the bin to camB', (await b.execute((q) => document.querySelectorAll(q).length, '.bin-item')) === 1);
  await fill(b, '#bin-search', 'zzz');
  record('Search without a match says so', (await text(b, '#bin-nomatch')).includes('zzz'));
  await b.execute(() => { const e = document.getElementById('bin-search'); e.value = ''; e.dispatchEvent(new Event('input')); });
  await pickAsset(b, 'camA');
  await (await b.$('#insert-btn')).click();
  await waitFor(b, async () => (await state(b)).duration_frames > 0, 5000, 'insert');
  let st = await state(b);
  record('Insert camA -> V1+A1 linked clips', track(st, 'V1').clips.length === 1 && track(st, 'A1').clips.length === 1 && track(st, 'V1').clips[0].linked, `duration ${st.duration_frames} frames`);
  await sleep(800);
  let code = await viewerCode(b);
  record('Viewer shows source frame 0 of camA', code && code.frame === 0 && code.cam === 1, JSON.stringify(code));
  await shot(b, '04-inserted');

  // frame stepping
  await (await b.$('#tl')).click();
  await b.keys('Home');
  for (let i = 0; i < 10; i++) await b.keys('ArrowRight');
  await sleep(500);
  code = await viewerCode(b);
  record('Right arrow x10 -> timecode 00:00:00:10, viewer frame 10', (await text(b, '#timecode')) === '00:00:00:10' && code && code.frame === 10, `${await text(b, '#timecode')} ${JSON.stringify(code)}`);
  await (await b.$('#step-back')).click();
  await sleep(400);
  code = await viewerCode(b);
  record('Step-back button -> frame 9', code && code.frame === 9, JSON.stringify(code));

  // playback 5 s
  await (await b.$('#play')).click();
  await sleep(5000);
  await (await b.$('#play')).click();
  await sleep(300);
  const metrics = await b.execute(() => window.__TAURI__.core.invoke('take_metrics'));
  const pm = metrics.find((m) => m.kind === 'playback');
  record('Play/pause button plays then stops', !!pm && pm.wanted > 100, JSON.stringify(pm));

  // blade at 250
  await seekTo(b, 250);
  await b.keys('b');
  await sleep(400);
  st = await state(b);
  record('B key blades V1 and A1 at 00:00:10:00', track(st, 'V1').clips.length === 2 && track(st, 'A1').clips.length === 2 && track(st, 'V1').clips[1].start === 250);

  // In 300, Out 400, ripple delete
  const before = st.duration_frames;
  await seekTo(b, 300);
  await (await b.$('#in-btn')).click();
  await seekTo(b, 400);
  await (await b.$('#out-btn')).click();
  record('In/Out shown', (await text(b, '#inout')).includes('In 00:00:12:00') && (await text(b, '#inout')).includes('Out 00:00:16:00'), await text(b, '#inout'));
  await (await b.$('#ripple-btn')).click();
  await sleep(400);
  st = await state(b);
  record('Ripple delete In..Out removes 100 frames on all tracks', st.duration_frames === before - 100, `${before} -> ${st.duration_frames}`);
  await seekTo(b, 300);
  code = await viewerCode(b);
  record('After ripple, frame 300 shows source frame 400', code && code.frame === 400, JSON.stringify(code));
  await shot(b, '05-after-ripple');

  // undo / redo buttons and shortcuts
  await (await b.$('#undo-btn')).click();
  await sleep(400);
  record('Undo restores duration', (await state(b)).duration_frames === before);
  await b.keys(['Control', 'Shift', 'z']);
  await sleep(400);
  record('Ctrl+Shift+Z redoes', (await state(b)).duration_frames === before - 100);

  // select clip by clicking, delete (lift), undo
  await (await b.$('#zoom-fit')).click();
  await sleep(300);
  await dragOn(b, 'V1', 60, 60);
  record('Click on clip selects it, inspector shows its name', (await visible(b, '#clip-pane')) && (await text(b, '#clip-name')) === 'camA');
  const n0 = track(await state(b), 'V1').clips.length;
  await (await b.$('#del-clip-btn')).click();
  await sleep(400);
  st = await state(b);
  record('Hapus klip removes the linked pair without closing the gap', track(st, 'V1').clips.length === n0 - 1 && track(st, 'A1').clips.length === n0 - 1 && st.duration_frames === before - 100);
  await (await b.$('#undo-btn')).click();
  await sleep(400);

  // mouse trims: pull the end of the first clip left, then ripple it
  const v1 = async () => track(await state(b), 'V1').clips;
  await dragOn(b, 'V1', 250, 200, -2);
  let cs = await v1();
  record('Dragging a clip edge trims it and leaves a gap', Math.abs(cs[0].frames - 200) <= 4 && cs[1].start === 250, `frames 250 -> ${cs[0].frames}`);
  await b.keys(['Control', 'z']); await sleep(300);
  await dragOn(b, 'V1', 250, 200, -2, true);
  cs = await v1();
  record('Shift while dragging closes the gap', cs[0].frames < 210 && cs[1].start === cs[0].frames, `next clip starts at ${cs[1].start}`);
  await b.keys(['Control', 'z']); await sleep(300);
  await b.keys('n');
  record('N picks the Roll tool', (await (await b.$('[data-tool=roll]')).getAttribute('aria-pressed')) === 'true');
  await dragOn(b, 'V1', 250, 220, -2);
  cs = await v1();
  record('Roll tool moves the cut, both clips still touch', cs[0].frames < 230 && cs[1].start === cs[0].frames && (await state(b)).duration_frames === before - 100, `cut 250 -> ${cs[1].start}`);
  await b.keys(['Control', 'z']); await sleep(300);
  await b.keys('v');
  await b.keys('Escape');

  // locked track blocks ripple with a readable reason
  await head(b, 'A1', 'lock');
  await sleep(300);
  record('Lock A1 toggles aria-pressed', (await headPressed(b, 'A1', 'lock')) === 'true');
  await seekTo(b, 50); await b.keys('i'); await seekTo(b, 75); await b.keys('o');
  await b.keys(['Shift', 'Delete']);
  await sleep(500);
  const t2 = await text(b, '#toast');
  record('Ripple with locked A1 refused with reason, nothing changed', t2.includes('A1 Dialog terkunci') && (await state(b)).duration_frames === before - 100, t2);
  await shot(b, '06-locked-refused');
  await head(b, 'A1', 'lock');
  await b.keys('Escape');

  // insert camB at 00:00:20:00
  await seekTo(b, 500);
  await pickAsset(b, 'camB');
  await (await b.$('#insert-btn')).click();
  await sleep(600);
  code = await viewerCode(b);
  record('Insert camB at playhead, viewer shows camB frame 0', code && code.cam === 2 && code.frame === 0, JSON.stringify(code));

  // keyboard-only clip selection, then slip / slide / roll on camB. Cut
  // camB at 600 first so its first piece has source handles on both sides.
  await seekTo(b, 600);
  await b.keys('b');
  await sleep(300);
  await seekTo(b, 510);
  await b.keys('ArrowUp');
  await sleep(200);
  const clipOn = (st, f) => st.tracks.find((t) => t.kind === 'video').clips.find((c) => f >= c.start && f < c.start + c.frames);
  const clipAtA1 = (st, f) => track(st, 'A1').clips.find((c) => f >= c.start && f < c.start + c.frames);
  let st0 = await state(b);
  const camB = clipOn(st0, 510);
  record('ArrowUp selects the video clip under the playhead, inspector follows', camB && camB.name === 'camB' && (await text(b, '#clip-name')) === 'camB', camB && camB.name);
  await b.keys(['Alt', '.']);
  await sleep(500);
  code = await viewerCode(b);
  record('Alt+. slips camB by one frame: viewer shows camB frame 11 at the same position', code && code.cam === 2 && code.frame === 11, JSON.stringify(code));
  await b.keys('.');
  await sleep(500);
  let st1 = await state(b);
  const moved = st1.tracks.find((t) => t.kind === 'video').clips.find((c) => c.id === camB.id);
  record('. slides camB one frame later, sequence length unchanged', moved.start === camB.start + 1 && st1.duration_frames === st0.duration_frames, `start ${camB.start} -> ${moved.start}`);
  await b.keys(']');
  await sleep(500);
  st1 = await state(b);
  const rolled = st1.tracks.find((t) => t.kind === 'video').clips.find((c) => c.id === camB.id);
  record('] rolls the cut at the end of camB one frame later', rolled.frames === camB.frames + 1 && st1.duration_frames === st0.duration_frames, `frames ${camB.frames} -> ${rolled.frames}`);
  for (let i = 0; i < 3; i++) { await b.keys(['Control', 'z']); await sleep(300); }
  st1 = await state(b);
  const back = st1.tracks.find((t) => t.kind === 'video').clips.find((c) => c.id === camB.id);
  record('Three undos restore camB piece exactly', back.start === camB.start && back.frames === camB.frames);
  await b.keys('Escape');

  // compound clip, version, replace
  await seekTo(b, 510);
  await b.keys('ArrowUp');
  await sleep(200);
  await (await b.$('#compound-btn')).click();
  await fill(b, '#compound-name', 'Pembuka camB');
  await (await b.$('#compound-form button[type=submit]')).click();
  await sleep(600);
  st = await state(b);
  let made = clipOn(st, 510);
  record('Jadikan compound: picture and sound become one named clip', made.name === 'Pembuka camB' && made.compound === 2 && !clipAtA1(st, 510), `${made.name}, ${made.compound} klip`);
  code = await viewerCode(b);
  record('Viewer still shows camB frame 10 through the compound', code && code.cam === 2 && code.frame === 10, JSON.stringify(code));
  record('Replace is disabled on a compound, with the reason', !(await (await b.$('#replace-btn')).isEnabled()) && (await text(b, '#replace-note')).includes('Buka compound'), await text(b, '#replace-note'));
  await shot(b, '09-compound');
  await (await b.$('#expand-btn')).click();
  await sleep(500);
  st = await state(b);
  record('Buka compound restores picture and sound', clipOn(st, 510).name === 'camB' && !clipOn(st, 510).compound && !!clipAtA1(st, 510));

  await (await b.$('#tab-versions')).click();
  record('Versi tab explains the empty list', (await text(b, '#version-empty')).includes('Belum ada versi'));
  await (await b.$('#version-form button[type=submit]')).click();
  await sleep(300);
  record('Version without a name -> validation', (await text(b, '#version-error')).includes('Isi nama versi'), await text(b, '#version-error'));
  await fill(b, '#version-name', 'Susunan awal');
  await (await b.$('#version-form button[type=submit]')).click();
  await sleep(500);
  record('Simpan versi lists the version', (await text(b, '#version-list')).includes('Susunan awal') && (await text(b, '#tab-versions')) === 'Versi (1)');

  await (await b.$('#tab-clip')).click();
  await seekTo(b, 510);
  await b.keys('Escape'); await b.keys('ArrowUp');
  await pickAsset(b, 'camA');
  await sleep(200);
  const soundBefore = clipAtA1(await state(b), 510).name;
  await (await b.$('#replace-btn')).click();
  await sleep(700);
  st = await state(b);
  code = await viewerCode(b);
  record('Ganti dengan camA swaps the picture, keeps place, length and sound', clipOn(st, 510).name === 'camA' && clipOn(st, 510).frames === camB.frames && clipAtA1(st, 510).name === soundBefore && code && code.cam === 1 && code.frame === 10, `${JSON.stringify(code)} audio=${clipAtA1(st, 510).name}`);

  await (await b.$('#tab-versions')).click();
  await (await b.$('#version-list button')).click();
  await sleep(700);
  st = await state(b);
  record('Pulihkan brings the version back', clipOn(st, 510).name === 'camB', await text(b, '#toast'));
  await b.keys('Escape');
  await b.execute(() => document.getElementById('tl').focus());
  await b.keys(['Control', 'z']); await sleep(400);
  record('Undo after restore returns to the replaced clip', clipOn(await state(b), 510).name === 'camA');
  await b.keys(['Control', 'Shift', 'z']); await sleep(400);
  await shot(b, '10-versions');
  const del = async () => (await b.$$('#version-list button'))[1];
  await (await del()).click(); await sleep(200);
  record('Hapus versi asks first', (await text(b, '#version-list')).includes('Hapus selamanya'));
  await (await del()).click(); await sleep(200);
  record('Batal keeps the version', (await state(b)).snapshots.length === 1);
  await (await del()).click(); await sleep(200);
  await (await b.$('#version-list button')).click(); await sleep(500);
  record('Hapus selamanya removes it', (await state(b)).snapshots.length === 0);
  await (await b.$('#tab-clip')).click();

  // B-roll over the picture only: V2 as target, no audio target
  await head(b, 'V2', 'target');
  await head(b, 'A1', 'target');
  await seekTo(b, 100);
  await pickAsset(b, 'camB');
  record('Target note names V2 only', (await text(b, '#target-note')).startsWith('Tujuan: V2.'), await text(b, '#target-note'));
  const durBefore = (await state(b)).duration_frames;
  await (await b.$('#overwrite-btn')).click();
  await sleep(700);
  st = await state(b);
  code = await viewerCode(b);
  record('Timpa puts camB on V2 over V1, nothing else moves', track(st, 'V2').clips.length === 1 && track(st, 'V1').clips[0].start === 0 && code && code.cam === 2, JSON.stringify(code));
  await head(b, 'V2', 'mute'); await sleep(600);
  code = await viewerCode(b);
  record('Hiding V2 shows V1 again', code && code.cam === 1, JSON.stringify(code));
  await head(b, 'V2', 'mute'); await sleep(300);
  // shorten the B-roll to 100 frames with W
  await seekTo(b, 200);
  await b.keys('Escape'); await b.keys('ArrowUp'); await b.keys('w');
  await sleep(500);
  st = await state(b);
  record('W trims the end of the selected clip to the playhead', track(st, 'V2').clips[0].frames === 100 && st.duration_frames === durBefore, `frames ${track(st, 'V2').clips[0].frames}`);

  // music on A3, volume
  await head(b, 'A3', 'target');
  await b.keys('Home');
  await seekTo(b, 0);
  await pickAsset(b, 'recorder_master');
  await (await b.$('#overwrite-btn')).click();
  await sleep(500);
  st = await state(b);
  record('Audio-only file goes to the chosen audio track', track(st, 'A3').clips.length === 1);
  await seekTo(b, 0);
  await b.keys('Escape'); await b.keys('ArrowDown'); await b.keys('ArrowDown');
  await sleep(200);
  await fill(b, '#gain', '-12');
  await b.keys('Tab'); await sleep(400);
  record('Volume field sets the clip gain', track(await state(b), 'A3').clips[0].gain_db === -12, await text(b, '#clip-name'));
  await head(b, 'A3', 'solo'); await sleep(300);
  record('Solo toggles on A3', track(await state(b), 'A3').solo === true);
  await head(b, 'A3', 'solo'); await sleep(300);

  // story sections
  for (const [f, title] of [[0, 'Pembuka'], [250, 'Isi']]) {
    await seekTo(b, f);
    await b.keys('m'); await sleep(200);
    await fill(b, '#story-title', title);
    await b.keys('Enter'); await sleep(400);
  }
  st = await state(b);
  record('M adds named story sections at the playhead', st.story.map((x) => `${x.start} ${x.title}`).join() === '0 Pembuka,250 Isi', JSON.stringify(st.story.map((x) => [x.start, x.title])));
  const band = await b.execute(() => { const c = document.getElementById('tl').getBoundingClientRect(); return { x: Math.round(c.left + xOf(260)), y: Math.round(c.top + 34) }; });
  await b.performActions([{ type: 'pointer', id: 'm', parameters: { pointerType: 'mouse' }, actions: [{ type: 'pointerMove', duration: 0, ...band }, { type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }] }]);
  await sleep(300);
  await fill(b, '#story-title', 'Inti');
  await b.keys('Enter'); await sleep(400);
  record('Clicking a section jumps there and renames it', (await state(b)).story[1].title === 'Inti' && (await text(b, '#timecode')) === '00:00:10:00', await text(b, '#timecode'));

  // Story Lock on the selected clip
  await seekTo(b, 300);
  await b.keys('Escape'); await b.keys('ArrowUp'); await sleep(200);
  await (await b.$('#lock-btn')).click(); await sleep(400);
  record('Kunci dari Alur AI shows the lock in the inspector', (await state(b)).locks.length === 1 && (await text(b, '#clip-lock')).includes('Terkunci'), await text(b, '#clip-lock'));

  // thumbnails and waveforms
  await waitFor(b, () => b.execute(() => !mediaBusy && !wantedMedia.length), 60000, 'timeline pictures');
  const pics = await b.execute(() => ({ thumbs: [...thumbs.values()].filter(Boolean).length, failed: [...thumbs.values(), ...peaks.values()].filter((v) => v === null).length, waves: [...peaks.values()].filter((v) => v && v.some((x) => x > 0)).length }));
  record('Timeline has thumbnails and waveforms, none failed', pics.thumbs > 0 && pics.waves === 3 && pics.failed === 0, JSON.stringify(pics));
  await b.execute(() => document.getElementById('zoom-fit').click());
  await seekTo(b, 330);
  await shot(b, '11-edit-full');

  // layout at the smallest window: nothing may stick out
  const overflow = () => b.execute(() => [...document.querySelectorAll('.topbar, .bin, .viewer, .inspector, .timeline, .status, .transport, .tl-toolbar, .bin-detail')].filter((e) => e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().bottom > innerHeight + 1).map((e) => e.className));
  record('No panel overflows at the default size', (await overflow()).length === 0, JSON.stringify(await overflow()));
  await b.setWindowSize(1024, 640); await sleep(700);
  record('No panel overflows at 1024x640', (await overflow()).length === 0, JSON.stringify([await overflow(), await b.execute(() => [innerWidth, innerHeight])]));
  await shot(b, '12-smallest');
  await b.setWindowSize(1440, 900); await sleep(700);

  // keyboard focus is visible
  const focusInfo = await b.execute(() => {
    document.getElementById('import-btn').focus({ focusVisible: true });
    const cs = getComputedStyle(document.activeElement);
    return { id: document.activeElement.id, outline: cs.outlineStyle, width: cs.outlineWidth };
  });
  await b.keys('Tab');
  const next = await b.execute(() => document.activeElement && (document.activeElement.id || document.activeElement.textContent));
  record('Tab moves focus; focused control has a visible outline', focusInfo.outline !== 'none' && !!next, `${JSON.stringify(focusInfo)} next=${next}`);

  // save
  await b.keys(['Control', 's']);
  await sleep(500);
  record('Ctrl+S -> Tersimpan', (await text(b, '#save-state')) === 'Tersimpan');
  await shot(b, '07-final');

  // crash: one more edit, then kill the app before autosave
  await seekTo(b, 100);
  await b.keys('b');
  await sleep(300);
  const expected = (await state(b)).tracks.map((t) => t.clips.length);
  await b.deleteSession();
  b = null;
  await sleep(500);

  // relaunch, offline camB, recover
  fs.renameSync(path.join(media, 'camB.mp4'), path.join(media, 'camB-pindah.mp4'));
  b = await session();
  await waitFor(b, () => visible(b, '#start'), 20000, 'start 2');
  await b.execute((p) => { window.__ALUR_TEST_PICK = p; }, projPath);
  await (await b.$('#open-btn')).click();
  await waitFor(b, () => visible(b, '#app'), 10000, 'reopen');
  st = await state(b);
  const got = st.tracks.map((t) => t.clips.length);
  const t3 = await text(b, '#toast');
  record('Reopen after kill: journal replayed, last blade kept', JSON.stringify(got) === JSON.stringify(expected), `${t3} clips=${JSON.stringify(got)}`);
  await pickAsset(b, 'camB');
  const gone = { row: await text(b, '.bin-item[title="camB"]'), why: await text(b, '#bin-problem'), bar: await text(b, '#status-missing'), insert: await visible(b, '#insert-btn') };
  record('Moved camB: marked in bin and status bar, reason shown, no insert button', gone.row.includes('File pindah') && gone.why.includes('tidak ada di lokasi') && gone.bar.startsWith('1 file pindah') && !gone.insert, JSON.stringify(gone));
  await sleep(800);
  await shot(b, '08-recovered-offline');

  // playback must keep going over a clip whose file is gone
  await seekTo(b, 520);
  await b.keys(' '); await sleep(2500); await b.keys(' '); await sleep(300);
  record('Playback runs over a moved file', (await b.execute(() => playhead)) > 540, await text(b, '#timecode'));

  const pickNext = (p) => b.execute((v) => { window.__ALUR_TEST_PICK = v; }, p);
  // the wrong file is refused, the archive waits for the missing one
  await pickNext(path.join(media, 'camA.mp4'));
  await (await b.$('#relink-file-btn')).click(); await sleep(500);
  record('Picking a different file is refused with a way forward', (await text(b, '#toast')).includes('berbeda'), await text(b, '#toast'));
  await b.execute(() => document.getElementById('tl').focus());
  await b.keys('Escape');
  await pickNext(OUT);
  await (await b.$('#archive-btn')).click(); await sleep(700);
  record('Archive refused while a file is missing', (await text(b, '#toast')).includes('camB.mp4'), await text(b, '#toast'));

  // search a folder without it, then the real one (renamed, two levels down)
  const elsewhere = path.join(OUT, 'disk lain', 'kartu 2');
  fs.mkdirSync(elsewhere, { recursive: true });
  fs.writeFileSync(path.join(elsewhere, 'camB.mp4'), 'bukan isi yang sama');
  await pickNext(path.join(OUT, 'disk lain'));
  await (await b.$('#relink-btn')).click(); await sleep(700);
  record('Same name with other content is reported, not linked', (await text(b, '#toast')).includes('isinya berbeda') && (await visible(b, '#relink-btn')), await text(b, '#toast'));
  fs.renameSync(path.join(media, 'camB-pindah.mp4'), path.join(elsewhere, 'nama baru.mp4'));
  await pickNext(path.join(OUT, 'disk lain'));
  await (await b.$('#relink-btn')).click();
  await waitFor(b, async () => !(await visible(b, '#status-missing')), 10000, 'relink');
  st = await state(b);
  record('Cari file relinks the renamed file by content', st.assets.find((a) => a.name === 'camB').path.endsWith('kartu 2/nama baru.mp4') && !(await visible(b, '#relink-btn')), await text(b, '#toast'));

  // proxy or original
  await seekTo(b, 100);
  await (await b.$('#quality-btn')).click(); await sleep(1500);
  code = await viewerCode(b);
  record('Preview from the original shows the same frame', (await text(b, '#quality-btn')) === 'File asli' && code && code.cam === 2 && code.frame === 0, JSON.stringify(code));
  await (await b.$('#quality-btn')).click(); await sleep(500);

  // archive, move it, open it with the originals gone
  await b.keys('Escape');
  await b.execute(() => { document.getElementById('tl').focus(); });
  await b.keys('Escape'); await sleep(300);
  const size = await text(b, '#archive-size');
  await pickNext(OUT);
  await (await b.$('#archive-btn')).click();
  const made2 = path.join(OUT, 'Uji Klik arsip');
  await waitFor(b, async () => fs.existsSync(made2), 60000, 'archive');
  await sleep(500);
  record('Arsip holds the project and its media', fs.readdirSync(path.join(made2, 'media')).length === 3 && fs.existsSync(path.join(made2, 'Uji Klik.alur')) && size.startsWith('3 file'), `${size}; ${fs.readdirSync(path.join(made2, 'media')).join(', ')}`);
  const tracksBefore = JSON.stringify((await state(b)).tracks);
  await shot(b, '13-relinked');
  await b.deleteSession(); b = null;
  const carried = path.join(OUT, 'komputer lain');
  fs.renameSync(made2, carried);
  fs.renameSync(media, media + ' hilang');
  fs.renameSync(path.join(OUT, 'disk lain'), path.join(OUT, 'disk dicabut'));
  b = await session();
  await waitFor(b, () => visible(b, '#start'), 20000, 'start 3');
  await b.execute((p) => { window.__ALUR_TEST_PICK = p; }, path.join(carried, 'Uji Klik.alur'));
  await (await b.$('#open-btn')).click();
  await waitFor(b, () => visible(b, '#app'), 20000, 'open archive');
  st = await state(b);
  record('Moved archive opens with every file found and the same timeline', st.assets.every((a) => !a.offline && a.path.includes('komputer lain/media')) && JSON.stringify(st.tracks) === tracksBefore, st.assets.map((a) => a.path.split('/').slice(-3).join('/')).join(' | '));
  await waitFor(b, async () => (await text(b, '#status-proxy')) === 'Semua proxy siap', 180000, 'archive proxies');
  record('Proxies are rebuilt for the opened archive', true);
} catch (e) {
  record('Unexpected error', false, String(e && e.stack || e));
  if (b) await shot(b, 'zz-error').catch(() => {});
} finally {
  if (b) await b.deleteSession().catch(() => {});
  fs.writeFileSync(path.join(OUT, 'clickthrough.json'), JSON.stringify(log, null, 2));
  console.log(`\n${log.length - failures}/${log.length} steps passed`);
  process.exit(failures ? 1 : 0);
}
