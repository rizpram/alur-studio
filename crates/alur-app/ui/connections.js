// AI connections: keys for outside services. Reached from the start screen
// and the top bar, because they belong to the person, not to a project. The
// page hands a key over once and never gets it back.
'use strict';

let conns = null, connEdit = null, connBusy = null;
const connNotes = new Map(); // id -> { text, bad }: what the last test said
const PROVIDERS = { gemini: 'Google Gemini', other: 'Layanan lain' };
const mb = (n) => `${Math.round(n / 1e6)} MB`;
const activeConn = () => conns && conns.list.find((c) => c.id === conns.transcribe);

async function loadConns() {
  try { conns = await invoke('connections'); connSay(''); } catch (e) { conns = null; connSay(String(e), true); }
  renderConns();
}
function connSay(text, bad = false) {
  $('conn-msg').textContent = text;
  $('conn-msg').className = bad ? 'error' : 'muted';
}
async function connCall(cmd, args) {
  try { conns = await invoke(cmd, args); connSay(''); return true; } catch (e) { connSay(String(e), true); return false; } finally { renderConns(); }
}
async function openConns() {
  $('conn-dialog').showModal();
  await loadConns();
  editConn(null);
  if (conns && !conns.list.length) $('conn-name').focus();
}
function editConn(c) {
  connEdit = c ? c.id : null;
  $('conn-form-title').textContent = c ? `Ubah ${c.name}` : 'Tambah koneksi';
  $('conn-name').value = c ? c.name : '';
  $('conn-provider').value = c ? c.provider : 'gemini';
  $('conn-provider').disabled = !!c;
  $('conn-key').value = '';
  $('conn-key').required = !c;
  $('conn-key').placeholder = c && c.has_key ? 'Kosongkan untuk tetap memakai kunci lama' : '';
  $('conn-cancel').hidden = !c;
  providerNote();
  if (c) $('conn-name').focus();
}
function providerNote() {
  $('conn-provider-note').textContent = $('conn-provider').value === 'gemini'
    ? 'Dipakai untuk membuat transkrip. Kuncinya dibuat di aistudio.google.com, menu API keys. Langganan aplikasi Gemini bukan kunci API.'
    : 'Kuncinya hanya disimpan. Belum ada fitur yang memakainya.';
}
function renderConns() {
  const ul = $('conn-list');
  ul.textContent = '';
  if (!conns) return;
  $('conn-kept').textContent = conns.kept ? `Kunci disimpan di ${isWindows ? 'Windows Credential Manager' : 'Keychain Mac'}, tidak di dalam proyek.` : 'Di Linux, kunci hanya diingat sampai aplikasi ditutup.';
  $('conn-empty').hidden = conns.list.length > 0;
  for (const c of conns.list) {
    const used = c.id === conns.transcribe, gem = c.provider === 'gemini', note = connNotes.get(c.id);
    const button = (text, fn, off) => { const b = el('button', { type: 'button', disabled: !!off, 'aria-label': `${text}: ${c.name}` }, text); b.addEventListener('click', fn); return b; };
    const acts = el('div', { className: 'row' });
    if (gem) acts.append(button(connBusy === c.id ? 'Menguji' : 'Uji', () => testConn(c), connBusy || !c.has_key));
    if (gem && !used) acts.append(button('Pakai untuk transkrip', () => connCall('use_connection', { id: c.id, model: null })));
    acts.append(button('Ubah', () => editConn(c)), button('Hapus', async () => {
      if (await connCall('remove_connection', { id: c.id })) { connNotes.delete(c.id); if (connEdit === c.id) editConn(null); connSay(`${c.name} dan kuncinya dihapus.`); }
    }));
    const li = el('li', {}, el('h3', {}, c.name), el('p', { className: 'muted' }, `${PROVIDERS[c.provider] || c.provider}. ${used ? 'Dipakai untuk transkrip.' : gem ? 'Tidak sedang dipakai.' : 'Disimpan saja, belum ada fitur yang memakainya.'}`));
    if (!c.has_key) li.append(el('p', { className: 'error' }, 'Kuncinya tidak ada di komputer ini. Tekan Ubah untuk mengisinya.'));
    if (note) li.append(el('p', { className: note.bad ? 'error' : '' }, note.text));
    if (c.models.length > 1) {
      const pick = el('select', { 'aria-label': `Model transkrip untuk ${c.name}` });
      for (const m of c.models) pick.append(el('option', { value: m, selected: m === c.model }, m));
      pick.addEventListener('change', () => connCall('use_connection', { id: c.id, model: pick.value }));
      li.append(pick);
    }
    li.append(acts);
    ul.append(li);
  }
  const o = conns.offline;
  $('off-text').textContent = o.ready ? `Model Whisper ada di komputer ini, ${mb(o.bytes)}. Transkrip offline tidak butuh internet.`
    : o.begun ? `Unduhan model Whisper baru ${mb(o.begun)} dari ${mb(o.bytes)}. Dilanjutkan saat transkrip offline dibuat lagi.`
      : `Model Whisper belum ada di komputer ini. Diunduh sekali, ${mb(o.bytes)}, saat transkrip offline pertama dibuat.`;
  $('off-remove').hidden = !o.ready && !o.begun;
  $('off-remove').disabled = !!(S && S.open && trRunning());
  if (S && S.open) renderTranscribing();
}
async function testConn(c) {
  connBusy = c.id; connNotes.delete(c.id); renderConns();
  let note;
  try {
    conns = await invoke('test_connection', { id: c.id });
    note = { text: `Kunci diterima. Model transkrip: ${conns.list.find((x) => x.id === c.id).model}.` };
  } catch (e) { note = { text: String(e), bad: true }; }
  connBusy = null; connNotes.set(c.id, note); renderConns();
}
$('conn-provider').addEventListener('change', providerNote);
$('conn-cancel').addEventListener('click', () => editConn(null));
$('conn-close').addEventListener('click', () => $('conn-dialog').close());
$('conn-dialog').addEventListener('close', () => { $('conn-key').value = ''; });
$('conn-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const args = { id: connEdit, name: $('conn-name').value, provider: $('conn-provider').value, key: $('conn-key').value };
  if (!await connCall('save_connection', args)) return;
  const c = connEdit ? conns.list.find((x) => x.id === connEdit) : conns.list[conns.list.length - 1];
  if (args.key) connNotes.delete(c.id);
  renderConns();
  editConn(null);
  connSay(`${c.name} disimpan.`);
  if (args.key && c.provider === 'gemini') testConn(c);
});
$('off-remove').addEventListener('click', async () => { if (await connCall('remove_model')) connSay('Model offline dihapus dari komputer ini.'); });
for (const id of ['conn-open', 'conn-open-start']) $(id).addEventListener('click', openConns);

// ---------- making a transcript ----------
const PRICE_PER_HOUR = 0.19; // USD, gemini-transcribe-1, paid tier, 30 Dec 2026
let trShown = null;
const trRunning = () => S.transcribing && ['download', 'sound', 'upload', 'wait', 'listen'].includes(S.transcribing.state);
function trText(t) {
  const p = `${Math.floor(t.progress * 100)}%`;
  return { download: `Mengunduh model offline, ${p} dari ${conns ? mb(conns.offline.bytes) : 'model'}`, listen: `Menulis transkrip ${t.name} di komputer ini, ${p}`, sound: `Menyiapkan suara ${t.name}, ${p}`, upload: `Mengirim suara ${t.name}, ${p}`, wait: `Gemini sedang menulis transkrip ${t.name}` }[t.state] || '';
}
function renderTranscribing() {
  const t = S.transcribing, on = trRunning();
  $('tr-state').hidden = $('status-tr').hidden = !on;
  if (on) $('tr-text').textContent = $('status-tr').textContent = trText(t);
  $('tr-make').disabled = on || !$('tr-asset').options.length;
  const now = t ? `${t.asset_id} ${t.state}` : null;
  if (now === trShown) return;
  const before = trShown;
  trShown = now;
  if (t && !on) loadConns();
  if (!before || !t || on) return;
  if (t.state === 'done') {
    transcriptsFor = null;
    loadTranscripts().then(() => { if (finding) setFinding(true); });
    toast(`Transkrip ${t.name} selesai, ${t.message}. Periksa nama orang dan istilahnya.`, true);
  } else if (t.state === 'failed') toast(t.message);
  else toast(`Transkrip ${t.name} dihentikan. Tidak ada yang berubah.`, true);
}
const trBy = () => document.querySelector('input[name=tr-by]:checked').value;
async function askTranscribe() {
  await loadConns();
  if (!conns) { toast($('conn-msg').textContent); return; }
  const a = assetById($('tr-asset').value);
  if (!a) return;
  if (a.offline) { toast(`File ${a.name} pindah. Cari filenya dulu.`); return; }
  const last = conns.offline.last;
  const by = last === true || !activeConn() ? 'offline' : 'gemini';
  document.querySelector(`input[name=tr-by][value=${by}]`).checked = true;
  $('tr-replace').hidden = !a.transcript;
  $('tr-ask').dataset.asset = a.id;
  renderAsk();
  $('tr-ask').hidden = false;
  $('tr-send').focus();
}
function renderAsk() {
  const a = assetById($('tr-ask').dataset.asset), c = activeConn(), o = conns.offline;
  if (!a) { $('tr-ask').hidden = true; return; }
  if (trBy() === 'offline') {
    $('tr-what').textContent = `Suara ${a.name} diolah di komputer ini dan tidak dikirim ke mana pun. Tanpa biaya.`;
    $('tr-cost').textContent = o.ready ? 'Lamanya tergantung kartu grafis. Komputer bisa terasa lebih lambat selama proses berjalan.'
      : `Pertama kali, model Whisper diunduh dari Hugging Face, ${mb(o.bytes)}. Sesudah itu tidak butuh internet.${o.begun ? ` Unduhan sebelumnya dilanjutkan dari ${mb(o.begun)}.` : ''}`;
    $('tr-send').textContent = o.ready ? 'Buat transkrip di komputer ini' : `Unduh ${mb(o.bytes - o.begun)} dan buat transkrip`;
    return;
  }
  if (!c) {
    $('tr-what').textContent = 'Gemini butuh kunci API milik sendiri.';
    $('tr-cost').textContent = '';
    $('tr-send').textContent = 'Tambah kunci Gemini';
    return;
  }
  $('tr-send').textContent = 'Kirim suara dan buat transkrip';
  const min = a.duration_frames / fpsNum() / 60, usd = min / 60 * PRICE_PER_HOUR;
  $('tr-what').textContent = `Suara ${a.name} (${min < 1 ? 'kurang dari 1' : Math.round(min)} menit) akan dikirim ke Google lewat koneksi ${c.name}. Gambarnya tidak dikirim.`;
  $('tr-cost').textContent = `Paket berbayar: ${usd < 0.01 ? 'kurang dari $0,01' : 'sekitar $' + comma(usd, 2)}. Paket gratis: tanpa biaya, tetapi Google boleh memakai suaranya untuk mengembangkan produknya.`;
}
for (const r of document.querySelectorAll('input[name=tr-by]')) r.addEventListener('change', renderAsk);
$('tr-make').addEventListener('click', askTranscribe);
$('tr-asset').addEventListener('change', () => { $('tr-ask').hidden = true; });
$('tr-cancel').addEventListener('click', () => { $('tr-ask').hidden = true; $('tr-make').focus(); });
$('tr-send').addEventListener('click', async () => {
  const offline = trBy() === 'offline';
  $('tr-ask').hidden = true;
  if (!offline && !activeConn()) { await openConns(); connSay('Tambahkan kunci Gemini dulu untuk membuat transkrip.'); return; }
  await call('transcribe', { assetId: $('tr-ask').dataset.asset, offline });
});
$('tr-stop').addEventListener('click', () => invoke('stop_transcribe'));
