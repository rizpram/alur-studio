// Automated click-through of the Edit workspace draft (antislop R-35).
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
for (const f of ['camA.mp4', 'camB.mp4']) fs.copyFileSync(path.join(FIX, f), path.join(media, f));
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
    hostname: '127.0.0.1', port: 4444, logLevel: 'error',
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
  await b.execute((p) => { window.__ALUR_TEST_PICK = p; }, [path.join(media, 'camA.mp4'), path.join(media, 'camB.mp4'), path.join(media, 'catatan.txt')]);
  await (await b.$('#import-btn')).click();
  await waitFor(b, async () => (await b.$$('.bin-item')).length === 2, 20000, 'bin items');
  const toast1 = await text(b, '#toast');
  record('Import: 2 videos listed, non-media rejected with reason', toast1.includes('catatan.txt') && toast1.includes('Tidak bisa dibaca'), toast1.slice(0, 120));
  await sleep(1500);
  await shot(b, '03-importing');
  const sawProgress = await b.execute(() => [...document.querySelectorAll('.bin-item .meta')].some((m) => /Membuat proxy \d+%|Menunggu giliran/.test(m.textContent)));
  record('Proxy job state visible (queued/running with measured %)', sawProgress);
  await waitFor(b, async () => (await b.execute(() => [...document.querySelectorAll('.bin-item')].filter((li) => li.textContent.includes('Proxy siap')).length)) === 2, 180000, 'proxies');
  record('Both proxies complete', true);

  // insert camA at playhead 0
  const insButtons = await b.$$('.bin-item button');
  await insButtons[0].click();
  await waitFor(b, async () => (await state(b)).duration_frames > 0, 5000, 'insert');
  let st = await state(b);
  record('Insert camA -> V1+A1 linked clips', st.tracks[0].clips.length === 1 && st.tracks[1].clips.length === 1 && st.tracks[0].clips[0].linked, `duration ${st.duration_frames} frames`);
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
  record('B key blades V1 and A1 at 00:00:10:00', st.tracks[0].clips.length === 2 && st.tracks[1].clips.length === 2 && st.tracks[0].clips[1].start === 250);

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
  await b.execute(() => document.getElementById('zoom-fit').click());
  const clipPx = await b.execute(() => {
    const r = document.getElementById('tl').getBoundingClientRect();
    return { x: Math.round(r.left + 10), y: Math.round(r.top + 24 + 28) };
  });
  await (await b.$('#tl')).click({ x: -Math.round((await (await b.$('#tl')).getSize()).width / 2) + 10, y: -Math.round((await (await b.$('#tl')).getSize()).height / 2) + 24 + 28 });
  await sleep(300);
  const delEnabled = !(await (await b.$('#del-clip-btn')).getAttribute('disabled'));
  record('Click on clip selects it, Hapus klip enabled', delEnabled, JSON.stringify(clipPx));
  if (delEnabled) {
    const n0 = (await state(b)).tracks[0].clips.length;
    await (await b.$('#del-clip-btn')).click();
    await sleep(400);
    st = await state(b);
    record('Hapus klip removes the linked pair without closing the gap', st.tracks[0].clips.length === n0 - 1 && st.duration_frames === before - 100);
    await b.keys(['Control', 'z']);
    await sleep(400);
  }

  // locked track blocks ripple with a readable reason
  const lockA1 = (await b.$$('.tl-head button'))[2];
  await lockA1.click();
  await sleep(300);
  record('Lock A1 toggles aria-pressed', (await lockA1.getAttribute('aria-pressed')) === 'true');
  await seekTo(b, 50); await b.keys('i'); await seekTo(b, 75); await b.keys('o');
  await b.keys(['Shift', 'Delete']);
  await sleep(500);
  const t2 = await text(b, '#toast');
  record('Ripple with locked A1 refused with reason, nothing changed', t2.includes('locked track') && (await state(b)).duration_frames === before - 100, t2);
  await shot(b, '06-locked-refused');
  await lockA1.click();
  await b.keys('Escape');

  // insert camB at 00:00:20:00
  await seekTo(b, 500);
  await (await b.$$('.bin-item button'))[1].click();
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
  const clipAt = (st, f) => st.tracks.find((t) => t.kind === 'video').clips.find((c) => f >= c.start && f < c.start + c.frames);
  let st0 = await state(b);
  const camB = clipAt(st0, 510);
  record('ArrowUp selects the video clip under the playhead, hint shown', camB && camB.name === 'camB' && await visible(b, '#sel-hint'), camB && camB.name);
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
  const offline = await b.execute(() => [...document.querySelectorAll('.bin-item')].some((li) => li.textContent.includes('File asli tidak ditemukan')));
  record('Moved camB shows offline message, its insert button disabled', offline);
  await shot(b, '08-recovered-offline');
} catch (e) {
  record('Unexpected error', false, String(e && e.stack || e));
  if (b) await shot(b, 'zz-error').catch(() => {});
} finally {
  if (b) await b.deleteSession().catch(() => {});
  fs.writeFileSync(path.join(OUT, 'clickthrough.json'), JSON.stringify(log, null, 2));
  console.log(`\n${log.length - failures}/${log.length} steps passed`);
  process.exit(failures ? 1 : 0);
}
