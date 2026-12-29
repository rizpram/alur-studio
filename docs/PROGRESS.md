# Progress log

Short, factual log of finished work. Per-feature status lives in
`docs/REQUIREMENTS.md`; plan lives in `docs/ROADMAP.md`.

## Tugas 1 — NLE-03 nest/compound + cycle check (branch feat/nest-compound)

Selesai (core, belum di UI):

* Model: `Clip.nested` + `Sequence.nested` (`serde(default)`, file lama tetap terbaca).
* `CompoundClip` memindahkan klip + pasangan link ke nested sequence; `ExpandCompound`
  membongkarnya terpotong ke window terlihat. Siklus, id duplikat, nested hilang ditolak.
* `render::plan` membuka compound rekursif. Compound/Expand diblokir untuk AI.
* 4 tes baru di `tests/timeline.rs` (total 16 + 4). `alur-core` 5 unit + 16 lulus, `alur-media` 5 lulus.
* Belum: UI, copy attributes, push + CI (menunggu `gh auth login`).

## Tugas 2 — REL-01 version snapshots (branch feat/version-snapshots)

Selesai (core + Tauri command, belum ada UI):

* Model: `Snapshot { id, sequence_id, name, note, created_unix, revision, sequence }`,
  `Project.snapshots: BTreeMap<Id, Snapshot>` (`serde(default)`, file lama tetap terbaca).
* `Editor::create_snapshot` (nama wajib, bukan edit timeline — revisi tidak naik),
  `Editor::snapshots(seq)` (terbaru dulu), `Editor::delete_snapshot`,
  `Editor::restore_snapshot` (jadi revisi baru, revisi tidak pernah mundur,
  bisa di-undo, redo dikosongkan, isi snapshot divalidasi `check_invariants` dulu).
* Tauri command baru: `create_snapshot`, `restore_snapshot`, `delete_snapshot`;
  snapshot state JSON punya `snapshots`; restore langsung simpan manifest penuh
  (restore bukan entri jurnal).
* 4 tes di `tests/snapshots.rs`: restore = revisi baru + tidak menggeser histori,
  undo/redo restore, simpan-muat + replay jurnal, input salah + isi rusak ditolak.

Belum:

* UI daftar/buat/pulihkan snapshot (arah visual belum diputuskan, jadi tidak menyentuh app.js/index.html).
* Push + GitHub Actions macOS/Windows (menunggu `gh auth login`).
* Tugas 3: relink by fingerprint (MED-02).

Langkah berikutnya:

1. Login gh, push kedua branch, pastikan job macOS dan Windows hijau.
2. UI snapshot minimal setelah arah visual disetujui.
3. Relink by fingerprint.
