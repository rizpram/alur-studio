// The shape of the picture: sequences in several ratios, how a clip fills its
// frame, and where phone apps cover a vertical video.
'use strict';

const RATIOS = [[16, 9, 'YouTube dan TV'], [9, 16, 'Reels, TikTok, Shorts'], [4, 5, 'feed Instagram'], [1, 1, 'persegi']];
const FIT = { fill: 'Penuhi bingkai', blur: 'Utuh, latar kabur', whole: 'Utuh, latar hitam' };
const sameRatio = (a, b) => Math.abs(a[0] / a[1] - b[0] / b[1]) < 0.01;
const ratioName = (size) => { const r = RATIOS.find((x) => sameRatio(x, size)); return r ? `${r[0]}:${r[1]}` : size.join('x'); };
// The short side keeps its pixels: 1920x1080 becomes 1080x1920, 4K stays 4K.
function sizeFor([a, b], short) {
  const even = (v) => Math.round(v / 2) * 2;
  return a >= b ? [even(short * a / b), short] : [short, even(short * b / a)];
}
for (const id of ['new-shape', 'shape-ratio']) for (const [a, b, use] of RATIOS) $(id).append(el('option', { value: `${a}:${b}` }, `${a}:${b}, ${use}`));
const chosenRatio = (id) => $(id).value.split(':').map(Number);

// ---------- which sequence is open ----------
let shownSeq = null, shownRatio = null;
// Called on every new state, before the panels draw. A new project is
// already reset elsewhere; another sequence of it only needs this.
function sequenceChanged(fresh) {
  const ratio = ratioName(S.size), other = shownSeq !== S.sequence_id;
  if (!fresh && other) {
    stop();
    for (const kind of ['video', 'audio']) { const t = S.tracks.find((x) => x.kind === kind); target[kind] = t ? t.id : null; }
    selectedClip = selectedText = markIn = markOut = null;
    fitMode = true;
    pauses = mixTrack = mixReport = null; mixRoles = {};
  }
  if (!fresh && versions && ratio !== shownRatio) matchVersions();
  shownSeq = S.sequence_id;
  $('app').classList.toggle('tall', S.size[0] < S.size[1]);
  if (other || ratio !== shownRatio) { shownRatio = ratio; resetShapeForm(); placeSafe(); }
}
function renderSequences() {
  const pickSeq = $('seq-pick'), many = S.sequences.length > 1;
  $('seq-name').hidden = many;
  pickSeq.hidden = !many;
  if (document.activeElement !== pickSeq || pickSeq.options.length !== S.sequences.length) {
    pickSeq.replaceChildren(...S.sequences.map((q) => el('option', { value: q.id }, q.name.endsWith(ratioName(q.size)) ? q.name : `${q.name} ${ratioName(q.size)}`)));
  }
  pickSeq.value = S.sequence_id;
}
$('seq-pick').addEventListener('change', (e) => call('open_sequence', { id: e.target.value }));

// ---------- changing the shape ----------
function resetShapeForm() {
  const r = RATIOS.find((x) => sameRatio(x, S.size));
  $('shape-ratio').value = r ? `${r[0]}:${r[1]}` : '';
  $('shape-fit').value = S.fit;
}
function renderShape() {
  const picked = $('shape-ratio').value, same = !picked || sameRatio(chosenRatio('shape-ratio'), S.size);
  $('shape-copy').disabled = same;
  $('shape-set').disabled = same && $('shape-fit').value === S.fit;
  $('shape-remove').hidden = S.sequences.length < 2;
  $('shape-note').textContent = same
    ? 'Pilih rasio lain untuk membuat versi vertikal atau persegi dari sequence ini.'
    : 'Versi baru adalah salinan. Perubahan di sequence ini setelahnya tidak ikut ke salinannya.';
}
$('shape-ratio').addEventListener('change', () => {
  // bars are rarely wanted in a new shape; whoever wants them can still say so
  if ($('shape-ratio').value && !sameRatio(chosenRatio('shape-ratio'), S.size) && $('shape-fit').value === 'whole') $('shape-fit').value = 'fill';
  renderShape();
});
$('shape-fit').addEventListener('change', renderShape);
function shapeArgs() {
  const same = !$('shape-ratio').value || sameRatio(chosenRatio('shape-ratio'), S.size);
  const [width, height] = same ? S.size : sizeFor(chosenRatio('shape-ratio'), Math.min(...S.size));
  return { width, height, fit: $('shape-fit').value };
}
$('shape-copy').addEventListener('click', async () => {
  if (await call('copy_shape', shapeArgs())) toast(`${S.sequence} dibuat dan dibuka. Aslinya ada di daftar sequence di atas timeline.`, true);
});
$('shape-set').addEventListener('click', () => call('set_shape', shapeArgs()));
$('shape-remove').addEventListener('click', async () => {
  const name = S.sequence;
  if (await call('remove_sequence')) toast(`${name} dihapus. Urungkan untuk mengembalikannya.`, true);
});

// ---------- how a clip fills the frame ----------
// Only one side of a picture can stick out, so one slider moves it.
function frameState(cl) {
  const size = (assetById(cl.asset_id) || {}).size, f = cl.framing || { fit: S.fit, x: 0.5, y: 0.5 };
  return { f, size, axis: size && size[0] / size[1] < S.size[0] / S.size[1] ? 'y' : 'x', differs: !size || !sameRatio(size, S.size) };
}
function renderFraming(cl, t) {
  const { f, axis, differs, size } = frameState(cl);
  $('frame-block').hidden = !!cl.compound || (!differs && !cl.framing);
  $('fr-auto').textContent = `Ikut sequence (${FIT[S.fit].toLowerCase()})`;
  $('fr-fit').value = cl.framing ? cl.framing.fit : '';
  $('fr-row').hidden = !size || !differs || f.fit !== 'fill';
  $('fr-label').textContent = axis === 'x' ? 'Geser kiri, kanan' : 'Geser atas, bawah';
  if (!$('fr-pos').dataset.drag) $('fr-pos').value = String(f[axis] * 100);
  $('fr-fit').disabled = $('fr-pos').disabled = t.locked;
}
function framingFrom() {
  const { f, axis } = frameState(findClip(selectedClip));
  return { fit: 'fill', x: f.x, y: f.y, [axis]: +$('fr-pos').value / 100 };
}
$('fr-fit').addEventListener('change', () => {
  const { f } = frameState(findClip(selectedClip)), fit = $('fr-fit').value;
  call('set_framing', { clipId: selectedClip, framing: fit ? { fit, x: f.x, y: f.y } : null });
});
$('fr-pos').addEventListener('input', () => {
  $('fr-pos').dataset.drag = '1';
  setDraft({ op: 'set_clip_framing', clip_id: selectedClip, framing: framingFrom() }, true);
});
$('fr-pos').addEventListener('change', () => { delete $('fr-pos').dataset.drag; call('set_framing', { clipId: selectedClip, framing: framingFrom() }); });

// ---------- where apps cover the picture ----------
let safeFor = '';
layoutParts.safe = { get: () => safeFor, set: (v) => { safeFor = v; placeSafe(); } };
$('safe-pick').addEventListener('change', (e) => { safeFor = e.target.value; placeSafe(); saveLayout(); });
function placeSafe() {
  const box = $('safe-overlay'), pickSafe = $('safe-pick'), all = S && S.open ? S.safe_areas : [];
  pickSafe.hidden = !all.length;
  pickSafe.replaceChildren(el('option', { value: '' }, 'Tanpa area aman'), el('option', { value: 'all' }, 'Aman di semua aplikasi'),
    ...all.map((a) => el('option', { value: a.id }, `Area aman ${a.label}`)));
  pickSafe.value = safeFor;
  const use = all.filter((a) => safeFor === 'all' || a.id === safeFor);
  box.toggleAttribute('hidden', !use.length);
  if (!use.length) return;
  const r = pictureRect();
  Object.assign(box.style, { left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
  const most = (k) => Math.max(...use.map((a) => a[k]));
  const [l, t, rt, b] = [most('left'), most('top'), 1 - most('right'), 1 - most('bottom')];
  // TikTok's buttons start lower than its right margin and reach further in
  const col = use.map((a) => a.column).find((c) => c && 1 - c[0] < rt);
  const notch = col ? `V${col[1]}H${1 - col[0]}V${b}` : `V${b}`;
  const clear = `M${l} ${t}H${rt}${notch}H${l}Z`;
  $('safe-shade').setAttribute('d', `M0 0H1V1H0Z${clear}`);
  $('safe-line').setAttribute('d', clear);
}
onResize(document.querySelector('.screen'), placeSafe);
