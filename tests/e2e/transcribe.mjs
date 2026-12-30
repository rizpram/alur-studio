// Automated click-through of the AI connections menu and of making a
// transcript, against a stand-in for the Gemini service on this computer.
// tauri-driver must be started with ALUR_GEMINI_URL=http://127.0.0.1:4599 and
// with XDG_CONFIG_HOME pointing at an empty folder. For the offline part it
// also needs ALUR_WHISPER_URL=http://127.0.0.1:4598/model and an empty
// XDG_DATA_HOME; WHISPER_MODEL is the real model file, handed out by a
// stand-in for the download. Without it the offline words are skipped.
import { remote } from 'webdriverio';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';

const APP = path.resolve(process.env.APP || '../../target/debug/alur-app');
const FIX = path.resolve(process.env.FIXTURE);
const OUT = path.resolve(process.env.OUT) + '-transkrip';
const PORT = +(process.env.PORT || 4444);
const CONFIG = path.resolve(process.env.XDG_CONFIG_HOME);
fs.rmSync(OUT, { recursive: true, force: true });
fs.mkdirSync(OUT, { recursive: true });

// ---------- stand-in service ----------
const GOOD = 'kunci-uji-benar', seen = [];
let slow = 0, refuse = null, live = new Set();
const say = [['Selamat', 2, 2.4], ['pagi', 2.45, 2.8], ['dari', 2.85, 3.1], ['pelabuhan', 3.15, 3.9], ['Kita', 10, 10.3], ['meeting', 10.35, 10.9], ['sama', 10.95, 11.2], ['nelayan', 11.3, 12]];
const words = (a) => a.map(([word, s, e]) => ({ word, startOffset: `${s}s`, endOffset: `${e}s` }));
const server = http.createServer((req, res) => {
  const chunks = [];
  req.on('data', (c) => chunks.push(c));
  req.on('end', async () => {
    const body = Buffer.concat(chunks);
    seen.push({ url: req.url, method: req.method, key: req.headers['x-goog-api-key'], size: body.length, body: req.url.includes(':generate') ? JSON.parse(body) : null, magic: body.subarray(0, 4).toString() });
    const send = (code, v, head = {}) => { res.writeHead(code, { 'content-type': 'application/json', ...head }); res.end(JSON.stringify(v)); };
    if (!req.url.startsWith('/put') && req.headers['x-goog-api-key'] !== GOOD) return send(400, { error: { code: 400, message: 'API key not valid.', details: [{ reason: 'API_KEY_INVALID' }] } });
    if (req.url.startsWith('/v1beta/models?')) return send(200, { models: ['gemini-transcribe-1', 'gemini-transcribe-live-1', 'gemini-3.5-transcribe', 'gemini-3.5-flash'].map((n) => ({ name: 'models/' + n })) });
    if (req.url.startsWith('/upload/')) return send(200, {}, { 'x-goog-upload-url': 'http://127.0.0.1:4599/put/1' });
    if (req.url.startsWith('/put')) { live.add('files/a1'); return send(200, { file: { name: 'files/a1', uri: 'http://127.0.0.1:4599/v1beta/files/a1', state: 'ACTIVE' } }); }
    if (req.method === 'DELETE') { live.delete(req.url.replace('/v1beta/', '')); return send(200, {}); }
    if (slow) await new Promise((r) => setTimeout(r, slow));
    if (refuse) return send(refuse, { error: { code: refuse } });
    return send(200, { candidates: [{ finishReason: 'STOP', content: { parts: [
      { audioTranscription: { text: 'Selamat pagi dari pelabuhan.', words: words(say.slice(0, 4)) } },
      { audioTranscription: { text: 'Kita meeting sama nelayan.', words: words(say.slice(4)) } }] } }] });
  });
});
await new Promise((r) => server.listen(4599, '127.0.0.1', r));

// ---------- stand-in for the model download ----------
const MODEL = process.env.WHISPER_MODEL, SIZE = 574041195, ranges = [];
let model = 'slow';
function head(from) { const b = Buffer.alloc(30e6), f = fs.openSync(MODEL, 'r'); fs.readSync(f, b, 0, b.length, from); fs.closeSync(f); return b; }
http.createServer(async (req, res) => {
  const from = +((req.headers.range || '').match(/bytes=(\d+)-/) || [0, 0])[1];
  ranges.push(from);
  if (model === 'gone') return res.writeHead(404).end();
  if (model === 'wrong') { res.writeHead(200, { 'content-length': 9 }); return res.end('bukan ini'); }
  res.writeHead(from ? 206 : 200, { 'content-length': SIZE - from });
  if (model === 'real') return fs.createReadStream(MODEL, { start: from }).pipe(res);
  // the start of the file in small pieces, then nothing more
  const some = MODEL ? head(from) : Buffer.alloc(30e6);
  for (let i = 0; i < 6; i += 1) { if (res.destroyed) return; res.write(some.subarray(i * 5e6, (i + 1) * 5e6)); await sleep(400); }
}).listen(4598, '127.0.0.1');

let failures = 0, count = 0;
function record(step, ok, detail = '') {
  count += 1;
  if (!ok) failures += 1;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${step}${detail ? '  -> ' + detail : ''}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(fn, ms, label) {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) { if (await fn()) return true; await sleep(120); }
  throw new Error('timeout: ' + label);
}
const b = await remote({ hostname: '127.0.0.1', port: PORT, logLevel: 'error', capabilities: { 'wdio:enforceWebDriverClassic': true, 'tauri:options': { application: APP } } });
const state = () => b.execute(() => window.__TAURI__.core.invoke('get_state'));
const text = async (s) => (await b.$(s)).getText();
const click = async (s) => { await (await b.$(s)).scrollIntoView(); await (await b.$(s)).click(); };
const fill = async (s, v) => { await click(s); await b.execute((x) => document.querySelector(x).select(), s); for (const c of v) await b.keys(c); };
// counted in the page: a list redrawn between two driver calls would fail
const rowsIn = (s) => b.execute((q) => document.querySelectorAll(q).length, s);
const shown = (s) => b.execute((x) => { const e = document.querySelector(x); return !!e && !e.closest('[hidden]') && e.getClientRects().length > 0; }, s);
const next = (p) => b.execute((v) => { window.__ALUR_TEST_PICK = v; }, p);
const shot = (n) => b.saveScreenshot(path.join(OUT, n + '.png'));
const choose = (s, v) => b.execute((q, x) => { const e = document.querySelector(q); e.value = x; e.dispatchEvent(new Event('change')); }, s, v);
const button = (n, label) => `#conn-list li:nth-child(${n}) button[aria-label^="${label}"]`;
const asks = () => seen.filter((r) => r.body).length;

try {
  await until(() => shown('#start'), 20000, 'start');
  await b.execute(() => { window.__errs = []; window.addEventListener('error', (e) => window.__errs.push(e.message)); window.addEventListener('unhandledrejection', (e) => window.__errs.push(String(e.reason))); });
  await click('#conn-open-start');
  await until(() => shown('#conn-form-title'), 5000, 'dialog');
  record('Menu opens before any project, with an empty state', await shown('#conn-empty'));
  await b.keys(['Escape']); await sleep(200);
  record('Escape closes the menu', !(await b.execute(() => document.getElementById('conn-dialog').open)));

  await next(OUT); await fill('#new-name', 'Wawancara'); await click('#new-form button');
  await until(() => shown('#app'), 10000, 'project');
  await next([path.join(FIX, 'recorder_master.wav')]); await click('#import-btn');
  await until(async () => (await state()).assets.length === 1, 20000, 'import');
  await click('.screen-tab[data-ws="story"]');
  await click('#find-toggle'); await sleep(200);
  record('Empty state names the button', (await text('#quotes-empty')).includes('Buat transkrip'));
  await click('#tr-make'); await sleep(400);
  const first = await text('#tr-ask');
  record('Without a key the offline way is chosen, with the size of the download', first.includes('tidak dikirim') && first.includes('Hugging Face, 574 MB') && (await text('#tr-send')).includes('Unduh 574 MB') && ranges.length === 0, first.replace(/\n/g, ' '));
  await shot('0-offline-pertama');
  await click('#tr-send');
  await until(async () => /[1-9]\d*%/.test(await text('#tr-text')), 20000, 'download');
  record('The download shows how far it is', await shown('#status-tr'), await text('#tr-text'));
  await click('#tr-stop');
  await until(async () => (await state()).transcribing.state === 'cancelled', 3000, 'stop');
  await click('#tr-make'); await sleep(400);
  record('Stopping keeps the part that was fetched', (await text('#tr-cost')).includes('dilanjutkan dari'), await text('#tr-cost'));
  model = 'gone'; await click('#tr-send');
  await until(async () => (await state()).transcribing.state === 'failed', 20000, 'gone');
  await until(async () => (await text('#toast')).includes('404'), 3000, 'message');
  record('It asks for the rest only, and a missing file is explained', ranges[ranges.length - 1] > 0, await text('#toast'));
  await click('#conn-open'); await sleep(400);
  record('The menu shows the half download', (await text('#off-text')).includes('dari 574 MB'), await text('#off-text'));
  await click('#off-remove'); await sleep(400);
  record('It can be removed', (await text('#off-text')).includes('belum ada') && !(await shown('#off-remove')), await text('#conn-msg'));
  await click('#conn-close');
  model = 'wrong'; await click('#tr-make'); await click('#tr-send');
  await until(async () => (await state()).transcribing.state === 'failed', 20000, 'wrong');
  await until(async () => (await text('#toast')).includes('rusak'), 5000, 'damaged');
  record('Wrong contents are thrown away', (await text('#toast')).includes('rusak'), await text('#toast'));
  await click('#tr-make'); await click('input[name=tr-by][value=gemini]'); await sleep(200);
  record('Gemini without a key offers to add one', (await text('#tr-send')) === 'Tambah kunci Gemini');
  await click('#tr-send'); await sleep(400);
  record('Without a key the menu opens and says what is needed', (await text('#conn-msg')).includes('Tambahkan kunci Gemini'));

  await fill('#conn-name', 'Gemini kantor'); await fill('#conn-key', 'kunci-salah'); await click('#conn-form button[type=submit]');
  await until(async () => (await text('#conn-list')).includes('ditolak'), 8000, 'refusal');
  record('A wrong key is refused after saving', true, await text('#conn-list li p.error'));
  await click(button(1, 'Ubah')); await fill('#conn-key', GOOD); await click('#conn-form button[type=submit]');
  await until(async () => (await text('#conn-list')).includes('Kunci diterima'), 8000, 'test');
  record('Replacing the key and testing it works', (await text('#conn-list')).includes('gemini-transcribe-1'));
  record('Only file transcription models are offered', (await b.execute(() => [...document.querySelectorAll('#conn-list option')].map((o) => o.value).join())) === 'gemini-transcribe-1,gemini-3.5-transcribe');
  await fill('#conn-name', 'Cadangan'); await fill('#conn-key', GOOD); await click('#conn-form button[type=submit]');
  await until(async () => (await rowsIn('#conn-list li')) === 2, 8000, 'second'); await sleep(500);
  await choose('#conn-provider', 'other');
  await fill('#conn-name', 'Kunci lain'); await fill('#conn-key', 'abc 123'); await click('#conn-form button[type=submit]'); await sleep(300);
  record('A pasted key with a space is refused', (await text('#conn-msg')).includes('spasi'));
  await fill('#conn-key', 'abc123'); await click('#conn-form button[type=submit]');
  await until(async () => (await rowsIn('#conn-list li')) === 3, 8000, 'third');
  record('Another service is kept and not shown as working', (await text('#conn-list li:nth-child(3)')).includes('belum ada fitur') && !(await b.$(button(3, 'Uji')).isExisting()));
  await click(button(2, 'Pakai')); await sleep(300);
  record('Transcripts can go through the second connection', (await text('#conn-list li:nth-child(2)')).includes('Dipakai untuk transkrip'));
  await b.execute(() => document.querySelector('.dialog').scrollTo(0, 0));
  await shot('1-koneksi');
  await b.setWindowSize(1024, 640); await sleep(500);
  record('Menu fits the smallest window', await b.execute(() => { const r = document.getElementById('conn-dialog').getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight && r.right <= innerWidth && document.getElementById('conn-dialog').scrollWidth <= document.getElementById('conn-dialog').clientWidth; }));
  await b.setWindowSize(1440, 900); await sleep(400);
  await click(button(2, 'Hapus')); await sleep(300);
  record('Removing the one in use falls back to the other Gemini key', (await text('#conn-list li:nth-child(1)')).includes('Dipakai untuk transkrip'));
  const files = fs.readdirSync(path.join(CONFIG, 'studio.alur.app')).map((f) => { try { return fs.readFileSync(path.join(CONFIG, 'studio.alur.app', f), 'utf8'); } catch { return ''; } }).join();
  record('No key in the settings file or on the page', !files.includes(GOOD) && !files.includes('abc123') && files.includes('Gemini kantor') && !(await b.execute(() => document.documentElement.outerHTML + JSON.stringify(conns))).includes(GOOD));
  await click('#conn-close');

  await click('#tr-make'); await click('input[name=tr-by][value=gemini]'); await sleep(300);
  const what = await text('#tr-ask');
  record('Consent names the recording, the receiver and the cost', what.includes('recorder_master') && what.includes('Google') && what.includes('$') && asks() === 0, what.replace(/\n/g, ' '));
  await shot('2-persetujuan');
  await click('#tr-cancel');
  record('Cancel sends nothing', !(await shown('#tr-ask')) && !seen.some((r) => r.url.startsWith('/upload')));

  slow = 6000;
  await click('#tr-make'); await sleep(200); await click('input[name=tr-by][value=gemini]'); await click('#tr-send');
  await until(async () => (await text('#tr-text')).includes('menulis'), 30000, 'waiting');
  record('Progress shows on the story screen and in the status bar', await shown('#status-tr'), await text('#tr-text'));
  await shot('3-berjalan');
  await click('#tr-stop');
  await until(async () => (await state()).transcribing.state === 'cancelled', 3000, 'stop');
  record('Stop does not wait for the service and changes nothing', (await state()).assets[0].transcript === 0, await text('#toast'));
  slow = 0; await until(() => live.size === 0, 10000, 'cleanup');
  record('The sound copy is deleted after stopping', true);

  refuse = 403;
  await click('#tr-make'); await click('#tr-send');
  await until(async () => (await state()).transcribing.state === 'failed', 30000, 'refused');
  await until(async () => (await text('#toast')).includes('tidak diizinkan'), 3000, 'message');
  record('A refusal is explained', true, await text('#toast'));
  refuse = null;

  await click('#tr-make'); await click('#tr-send');
  await until(async () => (await rowsIn('#quote-list .quote')) === 2, 30000, 'lines');
  const ask = seen.filter((r) => r.body).pop(), up = seen.filter((r) => r.url.startsWith('/put')).pop();
  record('Sound went out as FLAC, asked for word times, and was deleted', up.magic === 'fLaC' && ask.body.generationConfig.audioTranscriptionConfig.wordTimestamp === true && live.size === 0, `${up.size} byte`);
  record('Sentences are listed', (await text('#quote-list')).includes('Kita meeting sama nelayan.'), await text('#toast'));

  // add a part of a sentence
  await click('#rd-add'); await sleep(400);
  await click('#find-toggle'); await click('#find-toggle'); await sleep(300);
  await click('#quote-list li:nth-child(2) .acts button:nth-child(2)'); await sleep(200);
  await click('.picks .say:nth-of-type(2)'); await click('.picks .say:nth-of-type(3)'); await sleep(200);
  record('First and last word mark a part of the sentence', (await b.execute(() => [...document.querySelectorAll('.picks [aria-pressed=true]')].map((e) => e.textContent).join(' '))) === 'meeting sama');
  await shot('4-pilih-kata');
  await click('#quote-list li:nth-child(2) .acts button'); await sleep(800);
  const st = await state(), clip = st.tracks.flatMap((t) => t.clips)[0], fps = st.fps[0] / st.fps[1];
  const from = clip.source_in / fps, to = from + clip.frames / fps;
  record('Only the chosen words land on the timeline', from > 10.25 && from <= 10.36 && to >= 11.19 && to < 11.35, `${from.toFixed(2)} to ${to.toFixed(2)} s`);
  await click('#find-toggle'); await sleep(400);
  record('The quote shows just those words', (await text('#quote-list .say')) === 'meeting sama', await text('#quote-list .say'));
  await shot('5-kutipan');
  await click('#find-toggle'); await click('#tr-make'); await sleep(200);
  record('Making it again warns that the old one is replaced', await shown('#tr-replace'));
  await click('#tr-cancel');
  // offline, with the real model and real speech
  if (MODEL && process.env.SPEECH) {
    model = 'real';
    await click('.screen-tab[data-ws="edit"]'); await sleep(300);
    await next([path.resolve(process.env.SPEECH)]); await click('#import-btn');
    await until(async () => (await state()).assets.length === 2, 20000, 'import speech');
    const id = (await state()).assets.find((a) => a.path.endsWith(path.basename(process.env.SPEECH)) || a.name.includes(path.basename(process.env.SPEECH, path.extname(process.env.SPEECH)))).id;
    const sent = seen.length;
    await click('.screen-tab[data-ws="story"]'); await sleep(400);
    if (!(await shown('#tr-make'))) await click('#find-toggle');
    await choose('#tr-asset', id); await click('#tr-make'); await click('input[name=tr-by][value=offline]'); await sleep(200);
    const t0 = Date.now();
    await click('#tr-send');
    await until(async () => (await text('#tr-text')).includes('di komputer ini'), 180000, 'listening');
    await shot('6-offline-berjalan');
    await until(async () => ['done', 'failed'].includes((await state()).transcribing.state), 400000, 'offline');
    const end = (await state()).transcribing;
    record('Real speech becomes a transcript offline', end.state === 'done', `${end.message}, ${((Date.now() - t0) / 1000).toFixed(0)} s with the download`);
    await sleep(600);
    record('The words are the ones spoken', (await text('#quote-list')).toLowerCase().includes('tumpah di atas tanggul'), (await text('#quote-list')).replace(/\n/g, ' ').slice(0, 300));
    record('Nothing went to Gemini', seen.length === sent);
    await shot('7-offline-selesai');
    await click('#tr-make'); await sleep(400);
    record('The choice is remembered and nothing is downloaded again', (await text('#tr-send')) === 'Buat transkrip di komputer ini', await text('#tr-cost'));
    await click('#tr-cancel');
  } else console.log('SKIP  offline words: WHISPER_MODEL and SPEECH are not set');
  const errs = await b.execute(() => window.__errs);
  record('No script errors', errs.length === 0, JSON.stringify(errs));
} catch (e) {
  record('Script ran to the end', false, e.message);
  await shot('gagal').catch(() => {});
} finally {
  await b.deleteSession().catch(() => {});
}
console.log(`${count - failures}/${count} passed`);
process.exit(failures ? 1 : 0);
