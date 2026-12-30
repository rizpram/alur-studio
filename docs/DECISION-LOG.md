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
| 2026-12-08 | Shell Tauri 2; viewer on a native wgpu surface under a transparent webview (macOS/Windows) | ADR-0002 |
| 2026-12-09 | Licence: GPL. FFmpeg GPL build with libx264; Alur Studio under GPL-3.0-or-later (product owner chose option 2) | ADR-0003 |
| 2026-12-29 | UI direction: large dense timeline, neutral dark grey (product owner chose from three mockups) | `DESIGN.md` |
| 2026-12-30 | Story, Multicam, Color, Mix and Deliver layouts drawn by Claude in the same direction; not yet reviewed screen by screen by the product owner | `DESIGN.md`, `docs/design/` |
| 2026-12-30 | Target look sent by the product owner replaces the grey and amber direction: six-screen board, purple accent, teal playhead, splash screen and logo | `DESIGN.md` |
| 2026-12-30 | Installers: NSIS per user (no administrator) on Windows with FFmpeg 8.1 from a dated BtbN build; `.dmg` on Mac with Homebrew's FFmpeg, so macOS 15 or newer; unsigned until there are certificates; Actions artifacts only | `.github/workflows/package.yml` |

## Open (need the product owner or real devices)
- Minimum macOS/Windows versions; Legion GPU/driver; representative footage.
- Second AI provider; review-link hosting and its cost.
