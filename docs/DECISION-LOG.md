# Decision log

## Locked by the product owner (handover, 2026-12-08)
- Name Alur Studio, assistant Alur AI, tagline "Dari naskah ke cerita."
- macOS Apple Silicon + Windows x64 both required at first release; Mac Intel next.
- Reference devices: Mac mini M2 8 GB; Lenovo Legion Ryzen 7 5800H 32 GB.
- Whole blueprint is v1.0 scope; alpha/beta are internal builds.
- Own repository; OpenCut is not a base.
- Git setup/update + per-platform installers.
- ≥2 working AI connections, Gemini first, models chosen per task, no hard-coded model ids.
- Media processing local; AI not in the playback path.

## Engineering decisions (this repo)
| Date | Decision | Record |
|---|---|---|
| 2026-12-08 | Rust core + FFmpeg libraries (dynamic, LGPL build for shipping) as engine | ADR-0001 |
| 2026-12-08 | MJPEG 720p default proxy, ProRes Proxy alternate (re-check on M2) | ADR-0001 |
| 2026-12-08 | MLT kept as fallback engine (passed same accuracy test) | ADR-0001 |
| 2026-12-08 | Undo restores content but revision always increases (old AI proposals become stale) | `history.rs` |
| 2026-12-08 | Split pieces get deterministic ids (UUIDv5) so journal replay is exact | `edit.rs` |
| 2026-12-08 | Ripple edits that would desync a locked track are refused, not partially applied | `edit.rs` |
| 2026-12-08 | Linked clips must share a range; single-track edits that break that unlink the pieces | `edit.rs` |

## Open (need the product owner or real devices)
- Licence model: LGPL-only with OS H.264 encoders, or GPL app (allows libx264).
- Shell: Tauri 2 vs Qt 6 (needs native-viewer spike on Mac and Windows).
- Remote repository location/visibility.
- Minimum macOS/Windows versions; Legion GPU/driver; representative footage.
- Second AI provider; review-link hosting and its cost.
