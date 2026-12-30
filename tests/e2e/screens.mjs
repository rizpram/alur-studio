// Automated click-through of Story, Multicam, Color, Mix and Deliver.
// Same needs as clickthrough.mjs, plus ffprobe to check the exported files.
import { remote } from 'webdriverio';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const APP = path.resolve(process.env.APP || '../../target/debug/alur-app');
const FIX = path.resolve(process.env.FIXTURE);
const OUT = path.resolve(process.env.OUT) + '-screens';
const PORT = +(process.env.PORT || 4444);
fs.rmSync(OUT, { recursive: true, force: true });
const media = path.join(OUT, 'media'), done = path.join(OUT, 'hasil');
fs.mkdirSync(media, { recursive: true }); fs.mkdirSync(done);
for (const f of ['camA.mp4', 'camB.mp4', 'recorder_master.wav']) fs.symlinkSync(path.join(FIX, f), path.join(media, f));
const put = (name, text) => { const p = path.join(OUT, name); fs.writeFileSync(p, text); return p; };
const script = put('naskah.md', '# Pembuka (5 detik)\nSalam dan topik\n# Cerita utama (6 detik)\n# Penutup\n');
const srt = put('recorder.srt', '1\n00:00:02,000 --> 00:00:05,000\nSelamat pagi dari pelabuhan\n\n2\n00:00:10,000 --> 00:00:14,000\nNelayan berangkat sebelum subuh\n\n3\n00:00:20,000 --> 00:00:23,000\nHarga ikan turun lagi\n');
const subs = put('subtitle.srt', '1\n00:00:01,000 --> 00:00:03,000\nPelabuhan pagi hari\n');
const overlayFile = path.join(OUT, 'lapisan.mov');
execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'color=black@0:s=1280x720:r=25:d=2,format=rgba,drawbox=x=480:y=260:w=320:h=200:color=red@1:t=fill:replace=1', '-c:v', 'prores_ks', '-profile:v', '4444', '-pix_fmt', 'yuva444p10le', overlayFile]);
let cube = 'LUT_3D_SIZE 2\n';
for (let i = 0; i < 8; i += 1) cube += `${1 - (i & 1)} ${1 - ((i >> 1) & 1)} ${1 - ((i >> 2) & 1)}\n`;
const lut = put('Balik.cube', cube);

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
const click = async (s) => (await b.$(s)).click();
// as a person does it: go to the field, select what is there, type over it
const fill = async (s, v) => { await (await b.$(s)).scrollIntoView(); await click(s); await b.execute((x) => document.querySelector(x).select(), s); for (const c of String(v)) await b.keys(c); };
const shown = (s) => b.execute((x) => { const e = document.querySelector(x); return !!e && !e.closest('[hidden]') && e.getClientRects().length > 0; }, s);
const next = (p) => b.execute((v) => { window.__ALUR_TEST_PICK = v; }, p);
const go = async (ws) => { await click(`.screen-tab[data-ws="${ws}"]`); await sleep(400); };
const seekTo = async (f) => { await b.execute((x) => { stop(); seek(x); document.getElementById('tl').focus(); }, f); await sleep(300); };
const slide = async (sel, v) => { await b.execute((s, x) => { const e = document.querySelector(s); e.value = String(x); e.dispatchEvent(new Event('input')); e.dispatchEvent(new Event('change')); }, sel, v); await sleep(400); };
// the program picture is only read once the frame that was asked for is on it
const mean = async (sel) => { if (sel === '#screen') await until(() => b.execute(() => !inflight && pending === null && !draftBusy), 10000, 'picture'); return meanNow(sel); };
const meanNow = (sel) => b.execute((s) => { const c = document.querySelector(s), d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let r = 0, g = 0, l = 0; for (let i = 0; i < d.length; i += 40) { r += d[i]; g += d[i + 1]; l += d[i + 2]; } const n = d.length / 40; return [r / n, g / n, l / n].map(Math.round); }, sel);
const tr = (st, n) => st.tracks.find((t) => t.name.startsWith(n + ' '));
const overflow = () => b.execute(() => [...document.querySelectorAll('.topbar, .app > section, .app > aside, .status, .transport, .tl-toolbar, .panel-head, .grade > div, .ch, .wheels, .basic')].filter((e) => !e.closest('[hidden]') && e.getClientRects().length && (e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().bottom > innerHeight + 1 || (e.matches('.app > section') && e.clientHeight < 90)) && !e.matches('.mixer')).map((e) => e.className || e.tagName));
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
  await fill('#new-name', 'Pelabuhan'); await next(OUT); await click('#new-form button');
  await until(() => shown('#app'), 10000, 'app');
  // every screen has something to say before there is any media
  for (const [ws, sel] of [['story', '#rd-empty'], ['multicam', '#group-empty'], ['color', '#grade-none'], ['mix', '#loud-note'], ['deliver', '#queue-why']]) {
    await go(ws);
    record(`${ws} without media explains the next step`, (await shown(sel)) && (await text(sel)).length > 10, await text(sel));
  }
  await go('edit');
  await next(['camA.mp4', 'camB.mp4', 'recorder_master.wav'].map((f) => path.join(media, f)));
  await click('#import-btn');
  await until(async () => (await state()).assets.length === 3, 20000, 'import');
  await b.execute((s) => { window.__TAURI__.core.invoke(s); }, 'get_state');

  // bin: folder, favourite, filter
  await click('.bin-item[title="camB"]');
  await click('#fav-btn'); await sleep(300);
  await fill('#bin-name', 'Hari 1'); await b.keys('Tab'); await sleep(400);
  await b.execute(() => { const e = document.getElementById('bin-filter'); e.value = 'fav'; e.dispatchEvent(new Event('change')); });
  let a = (await state()).assets.find((x) => x.name === 'camB');
  record('Bin: favourite and folder saved, filter shows only favourites', a.favorite && a.bin === 'Hari 1' && (await b.$$('.bin-item')).length === 1, `${a.bin}`);
  await b.execute(() => { const e = document.getElementById('bin-filter'); e.value = 'all'; e.dispatchEvent(new Event('change')); });

  // ---------- Story ----------
  await b.keys(['Control', '1']); await sleep(400);
  record('Ctrl+1 opens Story', await shown('.rundown'));
  await next(script); await click('#rd-import'); await sleep(500);
  let st = await state();
  record('Script import: three parts, targets in seconds', st.rundown.map((r) => `${r.title} ${r.target_s}`).join() === 'Pembuka 5,Cerita utama 6,Penutup null', (await text('#rd-note')));
  await click('#find-toggle');
  await b.execute(() => { const e = document.getElementById('tr-asset'); e.value = S.assets.find((x) => x.name === 'recorder_master').id; });
  await next(srt); await click('#tr-import');
  await until(async () => (await b.$$('#quote-list .quote')).length === 3, 5000, 'transcript');
  await fill('#find-text', 'nelayan'); await sleep(300);
  record('Transcript search finds the spoken word', (await b.$$('#quote-list .quote')).length === 1 && (await text('#quote-list')).includes('Nelayan berangkat'));
  await fill('#find-text', 'selamat'); await sleep(200);
  await click('#quote-list .quote .acts button'); await sleep(500);
  await fill('#find-text', 'nelayan');
  await b.execute(() => { const e = document.getElementById('find-section'); e.value = e.options[1].value; });
  await click('#quote-list .quote .acts button'); await sleep(500);
  st = await state();
  record('Quotes land in their sections, back to back', st.story.length === 2 && st.story[0].start === 0 && st.story[1].start === 75 && st.duration_frames === 175, JSON.stringify([st.story.map((x) => x.start), st.duration_frames]));
  await click('#find-toggle'); await sleep(300);
  const q = await text('#quote-list');
  record('Arrangement reads as text, the empty part is named', q.includes('Selamat pagi') && q.includes('Belum ada rekaman untuk bagian ini'));
  await next(done); await click('#rd-gaps'); await sleep(400);
  const gaps = fs.readdirSync(done);
  record('Missing footage list saved', gaps.length === 1 && fs.readFileSync(path.join(done, gaps[0]), 'utf8').includes('Penutup'), gaps[0]);
  await click('#rd-list li:nth-child(3) button'); await fill('#rd-target', '8'); await click('#rd-form button[type=submit]'); await sleep(400);
  record('Part target edited', (await state()).rundown[2].target_s === 8);
  await click('#rd-close');
  await shots('1-story');

  // ---------- Multicam ----------
  await b.execute(() => invoke('ripple_delete', { inFrame: 0, outFrame: S.duration_frames })); await sleep(400);
  await go('multicam');
  record('Sync form lists both cameras', (await b.$$('#group-cams input')).length === 2, await text('#group-cams'));
  await click('#group-go');
  await until(async () => (await state()).sync_groups.length === 1, 60000, 'sync');
  st = await state();
  record('Both cameras matched by sound, none needs review', st.sync_groups[0].members.filter((m) => m.asset !== st.sync_groups[0].master).every((m) => !m.review && m.checks.every((c) => Math.abs(c) < 1)), JSON.stringify(st.sync_groups[0].members.map((m) => [m.offset, m.checks])));
  await sleep(300);
  await click('#mc-place'); await sleep(800);
  st = await state();
  record('Multicam clip and master sound placed', tr(st, 'V1').clips.some((c) => c.multicam) && tr(st, 'A1').clips.length === 1, `${st.duration_frames} frames`);
  const camOf = (s, f) => { const c = tr(s, 'V1').clips.find((x) => f >= x.start && f < x.start + x.frames); return c && c.name; };
  await seekTo(250);
  const first = camOf(await state(), 250), other = first === 'camA' ? 'camB' : 'camA';
  await b.keys(other === 'camA' ? '1' : '2'); await sleep(700);
  st = await state();
  record('Number key switches the camera from the playhead on', camOf(st, 249) === first && camOf(st, 250) === other && tr(st, 'A1').clips.every((c) => c.name === 'recorder_master'), `${camOf(st, 249)} -> ${camOf(st, 250)}`);
  await seekTo(300); await b.keys(' '); await sleep(1500);
  await b.keys(first === 'camA' ? '1' : '2'); await sleep(900); await b.keys(' '); await sleep(300);
  st = await state();
  const cut3 = tr(st, 'V1').clips.filter((c) => c.multicam).length;
  record('Switching works while playing', cut3 === 3 && (await b.execute(() => playhead)) > 320, `${cut3} parts`);
  const shades = await b.execute(() => [...document.querySelectorAll('.cam canvas')].map((c) => { const d = c.getContext('2d').getImageData(0, 0, 480, 270).data; return d.some((v, i) => i % 4 !== 3 && v > 60); }));
  record('Both camera pictures are live', shades.length === 2 && shades.every(Boolean));
  record('The current camera is marked', (await text('.cam.current')).includes('dipakai'), await text('.cam.current'));
  await shots('2-multicam');

  await go('story');
  const len = st.duration_frames;
  await click('#pause-find');
  await until(async () => (await b.$$('#pause-list li')).length > 0, 20000, 'pauses');
  const found = (await b.$$('#pause-list li')).length;
  // the fixture's made-up voice: no chosen cut may touch it
  const fps = await b.execute(() => fpsNum()), said = JSON.parse(fs.readFileSync(path.join(FIX, 'fixture.json'), 'utf8')).speech;
  const chosen = await b.execute(() => pauses.slices.filter((p) => p.on).map((p) => [p.start, p.end]));
  const heard = chosen.filter(([from, to]) => tr(st, 'A1').clips.some((c) => {
    const at = (f) => (Math.min(Math.max(f, c.start), c.start + c.frames) - c.start + c.source_in) / fps;
    return at(to) > at(from) && said.some((x) => at(to) > x.start_s && at(from) < x.end_s);
  }));
  record('Chosen cuts touch no speech', chosen.length > 1 && !heard.length, JSON.stringify([chosen, heard]));
  await click('#pause-list li input'); await sleep(200);
  await click('#pause-cut'); await sleep(800);
  st = await state();
  record('Long pauses found, chosen ones cut on all tracks', found > 1 && st.duration_frames < len, `${found} found, ${len} -> ${st.duration_frames} frames`);
  await b.execute(() => document.getElementById('tl').focus());
  await b.keys(['Control', 'z']); await sleep(400);
  record('One undo brings every pause back', (await state()).duration_frames === len);

  // ---------- Color ----------
  await go('color');
  await seekTo(100);
  const plain = await mean('#screen');
  await slide('#g-exposure', 1); await sleep(400);
  const bright = await mean('#screen');
  record('Exposure +1 brightens the program picture', bright[1] > plain[1] + 15, `${plain} -> ${bright}`);
  await b.execute(() => { const c = document.querySelector('#wheels canvas'); c.focus(); });
  for (let i = 0; i < 4; i += 1) await b.keys(['Shift', 'ArrowRight']);
  await sleep(500);
  const g1 = await b.execute(() => findClip(gradeClip).grade);
  record('Wheel moves by keyboard towards red', g1 && g1.shadows[0] > 0.15 && g1.shadows[2] < 0, JSON.stringify(g1.shadows));
  await click('#compare-btn'); await sleep(500);
  record('Compare shows before and after', (await shown('#compare')));
  await b.saveScreenshot(path.join(OUT, '3-color-banding.png'));
  await click('#compare-btn');
  await next(lut); await click('#lut-import'); await sleep(500);
  const before = await mean('#screen');
  await click('#lut-list button'); await sleep(600);
  const flipped = await mean('#screen');
  record('LUT applied to the clip', before.some((v, i) => Math.abs(v - flipped[i]) > 15), `${before} -> ${flipped}`);
  await click('#lut-list button'); await sleep(400);
  await click('#copy-all'); await sleep(500);
  st = await state();
  record('Grade copied to every clip', st.tracks.filter((t) => t.kind === 'video').every((t) => t.clips.every((c) => c.grade && c.grade.exposure === 1)), await text('#toast'));
  const scope = await b.execute(() => { const c = document.getElementById('parade'), d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] > 80 || d[i + 1] > 80 || d[i + 2] > 80) n += 1; return n; });
  record('RGB parade is drawn from the picture', scope > 500, `${scope} points`);
  await shots('3-color');
  await b.keys(['Control', 'z']); await sleep(300);
  await click('#grade-reset'); await sleep(400);
  record('Reset clears the grade', (await b.execute(() => findClip(gradeClip).grade)) === null);

  // ---------- Mix ----------
  await go('mix');
  await b.execute(() => document.querySelector('#strips .fader').focus());
  for (let i = 0; i < 6; i += 1) await b.keys('ArrowDown');
  await sleep(500);
  record('Fader by keyboard: -3 dB on the first track', tr(await state(), 'A1').gain_db === -3, await text('#strips .ch-foot output'));
  await click('#fx-body .fx-block:nth-child(3) input'); await sleep(900);
  const fx = tr(await state(), 'A1').fx, named = await b.execute(() => document.querySelector('#strips .ch-fx').textContent);
  record('Compressor added, named on the strip', !!fx.compressor && named.includes('Compressor'), named);
  await click('#fx-bypass'); await sleep(300);
  record('Effects can be bypassed', tr(await state(), 'A1').fx.bypass);
  await click('#fx-bypass'); await sleep(300);
  await seekTo(100); await b.keys(' '); await sleep(1500);
  const lv = await b.execute(() => { const m = meterCh.get('master'); return m ? m.hold : null; });
  await b.keys(' '); await sleep(200);
  record('Stereo meters move with the sound', lv && lv.every((x) => x > -60 && x < 1), JSON.stringify(lv));
  await seekTo(0); await b.keys('i'); await seekTo(500); await b.keys('o');
  await click('#loud-btn');
  await until(async () => !!(await state()).loudness, 30000, 'loudness');
  await sleep(300);
  record('Loudness measured on the mix', (await text('#loud-facts')).includes('LUFS'), `${(await text('#loud-facts')).replace(/\n/g, ' ')} | ${await text('#loud-note')}`);
  await shots('4-mix');

  // ---------- subtitles, markers, fades (Edit) ----------
  await go('edit');
  await next(subs); await click('#subs-btn'); await sleep(500);
  record('Subtitle file imported', (await state()).subtitles.length === 1, await text('#toast'));
  await seekTo(50); await b.keys(['Shift', 'm']); await sleep(300); await seekTo(0); await b.keys('PageDown'); await sleep(300);
  record('Shift+M sets a marker, Page Down jumps to it', (await state()).markers.length === 1 && (await b.execute(() => playhead)) === 50);
  await b.execute(() => select(S.tracks.find((t) => t.name.startsWith('A1')).clips[0].id));
  await fill('#fade-in', '1'); await b.keys('Tab'); await sleep(400);
  record('Fade in of one second', tr(await state(), 'A1').clips[0].fade_in === 25);
  await click('#copy-attr');
  await b.execute(() => select(S.tracks.find((t) => t.name.startsWith('A1')).clips[1].id));
  await click('#paste-attr'); await sleep(400);
  record('Copied settings pasted on another clip', tr(await state(), 'A1').clips[1].fade_in === 25);
  // position, opacity and dissolve of a picture
  const cut = tr(await state(), 'V1').clips[1];
  await b.execute((id) => select(id), cut.id);
  await seekTo(cut.start + 40);
  const fullPic = await mean('#screen');
  await fill('#pl-scale', '50'); await b.keys('Tab'); await sleep(600);
  const halfPic = await mean('#screen');
  record('Scale 50% shrinks the picture on the frame', tr(await state(), 'V1').clips[1].place.scale === 0.5 && halfPic[2] < fullPic[2] * 0.5, `${fullPic} -> ${halfPic}`);
  await b.saveScreenshot(path.join(OUT, '6-edit-posisi.png'));
  // crop, mask and keyframes on the same clip
  const spot = async () => tr(await state(), 'V1').clips[1];
  await click('#pl-reset'); await sleep(400); await seekTo(cut.start + 40);
  await fill('#pl-crop0', '50'); await b.keys('Tab'); await sleep(500);
  const cropped = await mean('#screen');
  record('Crop 50% from the left takes away half the picture', (await spot()).place.crop[0] === 0.5 && cropped[2] < fullPic[2] * 0.65, `${fullPic} -> ${cropped}`);
  await fill('#pl-crop0', '0'); await b.keys('Tab'); await sleep(300);
  await (await b.$('#pl-blend')).selectByAttribute('value', 'multiply'); await sleep(400);
  record('Multiply over nothing is black', (await spot()).place.blend === 'multiply' && (await mean('#screen')).every((x) => x < 3), String(await mean('#screen')));
  await (await b.$('#pl-blend')).selectByAttribute('value', 'normal'); await sleep(400);
  await (await b.$('#mask-shape')).selectByAttribute('value', 'ellipse'); await sleep(500);
  const masked = await mean('#screen');
  await click('#mk-invert'); await sleep(500);
  const inverted = await mean('#screen');
  // an ellipse of 60% by 60% covers 0.28 of the frame
  record('Ellipse mask and its inverse share the picture between them', Math.abs(masked[2] / fullPic[2] - 0.28) < 0.06 && Math.abs((masked[2] + inverted[2]) / fullPic[2] - 1) < 0.05, `${masked} + ${inverted} = ${fullPic}`);
  await click('#mk-invert'); await sleep(300);
  await b.saveScreenshot(path.join(OUT, '6-edit-mask.png'));
  await click('#pl-reset'); await sleep(400);
  // chroma key control, only on this picture clip
  await click('#chroma-on'); await sleep(400);
  const chromaKeyed = (await spot()).chroma;
  record('Chroma key turns on for this picture clip', !!chromaKeyed && tr(await state(), 'A1').clips.every((c) => !c.chroma), JSON.stringify(chromaKeyed));
  await fill('#chroma-similarity', '40'); await b.keys('Tab'); await sleep(400);
  record('Chroma similarity changes and is remembered', Math.abs((await spot()).chroma.similarity - 0.4) < 1e-6, String((await spot()).chroma.similarity));
  await click('#chroma-on'); await sleep(400);
  record('Chroma key can be removed again', (await spot()).chroma === null);
  await seekTo(cut.start); await click('#key-btn'); await sleep(400);
  await seekTo(cut.start + 40); await fill('#pl-scale', '50'); await b.keys('Tab'); await sleep(400);
  let keyed = await spot();
  record('Second value at another time makes a second keyframe', keyed.keys.length === 2 && keyed.keys[1].at === cut.start + 40 && keyed.keys[1].place.scale === 0.5, JSON.stringify(keyed.keys.map((k) => [k.at, k.place.scale])));
  await seekTo(cut.start + 20);
  const halfway = await (await b.$('#pl-scale')).getValue(), between = await mean('#screen');
  record('Half way the picture is at 75%', halfway === '75' && Math.abs(between[2] / fullPic[2] - 0.5625) < 0.06, `${halfway}%, ${between}`);
  await b.saveScreenshot(path.join(OUT, '6-edit-keyframe.png'));
  await click('#key-prev'); await sleep(300);
  const back = await b.execute(() => playhead);
  await click('#key-btn'); await sleep(400);
  keyed = await spot();
  record('Keyframe found with the arrow and removed', back === cut.start && keyed.keys.length === 1);
  await click('#pl-reset'); await sleep(500);
  record('Fills the frame again', tr(await state(), 'V1').clips[1].place === null && Math.abs((await mean('#screen'))[2] - fullPic[2]) < 12);
  await seekTo(cut.start - 1); const left = await mean('#screen');
  await fill('#blend', '2'); await b.keys('Tab'); await sleep(400);
  await seekTo(cut.start + 25);
  let mid = await mean('#screen');
  for (let i = 0; i < 20 && String(mid) === String(left); i += 1) { await sleep(150); mid = await mean('#screen'); } // two decoders open here
  record('Two-second dissolve: half way both cameras show', tr(await state(), 'V1').clips[1].dissolve === 50 && Math.abs(mid[2] - (left[2] + fullPic[2]) / 2) < 15, `${left} | ${mid} | ${fullPic}`);
  await b.saveScreenshot(path.join(OUT, '6-edit-lebur.png'));
  await b.execute(() => select(S.tracks.find((t) => t.name.startsWith('V1')).clips[0].id));
  record('First clip explains why it cannot dissolve', !(await (await b.$('#blend')).isEnabled()) && (await text('#blend-note')).includes('menempel'), await text('#blend-note'));
  await go('edit');
  // speed, backwards, still
  const linked = async () => { const q = await state(); return { v: tr(q, 'V1').clips, a: tr(q, 'A1').clips, n: q.duration_frames }; };
  const was = await linked(), slow = was.v[1];
  await b.execute((id) => select(id), slow.id);
  await fill('#speed', '50'); await b.keys('Tab'); await sleep(500);
  let now = await linked();
  record('Half speed doubles the clip and its sound, the rest moves along', now.v[1].frames === slow.frames * 2 && now.v[2].start === was.v[2].start + slow.frames && now.a[1].frames === slow.frames * 2 && now.n === was.n + slow.frames, `${slow.frames} -> ${now.v[1].frames}`);
  await click('#speed-back'); await sleep(500);
  now = await linked();
  record('Backwards keeps length and source part', now.v[1].speed === -0.5 && now.a[1].speed === -0.5 && now.v[1].frames === slow.frames * 2);
  await b.saveScreenshot(path.join(OUT, '6-edit-kecepatan.png'));
  await b.keys(['Control', 'z']); await b.keys(['Control', 'z']); await sleep(400);
  await seekTo(slow.start + 60);
  const live = await mean('#screen');
  await click('#freeze-btn'); await sleep(500);
  now = await linked();
  const still = now.v.find((x) => x.speed === 0);
  await seekTo(slow.start + 100);
  record('Still of two seconds goes in at the playhead', still && still.start === slow.start + 60 && still.frames === 50 && now.n === was.n + 50 && String(await mean('#screen')) === String(live), JSON.stringify(still && [still.start, still.frames]));
  await b.execute((id) => select(id), still.id);
  record('Still explains how to change its length', (await text('#speed-note')).includes('Gambar diam') && !(await (await b.$('#speed')).isEnabled()));
  await b.keys(['Control', 'z']); await sleep(400);
  record('One undo takes the still out', (await linked()).n === was.n);
  // text on the picture
  await seekTo(60); const bare = await mean('#screen');
  await b.keys('t'); await sleep(500);
  await fill('#text-body', 'Nelayan Pagi'); await b.keys('Tab'); await sleep(600);
  let words = (await state()).subtitles.find((t) => t.style === 'title');
  record('T adds a title, typed text shows on the picture', words.text === 'Nelayan Pagi' && words.start === 60 && words.end === 135 && JSON.stringify(await mean('#screen')) !== JSON.stringify(bare), JSON.stringify(words));
  await b.saveScreenshot(path.join(OUT, '6-edit-judul.png'));
  await (await b.$('#text-style')).selectByAttribute('value', 'lower_third'); await sleep(400);
  await seekTo(90); await click('#text-out'); await sleep(400);
  words = (await state()).subtitles.find((t) => t.style === 'lower_third');
  record('Style and end follow the controls', words && words.end === 90, JSON.stringify(words));
  await b.execute(() => document.getElementById('tl').focus()); await b.keys('Delete'); await sleep(400);
  record('Delete removes the text, the subtitle stays', (await state()).subtitles.length === 1);
  await b.keys(['Control', 'z']); await sleep(400);
  record('Undo brings it back', (await state()).subtitles.length === 2);
  // moving texts
  const picked = async (id, v) => { await b.execute((i, x) => { const e = document.getElementById(i); e.value = x; e.dispatchEvent(new Event('change')); }, id, v); await sleep(500); };
  const shot = async () => { await until(() => b.execute(() => !inflight && pending === null && !draftBusy), 10000, 'picture'); return b.execute(() => { const c = document.getElementById('screen'), d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let h = 0; for (let i = 0; i < d.length; i += 4) h = (h * 31 + d[i] + d[i + 1] * 3 + d[i + 2] * 7) >>> 0; return h; }); };
  const strapId = words.id;
  await b.execute((id) => { showTab('clip'); selectText(id); }, strapId);
  await picked('text-motion', 'slide');
  await seekTo(61); const early = await shot(); await seekTo(64); const later = await shot();
  record('Name slides in: the picture differs from frame to frame', (await state()).subtitles.find((t) => t.id === strapId).motion === 'slide' && early !== later);
  await picked('text-style', 'chart');
  words = (await state()).subtitles.find((t) => t.id === strapId);
  record('Changing to a chart gives rows to type over and lets them grow', words.style === 'chart' && words.motion === 'grow' && words.text.includes('Contoh A: 40'), JSON.stringify(words));
  await b.execute(() => { const e = document.getElementById('text-body'); e.value = 'Penonton\nJakarta: tiga'; e.dispatchEvent(new Event('change')); }); await sleep(400);
  record('A row without a number is refused with the line that needs one', (await text('#toast')).includes('Baris 2') && (await state()).subtitles.find((t) => t.id === strapId).text === words.text, await text('#toast'));
  await b.execute(() => { const e = document.getElementById('text-body'); e.value = 'Penonton per kota\nJakarta: 45%\nBandung: 30%\nSurabaya: 25%'; e.dispatchEvent(new Event('change')); }); await sleep(400);
  await picked('text-accent', '#5aa9e6'); await seekTo(80);
  await b.saveScreenshot(path.join(OUT, '6-edit-grafik.png'));
  await b.execute(() => { stop(); select(null); });
  // a section with a text at its start gets no second one on top of it
  const chartText = (await state()).subtitles.find((t) => t.id === strapId);
  await b.execute((t) => call('set_text', { ...t, start: 100, end: 160 }), chartText); await sleep(400);
  const beforeAuto = (await state()).subtitles;
  await click('#auto-btn'); await sleep(600);
  let autoTexts = (await state()).subtitles;
  record('Automatic motion: every text moves, sections get titles', autoTexts.every((t) => t.motion !== 'none') && autoTexts.length > beforeAuto.length, `${await text('#toast')} ${JSON.stringify(autoTexts.map((t) => [t.style, t.motion, t.text]))}`);
  await b.saveScreenshot(path.join(OUT, '6-edit-animasi-otomatis.png'));
  await b.execute(() => document.getElementById('tl').focus()); await b.keys(['Control', 'z']); await sleep(400);
  record('One undo takes all of it back', JSON.stringify((await state()).subtitles) === JSON.stringify(beforeAuto));
  await b.execute((id) => selectText(id), strapId); await b.execute(() => document.getElementById('tl').focus()); await b.keys('Delete'); await sleep(400);
  // transparent media, as Remotion and HyperFrames write it
  await next([overlayFile]); await click('#import-btn');
  await until(async () => (await state()).assets.some((a) => a.name === 'lapisan'), 10000, 'overlay');
  const layer = (await state()).assets.find((a) => a.name === 'lapisan');
  record('Transparent video is recognised and gets no proxy', layer.alpha && layer.proxy.state === 'none', JSON.stringify([layer.video, layer.proxy]));
  await seekTo(10); const under = await mean('#screen');
  await b.execute((id, v2) => window.__TAURI__.core.invoke('insert_asset', { assetId: id, atFrame: 0, videoTrack: v2, audioTrack: null, overwrite: true }), layer.id, tr(await state(), 'V2').id); await sleep(800);
  await seekTo(11); const over = await mean('#screen');
  record('The picture below stays visible around it', over.every((v, i) => Math.abs(v - under[i]) < 45) && String(over) !== String(under) && over.some((v) => v > 20), `${under} -> ${over}`);
  await b.saveScreenshot(path.join(OUT, '6-edit-transparan.png'));
  await b.execute(() => document.getElementById('tl').focus()); await b.keys(['Control', 'z']); await sleep(400);
  // loop In..Out
  await b.execute(() => { markIn = 40; markOut = 70; updateInOut(); setLoop(true); });
  await seekTo(40); await b.keys(' '); await sleep(3500);
  const at = await b.execute(() => playhead); await b.keys(' ');
  record('Loop stays inside In and Out', at >= 40 && at <= 70, `frame ${at}`);
  await b.execute(() => setLoop(false));

  // ---------- Deliver ----------
  await seekTo(100);
  await b.execute(() => { markIn = 0; markOut = 100; updateInOut(); });
  await go('deliver');
  record('Queue waits for a folder and says so', (await text('#queue-why')).includes('folder'), await text('#queue-why'));
  await next(done); await click('#set-folder'); await sleep(400);
  await b.execute(() => { const e = document.getElementById('set-range'); e.value = 'marks'; e.dispatchEvent(new Event('change')); }); await sleep(300);
  await click('[data-id="reels"] input'); await click('[data-id="stems"] input'); await click('[data-id="srt"] input'); await sleep(300);
  await click('[data-id="reels"] .ver-open'); await sleep(500);
  await b.execute(() => { document.querySelector('#frames canvas').focus(); });
  for (let i = 0; i < 5; i += 1) { await b.keys('ArrowRight'); await sleep(120); }
  await sleep(400);
  st = await state();
  record('9:16 frame moved by keyboard, kept in the project', st.reframes.length === 1 && st.reframes[0].x > 0.5, JSON.stringify(st.reframes));
  await sleep(500);
  const checks = await text('#chk-list');
  record('Checks list what was looked at', (await b.$$('#chk-list .chk')).length > 2, checks.replace(/\n/g, ' | ').slice(0, 300));
  await shots('5-deliver');
  record('Queue button is ready', await (await b.$('#queue-btn')).isEnabled(), `${await text('#queue-btn')} ${await text('#queue-why')}`);
  await click('#queue-btn');
  await until(async () => { const e = (await state()).exports; return e.length === 4 && e.every((j) => !['queued', 'running'].includes(j.state)); }, 180000, 'exports');
  st = await state();
  record('All four versions finished', st.exports.every((j) => j.state === 'done'), JSON.stringify(st.exports.map((j) => [j.name, j.state, j.error])));
  const probe = (p) => execFileSync('ffprobe', ['-v', 'error', '-show_entries', 'stream=codec_name,width,height,nb_frames', '-of', 'csv=p=0', p]).toString().trim().replace(/\n/g, ' ');
  const pathOf = (l) => st.exports.find((j) => j.label.startsWith(l)).path;
  const yt = probe(pathOf('YouTube')), reels = probe(pathOf('Reels'));
  record('Files are the right size and length', yt.startsWith('h264,1920,1080,100') && reels.startsWith('h264,1080,1920,100'), `${yt} | ${reels}`);
  // brightness of a strip where the subtitle panel goes, while it shows (2 s) and after (3.6 s)
  const strip = (p, t, crop) => [...execFileSync('ffmpeg', ['-v', 'error', '-ss', String(t), '-i', p, '-frames:v', '1', '-vf', `crop=${crop},scale=1:1:flags=area`, '-f', 'rawvideo', '-pix_fmt', 'gray', '-'])][0];
  const [r0, r1] = [2, 3.6].map((t) => strip(pathOf('Reels'), t, '300:16:390:1396')), [y0, y1] = [2, 3.6].map((t) => strip(pathOf('YouTube'), t, '100:30:910:968'));
  record('Subtitle is in the 9:16 picture and not in the 16:9 one', r1 - r0 > 15 && Math.abs(y1 - y0) < 6, `9:16 ${r0} -> ${r1}, 16:9 ${y0} -> ${y1}`);
  record('Subtitle file holds the text', fs.readFileSync(pathOf('Subtitle'), 'utf8').includes('Pelabuhan pagi hari'));
  await sleep(300);
  await b.saveScreenshot(path.join(OUT, '5-deliver-selesai.png'));
  await click('#q-clear'); await sleep(300);
  record('Finished exports cleared from the queue, files stay', (await state()).exports.length === 0 && fs.existsSync(pathOf('YouTube')));

  await b.execute(() => { for (const v of versions) v.on = v.id === 'master'; deliverRange = 'all'; changedVersions(); }); await sleep(600);
  await click('#queue-btn');
  await until(async () => (await state()).exports.some((j) => j.state === 'running' && j.progress > 0), 15000, 'running');
  await click('#q-list button');
  await until(async () => (await state()).exports[0].state === 'cancelled', 10000, 'cancel');
  record('Cancel stops an export and leaves no file', !fs.readdirSync(done).some((f) => f.includes('master')), fs.readdirSync(done).join(', '));

  // keyboard focus is visible on the custom controls
  await go('mix');
  const ring = await b.execute(() => { const f = document.querySelector('.fader'); f.focus({ focusVisible: true }); const s = getComputedStyle(f); return s.outlineStyle + s.outlineWidth; });
  record('Custom fader shows its focus ring', ring === 'solid2px', ring);

  // a speed that changes inside a clip, with its linked sound
  await go('edit');
  const rampAt = await b.execute(() => S.tracks.find((t) => t.name.startsWith('V1')).clips.findIndex((c) => c.linked && c.speed === 1 && c.frames > 20));
  const pair = async () => { const q = await state(), v = tr(q, 'V1').clips[rampAt]; return { v, a: tr(q, 'A1').clips.find((c) => c.link === v.link), next: tr(q, 'V1').clips[rampAt + 1], n: q.duration_frames }; };
  const flat = await pair();
  await b.execute((id) => select(id), flat.v.id); await seekTo(flat.v.start + 2);
  await click('#ramp-on'); await sleep(500);
  let rp = await pair();
  record('Ramp starts at the speed the clip has', rp.v.ramp.length === 2 && rp.v.frames === flat.v.frames && (await shown('#ramp-row')) && !(await shown('#speed-row')), JSON.stringify(rp.v.ramp));
  await fill('#ramp-to', '300'); await b.keys('Tab'); await sleep(600);
  rp = await pair();
  record('100% to 300%: half as long, sound and the rest follow', Math.abs(rp.v.frames - flat.v.frames / 2) <= 1 && rp.a.frames === rp.v.frames && JSON.stringify(rp.a.ramp) === JSON.stringify(rp.v.ramp) && (!flat.next || rp.next.start === rp.v.start + rp.v.frames), `${flat.v.frames} -> ${rp.v.frames}, ${await text('#speed-note')}`);
  await b.saveScreenshot(path.join(OUT, '6-edit-ramp.png'));
  await fill('#ramp-from', '5'); await b.keys('Tab'); await sleep(500);
  record('A speed out of range is refused with a reason', JSON.stringify((await pair()).v.ramp) === JSON.stringify(rp.v.ramp) && (await text('#toast')).includes('10 dan 1000') && (await (await b.$('#ramp-from')).getValue()) === '100', await text('#toast'));
  await click('#ramp-on'); await sleep(500);
  rp = await pair();
  record('Ramp off leaves its average speed', rp.v.ramp.length === 0 && rp.a.ramp.length === 0 && Math.abs(rp.v.speed - 2) < 0.1, String(rp.v.speed));
  await b.execute(() => document.getElementById('tl').focus());
  for (let i = 0; i < 3; i += 1) { await b.keys(['Control', 'z']); await sleep(300); }
  record('Undo brings the clip back', (await pair()).v.frames === flat.v.frames && (await state()).duration_frames === flat.n);

  // chroma key seen on the picture: a green screen on V2 over the cameras
  await go('edit');
  const green = path.join(media, 'hijau.mp4');
  execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'color=0x3ca046:s=1280x720:r=25:d=4,format=gbrp,drawbox=x=480:y=300:w=320:h=420:color=0x808080:t=fill,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-preset', 'ultrafast', '-crf', '12', '-colorspace', 'bt709', green]);
  const had = (await state()).assets.length;
  await next([green]); await click('#import-btn');
  await until(async () => (await state()).assets.length === had + 1, 20000, 'green import');
  const dot = async (x, y) => { await mean('#screen'); return b.execute((u, v) => { const c = document.getElementById('screen'); return [...c.getContext('2d').getImageData(Math.round(c.width * u), Math.round(c.height * v), 1, 1).data].slice(0, 3); }, x, y); };
  const near = (p, q, tol = 14) => p.every((v, i) => Math.abs(v - q[i]) <= tol);
  await seekTo(26); await sleep(400);
  const below = await dot(0.1, 0.8);
  await b.execute(() => call('insert_asset', { assetId: S.assets.find((x) => x.name === 'hijau').id, atFrame: 0, videoTrack: S.tracks.find((t) => t.name.startsWith('V2')).id, audioTrack: null, overwrite: true }));
  await sleep(500); await b.execute(() => select(S.tracks.find((t) => t.name.startsWith('V2')).clips[0].id));
  await seekTo(25); await sleep(400);
  const unkeyed = await dot(0.1, 0.8);
  await click('#chroma-on'); await sleep(500); await seekTo(26);
  const through = await dot(0.1, 0.8), person = await dot(0.5, 0.8);
  record('Chroma key: the track below shows where the green was, the person stays', near(unkeyed, [60, 160, 70]) && !near(below, unkeyed) && near(through, below) && near(person, [128, 128, 128]), `${unkeyed} -> ${through}, below ${below}, person ${person}`);
  await b.saveScreenshot(path.join(OUT, '6-edit-chroma.png'));
  await seekTo(50); await click('#freeze-btn'); await sleep(600);
  const held = tr(await state(), 'V2').clips.find((c) => c.speed === 0);
  record('A held picture keeps the key', !!held && !!held.chroma, JSON.stringify(held && held.chroma));
  await b.execute(() => document.getElementById('tl').focus()); await b.keys(['Control', 'z']); await sleep(400);
  await b.execute(() => select(S.tracks.find((t) => t.name.startsWith('V2')).clips[0].id));
  await seekTo(10); await go('color'); await click('#copy-all'); await sleep(600);
  st = await state();
  record('Copying a correction to all clips leaves keys alone', !!tr(st, 'V2').clips[0].chroma && tr(st, 'V1').clips.every((c) => !c.chroma), await text('#toast'));
  await go('mix');
  const errs = await errors();
  record('No script errors', errs.length === 0, JSON.stringify(errs));

  // layout comes back
  await sleep(900);
  await b.keys(['Control', 's']); await sleep(500);
  await b.deleteSession(); b = null; await sleep(500);
  b = await session();
  await until(() => shown('#start'), 20000, 'start 2');
  await next(path.join(OUT, 'Pelabuhan', 'Pelabuhan.alur')); await click('#open-btn');
  await until(() => shown('#app'), 10000, 'reopen'); await sleep(1000);
  st = await state();
  record('Reopen: same screen, rundown, sync group and mix are back', (await b.execute(() => ws)) === 'mix' && st.rundown.length === 3 && st.sync_groups.length === 1 && tr(st, 'A1').gain_db === -3 && st.reframes.length === 1);
} catch (e) {
  record('Script ran to the end', false, e.message);
  if (b) { await b.saveScreenshot(path.join(OUT, 'gagal.png')).catch(() => {}); console.log(JSON.stringify(await errors().catch(() => [])), await text('#toast').catch(() => '')); }
} finally {
  if (b) await b.deleteSession().catch(() => {});
}
console.log(`${count - failures}/${count} passed`);
process.exit(failures ? 1 : 0);
