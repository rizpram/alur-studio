// Automated click-through of vertical editing: a 9:16 version beside the 16:9
// original, framing per clip, safe areas, phone footage, export. Same needs as
// clickthrough.mjs, without FIXTURE. Every run writes to a new folder.
import { remote } from 'webdriverio';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const APP = path.resolve(process.env.APP || '../../target/debug/alur-app');
const BASE = path.resolve(process.env.OUT) + '-vertical';
const PORT = +(process.env.PORT || 4444);
fs.mkdirSync(BASE, { recursive: true });
const OUT = fs.mkdtempSync(path.join(BASE, 'run-'));
const done = path.join(OUT, 'hasil');
fs.mkdirSync(done);
const ffmpeg = (...a) => execFileSync('ffmpeg', ['-y', '-v', 'error', ...a]);
// Wide: red, green and blue side by side, so the colour tells which part is
// shown. Phone: stored lying down with a note to turn it, yellow at the top.
const wide = path.join(OUT, 'Kamera.mp4'), phone = path.join(OUT, 'HP.mp4'), stored = path.join(OUT, 'simpan.mp4');
const x264 = ['-c:v', 'libx264', '-preset', 'veryfast', '-pix_fmt', 'yuv420p'];
ffmpeg('-f', 'lavfi', '-i', 'color=0x20a040:s=1280x720:r=25:d=6,drawbox=x=0:y=0:w=426:h=720:color=0xc03030:t=fill,drawbox=x=854:y=0:w=426:h=720:color=0x3040c0:t=fill',
  '-f', 'lavfi', '-i', 'sine=440:d=6', ...x264, '-c:a', 'aac', wide);
ffmpeg('-f', 'lavfi', '-i', 'color=0x208080:s=720x1280:r=25:d=4,drawbox=x=0:y=0:w=720:h=400:color=0xd0c020:t=fill', '-vf', 'transpose=2', ...x264, stored);
ffmpeg('-display_rotation', '-90', '-i', stored, '-c', 'copy', phone);
const subs = path.join(OUT, 'subtitle.srt');
fs.writeFileSync(subs, '1\n00:00:01,000 --> 00:00:03,000\nPelabuhan pagi hari sebelum kapal berangkat\n');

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
let b = await session();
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

const picture = () => until(() => b.execute(() => !inflight && pending === null && !draftBusy), 10000, 'picture');
// average colour of a part of the program picture, in shares of the frame
const colour = async (x, y, w = 0.1, h = 0.05) => {
  await picture();
  return b.execute((q) => {
    const c = document.getElementById('screen'), d = c.getContext('2d').getImageData(q[0] * c.width, q[1] * c.height, q[2] * c.width, q[3] * c.height).data, s = [0, 0, 0];
    for (let i = 0; i < d.length; i += 4) for (let k = 0; k < 3; k += 1) s[k] += d[i + k] * 4 / d.length;
    return s.map(Math.round);
  }, [x, y, w, h]);
};
const near = (a, c, t = 24) => a.every((v, i) => Math.abs(v - c[i]) < t);
const RED = [192, 48, 48], GREEN = [32, 160, 64], BLUE = [48, 64, 192], YELLOW = [208, 192, 32], TEAL = [32, 128, 128];
const canvas = () => b.execute(() => { const c = document.getElementById('screen'); return [c.width, c.height]; });
const start = async () => {
  await until(() => shown('#start'), 20000, 'start');
  await b.setWindowSize(1440, 900);
  await b.execute(() => { window.__errs = []; window.addEventListener('error', (e) => window.__errs.push(e.message)); window.addEventListener('unhandledrejection', (e) => window.__errs.push(String(e.reason))); });
};
const bring = async (file, at) => {
  const n = (await state()).assets.length;
  await next([file]); await click('#import-btn');
  await until(async () => (await state()).assets.length > n, 20000, 'import');
  await until(async () => (await state()).assets.every((a) => a.proxy.state === 'completed'), 60000, 'proxy');
  await seekTo(at);
  await b.execute((name) => { selectedAsset = S.assets.find((a) => a.name.startsWith(name)).id; renderBin(); }, path.parse(file).name);
  await click('#insert-btn'); await sleep(500);
};
const videoClips = (st) => st.tracks.filter((t) => t.kind === 'video').flatMap((t) => t.clips);
const range = async (s, v) => { await b.execute((q, x) => { const e = document.querySelector(q); e.value = String(x); e.dispatchEvent(new Event('input')); e.dispatchEvent(new Event('change')); }, s, v); await sleep(500); };

try {
  await start();
  await fill('#new-name', 'Pelabuhan'); await next(OUT); await click('#new-form button');
  await until(() => shown('#app'), 10000, 'app');
  await bring(wide, 0);
  await seekTo(10);
  const before = await state();
  record('A project starts in 16:9 unless told otherwise', before.size.join() === '1920,1080' && before.sequences.length === 1 && !(await shown('#seq-pick')) && !(await shown('#safe-pick')));

  // ---------- a vertical version beside the original ----------
  await b.execute(() => select(null)); await sleep(300);
  await choose('#shape-ratio', '9:16'); await sleep(200);
  record('A new shape proposes to fill the frame', (await b.execute(() => document.getElementById('shape-fit').value)) === 'fill');
  await click('#shape-copy'); await sleep(800);
  let st = await state();
  record('The 9:16 version opens, both are listed', st.size.join() === '1080,1920' && st.sequences.length === 2 && st.fit === 'fill' && await shown('#seq-pick'), JSON.stringify(st.sequences.map((q) => [q.name, q.size])));
  await picture();
  record('The preview is upright', (await canvas()).join() === '720,1280' || (await canvas())[1] > (await canvas())[0], (await canvas()).join('x'));
  let c = [await colour(0.05, 0.05), await colour(0.45, 0.5), await colour(0.85, 0.9)];
  record('The middle of the wide picture fills the frame', c.every((v) => near(v, GREEN)), JSON.stringify(c));

  // ---------- framing per clip ----------
  await b.execute(() => select(S.tracks.find((t) => t.kind === 'video' && t.clips.length).clips[0].id)); await sleep(300);
  record('Framing controls show for a clip of another shape', await shown('#fr-fit') && await shown('#fr-pos'));
  await range('#fr-pos', 0);
  const left = await colour(0.45, 0.5);
  await range('#fr-pos', 100);
  const right = await colour(0.45, 0.5);
  record('The slider shows the left end and the right end', near(left, RED) && near(right, BLUE), JSON.stringify([left, right]));
  await undo(); await undo();
  record('Undo puts the framing back', near(await colour(0.45, 0.5), GREEN) && videoClips(await state())[0].framing === null);
  await choose('#fr-fit', 'blur'); await sleep(500);
  c = [await colour(0.45, 0.5), await colour(0.02, 0.5), await colour(0.02, 0.05), await colour(0.45, 0.05)];
  record('Whole picture over a blurred copy, no black bars', near(c[0], GREEN) && near(c[1], RED) && Math.max(...c[2]) > 40 && Math.max(...c[3]) > 40, JSON.stringify(c));
  await b.execute(() => document.querySelector('#frame-block').scrollIntoView());
  await shots('1-latar-kabur');
  await undo();

  // ---------- phone footage ----------
  await bring(phone, 150);
  await seekTo(170);
  c = [await colour(0.45, 0.05), await colour(0.45, 0.9)];
  record('Phone footage stands upright and fills the frame', near(c[0], YELLOW) && near(c[1], TEAL), JSON.stringify(c));
  await b.execute(() => select(S.tracks.find((t) => t.kind === 'video' && t.clips.length > 1).clips[1].id)); await sleep(300);
  record('A clip already in the shape needs no framing controls', !(await shown('#frame-block')));

  // ---------- picking media while a proxy is being made ----------
  await click('.bin-item[title="HP"]');
  const row = await b.$('.bin-item[title="Kamera"]'), spot = b.action('pointer');
  await spot.move({ origin: row }).down().perform(true);
  const told = await b.execute(() => { const s = structuredClone(S); s.assets.forEach((a) => { a.proxy = { state: 'running', progress: 0.42 }; }); apply(s); return document.querySelector('.bin-item[title="Kamera"] .bin-status').textContent; });
  await b.action('pointer').move({ origin: await b.$('.bin-item[title="Kamera"]') }).up().perform(); await sleep(300);
  record('A click on media counts while proxies report progress', told === 'Proxy 42%' && await b.execute(() => assetById(selectedAsset).name === 'Kamera'), told);
  await b.execute(async () => { apply(await invoke('get_state')); });

  // ---------- text and safe areas ----------
  await next(subs); await click('#subs-btn'); await sleep(600);
  await b.execute(() => select(null)); await seekTo(40);
  await choose('#safe-pick', 'all'); await sleep(300);
  const box = await b.execute(() => { const o = document.getElementById('safe-overlay').getBoundingClientRect(), s = document.querySelector('.screen').getBoundingClientRect(); return { w: o.width, h: o.height, inside: o.left >= s.left - 1 && o.right <= s.right + 1 && o.top >= s.top - 1 && o.bottom <= s.bottom + 1, d: document.getElementById('safe-line').getAttribute('d') }; });
  record('Safe area lies exactly over the 9:16 picture', box.inside && Math.abs(box.w / box.h - 9 / 16) < 0.01, JSON.stringify(box));
  // every pixel the subtitle changes, against the same frame without it
  const pixels = () => b.execute(() => { const c = document.getElementById('screen'), d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data, out = []; for (let i = 0; i < d.length; i += 4) out.push(d[i] + d[i + 1] + d[i + 2]); return [c.width, out]; });
  await picture(); const [w, on] = await pixels();
  await seekTo(10); await picture(); const [, off] = await pixels();
  const at = on.map((v, i) => (Math.abs(v - off[i]) > 30 ? i : -1)).filter((i) => i >= 0);
  const xs = at.map((i) => (i % w) / w), ys = at.map((i) => Math.floor(i / w) / (on.length / w));
  const ends = [xs, ys].flatMap((v) => [v.reduce((p, q) => Math.min(p, q), 1), v.reduce((p, q) => Math.max(p, q), 0)]);
  record('The subtitle is inside the area every app leaves clear', at.length > 500 && ends[0] >= 192 / 1080 - 0.01 && ends[1] <= 1 - 192 / 1080 + 0.01 && ends[2] > 0.15 && ends[3] <= 0.655, ends.map((v) => v.toFixed(3)).join());
  await seekTo(40);
  await shots('2-area-aman');
  await choose('#safe-pick', 'tiktok'); await sleep(300);
  await b.saveScreenshot(path.join(OUT, '3-tiktok.png'));

  // ---------- the original ----------
  const [first, second] = [before.sequence_id, st.sequence_id];
  await choose('#seq-pick', first); await sleep(700);
  st = await state();
  record('The original is untouched', st.size.join() === '1920,1080' && JSON.stringify(st.tracks.map((t) => t.clips)) === JSON.stringify(before.tracks.map((t) => t.clips)) && st.subtitles.length === 0 && !(await shown('#safe-overlay')));
  await picture();
  record('Its preview is wide again', (await canvas())[0] > (await canvas())[1] && near(await colour(0.02, 0.5), RED), (await canvas()).join('x'));
  await b.execute(() => select(null)); await choose('#shape-ratio', '1:1'); await click('#shape-copy'); await sleep(600);
  const three = (await state()).sequences.length;
  await undo();
  record('Undo takes a new version away again', three === 3 && (await state()).sequences.length === 2);
  await choose('#seq-pick', second); await sleep(700);

  // ---------- export ----------
  await go('deliver');
  await until(async () => (await b.$('#ver-list li')).isExisting(), 5000, 'versions');
  const chosen = await b.execute(() => versions.filter((v) => v.on).map((v) => v.id).join());
  record('Deliver starts with the version in this shape', chosen === 'reels', chosen);
  await shots('4-deliver');
  await next(done); await click('#set-folder'); await sleep(600);
  await until(async () => (await b.$('#queue-btn')).isEnabled(), 15000, 'queue');
  await click('#queue-btn');
  await until(async () => { const e = (await state()).exports; return e.length === 1 && !['queued', 'running'].includes(e[0].state); }, 180000, 'export');
  const job = (await state()).exports[0];
  record('The export finishes', job.state === 'done', JSON.stringify([job.state, job.error]));
  await b.execute(() => call('set_preview_original', { original: true })); await sleep(400);
  const apart = [];
  for (const f of [40, 100, 170]) {
    await seekTo(f); await picture();
    // the program picture and the file, both as 36x64 averages
    const seen = await b.execute(() => { const c = document.getElementById('screen'), s = document.createElement('canvas'); s.width = 36; s.height = 64; const x = s.getContext('2d'), d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data, out = [], bw = c.width / 36, bh = c.height / 64; for (let j = 0; j < 64; j += 1) for (let i = 0; i < 36; i += 1) for (let k = 0; k < 3; k += 1) { let t = 0; for (let y = 0; y < bh; y += 1) for (let q = 0; q < bw; q += 1) t += d[((j * bh + y) * c.width + i * bw + q) * 4 + k]; out.push(t / bw / bh); } return out; });
    const file = execFileSync('ffmpeg', ['-v', 'error', '-i', job.path, '-vf', `select=eq(n\\,${f}),scale=36:64:flags=area:in_color_matrix=bt709,format=rgb24`, '-frames:v', '1', '-f', 'rawvideo', '-']);
    const d = seen.map((v, i) => Math.abs(v - file[i])).sort((p, q) => p - q);
    apart.push([Math.round(d.reduce((p, q) => p + q, 0) / d.length * 10) / 10, Math.round(d[Math.floor(d.length * 0.99)])]);
  }
  record('Preview and file show the same picture', apart.every(([mean, most]) => mean < 4 && most < 24), `mean and 99 % difference of 255: ${JSON.stringify(apart)}`);
  record('No script errors', !(await errors()).length, JSON.stringify(await errors()));

  // ---------- close, open again ----------
  await go('edit'); await seekTo(40); await sleep(1500);
  const file = (await state()).path;
  await b.deleteSession(); await sleep(1000);
  b = await session();
  await start(); await next(file); await click('#open-btn');
  await until(() => shown('#app'), 10000, 'app'); await sleep(1500);
  st = await state();
  record('The project opens on the vertical version with its guide', st.sequence_id === second && st.sequences.length === 2 && (await b.execute(() => document.getElementById('safe-pick').value)) === 'tiktok');
  await b.deleteSession(); await sleep(1000);

  // ---------- a project that is vertical from the start ----------
  b = await session();
  await start();
  await choose('#new-shape', '9:16'); await sleep(400);
  await b.saveScreenshot(path.join(OUT, '5-proyek-baru.png'));
  await fill('#new-name', 'Reels harian'); await next(OUT); await click('#new-form button');
  await until(() => shown('#app'), 10000, 'app');
  await bring(wide, 0); await seekTo(10);
  st = await state();
  record('A new 9:16 project fills the frame by itself', st.size.join() === '1080,1920' && near(await colour(0.05, 0.05), GREEN), JSON.stringify(st.size));
  record('No script errors in it', !(await errors()).length, JSON.stringify(await errors()));
} catch (e) {
  record('Run finished', false, String(e && e.stack || e));
  await b.saveScreenshot(path.join(OUT, 'gagal.png')).catch(() => {});
} finally {
  await b.deleteSession().catch(() => {});
}
console.log(`${count - failures} of ${count} steps passed. Pictures: ${OUT}`);
process.exit(failures ? 1 : 0);
