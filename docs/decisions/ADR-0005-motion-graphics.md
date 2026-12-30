# ADR-0005: Motion graphics without bundling Remotion

Status: **Proposed.** Date: 2026-12-30. Chosen by Claude because it is easy to
change; it adds no licence and no cost. Reading of licences here is an
engineering reading, not legal advice.

## Decision

1. Built-in templates (title, name, subtitle, bar chart, counter) are drawn by
   Alur Studio's own text engine (`alur_media::titles`), with no new dependency.
2. Work made in Remotion, HyperFrames or any other tool comes in as a
   **transparent video**: ProRes 4444, or WebM with VP8/VP9 alpha.
3. Neither Remotion nor HyperFrames is bundled, linked or started by the app.

## Why not Remotion inside the app

* Its [licence](https://github.com/remotion-dev/remotion/blob/main/LICENSE.md)
  is free for individuals, non-profits and companies of up to 3 people, and
  needs a paid licence above that. It forbids "selling, renting, licensing,
  relicensing, or sublicensing your own derivate of Remotion". The GPL
  (ADR-0003) requires passing those rights on, so the two cannot be combined
  in one program that is given to others.
* Files that a person renders with their own Remotion are not affected.

## Alternative that would fit

[HyperFrames](https://github.com/heygen-com/hyperframes) is Apache-2.0, which
GPLv3 accepts. It needs Node.js 22.19 or newer, headless Chrome and FFmpeg on
the user's machine, and has telemetry to look into first. It is a candidate
for an optional add-on, for example when animations are made from a text
prompt. Such an add-on would hand the timeline a transparent video too, so
nothing in this decision has to be undone.

## Consequences

* Templates render in a few milliseconds per 1080p frame, work offline, and
  preview and export use the same code.
* New looks are written in Rust, not in HTML or React.
* Transparent media gets no proxy, because proxies have no transparency. Heavy
  files may play less smoothly.
* WebM alpha needs an FFmpeg with libvpx; without it such a file is shown on
  its background.
* Checked on 2026-12-30 with files rendered by Remotion (ProRes 4444, VP8) and
  HyperFrames 0.10.82 (ProRes 4444, VP9): all four are transparent where they
  should be. Remotion leaves the colour matrix untagged unless it is told
  otherwise, which shifts colours a little; render with
  `--color-space=bt709`.
