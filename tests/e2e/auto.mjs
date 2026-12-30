// Automated click-through of automatic cutting (Story) and mixing (Mix), on
// real Indonesian speech. Same needs as clickthrough.mjs, without FIXTURE.
// Every run writes to a new folder under OUT-auto.
import { remote } from 'webdriverio';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const APP = path.resolve(process.env.APP || '../../target/debug/alur-app');
const BASE = path.resolve(process.env.OUT) + '-auto';
const PORT = +(process.env.PORT || 4444);
const VOICE = path.resolve('../../crates/alur-media/tests/data');
fs.mkdirSync(BASE, { recursive: true });
const OUT = fs.mkdtempSync(path.join(BASE, 'run-'));
const talk = path.join(OUT, 'Wawancara.mp4'), music = path.join(OUT, 'Musik latar.wav');
const ffmpeg = (...a) => execFileSync('ffmpeg', ['-y', '-v', 'error', ...a]);
// speaker, pause, a much softer speaker, pause, applause, pause, first speaker,
// with room noise under it. Put together here so every run gets the same sound.
const RATE = 48000;
let seed = 77;
const noise = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 2 ** 31 - 1; };
const voice = (name, gain) => {
  const raw = execFileSync('ffmpeg', ['-v', 'error', '-i', path.join(VOICE, name), '-ac', '1', '-ar', String(RATE), '-f', 'f32le', '-'], { maxBuffer: 1 << 28 });
  return Float32Array.from({ length: raw.length >> 2 }, (_, i) => raw.readFloatLE(i * 4) * gain);
};
const claps = new Float32Array(3 * RATE);
for (let c = 0; c < 180; c += 1) {
  const at = Math.floor((noise() + 1) / 2 * (claps.length - 900)), loud = 0.05 + 0.1 * Math.abs(noise());
  for (let i = 0; i < 900; i += 1) claps[at + i] += noise() * loud * Math.exp(-i / 180);
}
const first = voice('ucapan-a.ogg', 1), rest = new Float32Array(2.5 * RATE);
const parts = [first, rest, voice('ucapan-b.ogg', 0.16), rest, claps, rest, first];
const mix = new Float32Array(parts.reduce((n, p) => n + p.length, 0));
parts.reduce((at, p) => { mix.set(p, at); return at + p.length; }, 0);
const raw = path.join(OUT, 'wawancara.f32');
fs.writeFileSync(raw, mix.map((v) => v + noise() * 0.001));
ffmpeg('-f', 'f32le', '-ar', String(RATE), '-ac', '1', '-i', raw, '-filter_complex', '[0:a]showwaves=s=640x360:r=25,format=yuv420p[v]',
  '-map', '[v]', '-map', '0:a', '-c:v', 'libx264', '-preset', 'veryfast', '-c:a', 'aac', '-b:a', '160k', talk);
ffmpeg('-f', 'lavfi', '-i', "aevalsrc='0.2*(sin(2*PI*220*t)+sin(2*PI*277*t)+sin(2*PI*330*t))*exp(-3*mod(t,0.5))':s=48000:d=40", music);

let failures = 0, count = 0;
function record(step, ok, detail = '') {
  count += 1;
  if (!ok) failures += 1;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${step}${detail ? '  -> ' + detail : ''}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const session = () => remote({ hostname: '127.0.0.1', port: PORT, logLevel: 'error', capabilities: { 'wdio:enforceWebDriverClassic': true, 'tauri:options': { application: APP } } });
async function until(fn, ms, label) {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) { if (await fn()) return true; await sleep(150); }
  throw new Error('timeout: ' + label);
}
const b = await session();
const state = () => b.execute(() => window.__TAURI__.core.invoke('get_state'));
const text = async (s) => (await b.$(s)).getText();
const click = async (s) => { await (await b.$(s)).scrollIntoView(); await (await b.$(s)).click(); };
const fill = async (s, v) => { await click(s); await b.execute((x) => document.querySelector(x).select(), s); for (const c of String(v)) await b.keys(c); };
const shown = (s) => b.execute((x) => { const e = document.querySelector(x); return !!e && !e.closest('[hidden]') && e.getClientRects().length > 0; }, s);
const next = (p) => b.execute((v) => { window.__ALUR_TEST_PICK = v; }, p);
const go = async (ws) => { await click(`.screen-tab[data-ws="${ws}"]`); await sleep(400); };
const seekTo = async (f) => { await b.execute((x) => { stop(); seek(x); document.getElementById('tl').focus(); }, f); await sleep(300); };
const undo = async () => { await b.execute(() => document.getElementById('tl').focus()); await b.keys(['Control', 'z']); await sleep(400); };
const choose = (s, v) => b.execute((q, x) => { const e = document.querySelector(q); e.value = x; e.dispatchEvent(new Event('change')); }, s, v);
// counted in the page: a list redrawn between two driver calls would fail
const rowsIn = (s) => b.execute((q) => document.querySelectorAll(q).length, s);
const tr = (st, n) => st.tracks.find((t) => t.name.startsWith(n + ' '));
const overflow = () => b.execute(() => [...document.querySelectorAll('.topbar, .app > section, .status, .transport, .tl-toolbar, .panel-head, .ch, .scroll')].filter((e) => !e.closest('[hidden]') && e.getClientRects().length && (e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().bottom > innerHeight + 1)).map((e) => `${e.className} ${e.scrollWidth}>${e.clientWidth}`));
const shots = async (name) => {
  await sleep(500);
  const a = await overflow();
  await b.saveScreenshot(path.join(OUT, name + '.png'));
  await b.setWindowSize(1024, 640); await sleep(600);
  const s = await overflow();
  await b.saveScreenshot(path.join(OUT, name + '-kecil.png'));
  await b.setWindowSize(1440, 900); await sleep(400);
  record(`${name}: nothing sticks out at 1440x900 and 1024x640`, !a.length && !s.length, JSON.stringify([a, s]));
};
const errors = () => b.execute(() => window.__errs || []);

try {
  await until(() => shown('#start'), 20000, 'start');
  await b.setWindowSize(1440, 900);
  await b.execute(() => { window.__errs = []; window.addEventListener('error', (e) => window.__errs.push(e.message)); window.addEventListener('unhandledrejection', (e) => window.__errs.push(String(e.reason))); });
  await fill('#new-name', 'Wawancara'); await next(OUT); await click('#new-form button');
  await until(() => shown('#app'), 10000, 'app');
  await go('story'); await click('#pause-find'); await sleep(300);
  record('Cutting an empty timeline says what to do', (await text('#toast')).includes('Belum ada suara'), await text('#toast'));
  await go('mix');
  record('Mixing an empty timeline is not offered', !(await (await b.$('#mix-auto')).isEnabled()));
  await go('edit');
  await next([talk, music]); await click('#import-btn');
  await until(async () => (await state()).assets.length === 2, 20000, 'import');
  await click('.bin-item[title="Wawancara"]'); await click('#overwrite-btn'); await sleep(500);
  await seekTo(0);
  await b.execute(() => { target.video = null; target.audio = S.tracks.find((t) => t.name.startsWith('A3')).id; });
  await click('.bin-item[title="Musik latar"]'); await click('#overwrite-btn'); await sleep(500);
  const st = await state();
  record('Speech on A1, music on A3', tr(st, 'A1').clips.length === 1 && tr(st, 'A3').clips.length === 1 && Math.abs(tr(st, 'A1').clips[0].frames - mix.length / RATE * 25) < 3, `${tr(st, 'A1').clips[0].frames} of ${st.duration_frames} frames`);

  // ---------- cutting ----------
  await go('story');
  await fill('#pause-keep', '3'); await click('#pause-find'); await sleep(300);
  record('Keeping more than the pause is refused', (await text('#toast')).includes('lebih pendek'));
  await fill('#pause-keep', '0.4'); await click('#pause-find');
  await until(async () => (await rowsIn('#pause-list li')) > 0, 20000, 'pauses');
  await sleep(300);
  const rows = await b.execute(() => pauses.slices.map((p) => [p.start, p.end, p.kind, p.on]));
  const quiet = rows.filter((r) => r[2] === 'pause');
  record('Three pauses chosen, the applause only named', quiet.length === 3 && quiet.every((r) => r[3]) && rows.some((r) => r[2] === 'sound' && !r[3]) && (await text('#pause-list')).includes('tepuk tangan'), JSON.stringify(rows));
  record('Nothing is cut yet', (await state()).duration_frames === st.duration_frames);
  await shots('1-potong');
  await b.execute(() => document.querySelector('#pause-list li input').focus());
  await b.keys(' '); await sleep(200);
  record('A row is unticked by keyboard', (await b.execute(() => pauses.slices[0].on)) === false, await text('#pause-sum'));
  await b.keys(' '); await sleep(200);
  await click('#pause-list li .link'); await sleep(300);
  record('A row jumps to just before the pause', (await b.execute(() => playhead)) === rows[0][0] - 25);
  await click('#pause-cut'); await sleep(600);
  const gone = quiet.reduce((n, r) => n + r[1] - r[0], 0);
  let now = await state();
  record('Speech is cut, music plays on in one piece', tr(now, 'A1').clips.length === 4 && tr(now, 'A3').clips.length === 1 && now.duration_frames === st.duration_frames - gone, `${st.duration_frames} -> ${now.duration_frames}`);
  record('Picture stays with its sound', tr(now, 'V1').clips.every((c, i) => c.start === tr(now, 'A1').clips[i].start && c.frames === tr(now, 'A1').clips[i].frames));
  await undo();
  record('One undo brings everything back', (await state()).duration_frames === st.duration_frames);
  await click('#pause-find'); await until(async () => (await rowsIn('#pause-list li')) > 0, 20000, 'pauses again');
  await click('#pause-split'); await sleep(500);
  now = await state();
  record('Splitting removes nothing', tr(now, 'A1').clips.length === 7 && now.duration_frames === st.duration_frames && tr(now, 'A3').clips.length === 1, await text('#toast'));
  await undo();
  await click('#pause-find'); await until(async () => (await rowsIn('#pause-list li')) > 0, 20000, 'pauses last');
  await click('#pause-cut'); await sleep(500);

  // ---------- mixing ----------
  await go('mix');
  const before = await state();
  await choose('#loud-target', '-16');
  await click('#mix-auto');
  await until(async () => (await rowsIn('#mix-report li')) > 0, 60000, 'mix');
  await sleep(300);
  now = await state();
  const heard = now.loudness.result;
  record('The mix reaches the target without clipping', Math.abs(heard.integrated + 16) < 0.5 && heard.true_peak <= -0.9, `${heard.integrated.toFixed(2)} LUFS, ${heard.true_peak.toFixed(2)} dBTP`);
  const g = tr(now, 'A1').clips.map((c) => c.gain_db);
  record('The soft speaker is raised', g[1] > g[0] + 5, JSON.stringify(g));
  const m = tr(now, 'A3');
  record('Music sits lower and drops under speech, not processed', m.gain_db < 0 && m.fx.duck_db > 0 && !m.fx.compressor && !m.fx.low_cut);
  record('The report names both tracks', (await rowsIn('#mix-report li')) === 2 && (await text('#mix-report')).includes('turun 12 dB'), `${(await text('#mix-report')).replace(/\n/g, ' ')} | ${await text('#loud-note')}`);
  await b.saveScreenshot(path.join(OUT, '2-mix-atas.png'));
  await b.execute(() => document.querySelector('#mix-auto').scrollIntoView()); await sleep(200);
  await shots('2-mix');
  await choose('#mix-report li:nth-child(2) select', 'off');
  await click('#mix-auto');
  await until(async () => (await text('#mix-report')).includes('Tidak diubah'), 60000, 'mix again');
  record('A track can be left alone', tr(await state(), 'A3').gain_db === m.gain_db);
  await undo(); await undo();
  now = await state();
  record('Undo brings the old mix back', tr(now, 'A3').gain_db === tr(before, 'A3').gain_db && tr(now, 'A1').clips.every((c, i) => c.gain_db === tr(before, 'A1').clips[i].gain_db) && now.master.gain_db === before.master.gain_db);
  await b.execute(() => invoke('ripple_delete', { inFrame: 0, outFrame: S.duration_frames })); await sleep(400);
  await go('edit'); await seekTo(0);
  await b.execute(() => { target.audio = S.tracks.find((t) => t.name.startsWith('A1')).id; });
  await click('.bin-item[title="Musik latar"]'); await click('#overwrite-btn'); await sleep(500);
  await go('story'); await click('#pause-find');
  await until(async () => (await rowsIn('#pause-list li')) > 0, 20000, 'music only');
  record('Music alone on the dialog track: no cut is chosen', (await text('#pause-sum')).includes('Tidak terdengar ucapan') && (await rowsIn('#pause-list input:checked')) === 0, await text('#pause-sum'));
  const errs = await errors();
  record('No script errors', !errs.length, JSON.stringify(errs));
} catch (e) {
  record('Script ran to the end', false, e.message);
  await b.saveScreenshot(path.join(OUT, 'gagal.png')).catch(() => {});
  console.log(JSON.stringify(await errors().catch(() => [])), await text('#toast').catch(() => ''));
} finally {
  await b.deleteSession().catch(() => {});
}
console.log(`${count - failures}/${count} passed, pictures in ${OUT}`);
process.exit(failures ? 1 : 0);
