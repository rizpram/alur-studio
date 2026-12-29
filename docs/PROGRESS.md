# Progress log

Short, factual log of finished work. Per-feature status lives in
`docs/REQUIREMENTS.md`; plan lives in `docs/ROADMAP.md`.

## Tugas 1 — NLE-03 nest/compound + cycle check (branch feat/nest-compound)

Selesai (core, belum di UI):

* Model: `Clip.nested: Option<Id>` and `Sequence.nested: BTreeMap<Id, NestedSequence>`
  (both `serde(default)`, old project files still load). For a compound clip
  `asset_id` repeats the nested id.
* `Command::CompoundClip { clip_id, compound_id, name }`: moves the clip and
  its linked partners into a new nested sequence (inner tracks keep the
  parent track ids so expanding restores the layout) and replaces them with
  one compound clip on the video member's track (picture on top). Refuses
  duplicate compound id, self-nesting, and locked tracks.
* `Command::ExpandCompound { clip_id }`: dissolves a compound clip back onto
  the timeline over what the clip currently shows (`source_in`/duration
  trimming applied), relinks picture and audio, refuses locked tracks,
  missing parent tracks and overlaps.
* `check_nesting` / `check_invariants`: rejects direct and indirect cycles,
  missing nested sequences, nested source bounds out of range, asset/nested
  id mismatch. Called after every `apply`.
* `render::plan` flattens compound clips recursively (video/audio, gain,
  muted/solo, source offsets) so preview and export see the inner media.
* `CompoundClip` and `ExpandCompound` are not allowed for AI proposals.
  Story Lock keeps protecting against AI only; user edits across one stay
  allowed.
* App snapshot shows the compound clip name.
* Tests: 4 new in `crates/alur-core/tests/timeline.rs` (compound↔expand
  round trip + render plan, locks/AI/ripple/blade, duplicates/cycles/missing,
  expand trimming + overlap refusal). `alur-core` 20 integration + 5 unit
  pass; `alur-media` 5 pass.

Belum:

* UI untuk compound/expand, copy attributes, edit isi nested di UI.
* Push & GitHub Actions (macOS/Windows) — menunggu `gh auth login` di server.
* Verifikasi di Mac/Windows nyata.

Langkah berikutnya:

1. Push `feat/nest-compound` setelah gh login, cek CI hijau di macOS dan Windows.
2. Tugas 2: version snapshots (REL-01) di alur-core + alur-app.
3. Tugas 3: relink by fingerprint (MED-02).
