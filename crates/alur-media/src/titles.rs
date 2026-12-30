//! Subtitles, titles, name straps, charts and counters drawn over the
//! finished picture, laid out for the size that is exported so vertical
//! versions wrap by themselves. A moving text is the still one cut into
//! cells (one per word) that travel to their place, so it always ends up
//! exactly as the still one.

use ab_glyph::{Font, FontRef, Glyph, PxScale, ScaleFont};
use alur_core::model::{Motion, TextStyle};
use alur_core::motion::{chart, spoken, Number};
use alur_core::render::TextCue;
use alur_core::safe;
use std::collections::HashMap;

const SEMI: &[u8] = include_bytes!("../fonts/IBMPlexSansCondensed-SemiBold.ttf");
const BOLD: &[u8] = include_bytes!("../fonts/IBMPlexSansCondensed-Bold.ttf");

/// How dark the panel behind subtitles and names is.
const PANEL: f32 = 0.62;
const WHITE: [f32; 3] = [245.0; 3];
const DARK: f32 = 18.0;
/// Seconds a text takes to leave.
const LEAVE: f64 = 0.25;

/// One word, and the part of the overlay that belongs to it. The cells of an
/// overlay cover all of it without overlapping.
struct Cell {
    x: (usize, usize),
    y: (usize, usize),
    line: usize,
    /// right edge after each letter
    stops: Vec<usize>,
    /// size of the letters
    size: f32,
}

/// Ready to lay over a picture: how white the text is and how dark the panel.
struct Overlay {
    x: usize,
    y: usize,
    w: usize,
    ink: Vec<u8>,
    shade: Vec<u8>,
    cells: Vec<Cell>,
}

#[derive(Default)]
pub struct Titles {
    drawn: HashMap<(String, TextStyle, u32, u32, u32), Overlay>,
}

struct Line {
    text: String,
    bold: bool,
    size: f32,
}

fn width<F: Font>(font: &F, size: f32, text: &str) -> f32 {
    let f = font.as_scaled(PxScale::from(size));
    let mut last = None;
    let mut w = 0.0;
    for c in text.chars() {
        let g = f.glyph_id(c);
        if let Some(p) = last {
            w += f.kern(p, g);
        }
        w += f.h_advance(g);
        last = Some(g);
    }
    w
}

/// Break at spaces so no line is wider than `max`; a single word that is too
/// long is broken inside.
fn wrap(text: &str, max: f32, wide: impl Fn(&str) -> f32) -> Vec<String> {
    let mut out = vec![];
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let with = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if wide(&with) <= max {
                line = with;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                line.push(c);
                if line.chars().count() > 1 && wide(&line) > max {
                    line.pop();
                    out.push(std::mem::replace(&mut line, c.to_string()));
                }
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    out
}

fn fonts() -> (FontRef<'static>, FontRef<'static>) {
    let read = |font| FontRef::try_from_slice(font).expect("bundled font");
    (read(BOLD), read(SEMI))
}

struct Layout {
    lines: Vec<Line>,
    /// how wide each line is
    measured: Vec<f32>,
    base: f32,
    pad: f32,
    size: (usize, usize),
}

fn layout(cue: &TextCue, fw: u32, fh: u32) -> Option<Layout> {
    let (bold, semi) = fonts();
    let (w, h) = (fw as f32, fh as f32);
    let unit = w.min(h);
    let phone = safe::applies(fw, fh);
    let base = match cue.style {
        // read at arm's length, from a screen a few centimetres wide
        TextStyle::Caption => unit * if phone { 0.062 } else { 0.052 },
        TextStyle::Title => unit * 0.11,
        TextStyle::LowerThird => unit * 0.06,
        TextStyle::Chart => return None,
        TextStyle::Counter => unit * 0.2,
    };
    // the panel around the text has to fit in as well
    let max = if phone { w * safe::TEXT_WIDTH - base * 0.64 } else { w * if cue.style == TextStyle::LowerThird { 0.7 } else { 0.84 } };
    let mut lines: Vec<Line> = vec![];
    for (i, part) in cue.text.trim().lines().enumerate() {
        // a name is bold, what is under it smaller
        let strong = cue.style == TextStyle::Title || (cue.style != TextStyle::Caption && i == 0);
        let size = match cue.style {
            TextStyle::LowerThird if i > 0 => base * 0.68,
            TextStyle::Counter if i > 0 => base * 0.32,
            _ => base,
        };
        let fit = |t: &str| if strong { width(&bold, size, t) } else { width(&semi, size, t) };
        lines.extend(wrap(part, max, fit).into_iter().map(|text| Line { text, bold: strong, size }));
    }
    if lines.is_empty() {
        return None;
    }
    let measured: Vec<f32> = lines.iter().map(|l| if l.bold { width(&bold, l.size, &l.text) } else { width(&semi, l.size, &l.text) }).collect();
    let step = |l: &Line| l.size * 1.22;
    let tall: f32 = lines.iter().map(step).sum();
    let wide = measured.iter().cloned().fold(0.0, f32::max);
    let pad = base * 0.32;
    let (bw, bh) = ((wide + pad * 2.0).ceil() as usize, (tall + pad * 2.0).ceil() as usize);
    Some(Layout { lines, measured, base, pad, size: (bw.min(fw as usize), bh.min(fh as usize)) })
}

/// How far a name moves up for the subtitles shown during any part of it, so
/// it keeps one place from start to end. Only phone-shaped pictures need it:
/// in others a name stands above the subtitles anyway.
pub fn lift(cue: &TextCue, all: &[TextCue], w: u32, h: u32) -> u32 {
    if cue.style != TextStyle::LowerThird || !safe::applies(w, h) {
        return 0;
    }
    let said = all.iter().filter(|c| c.style == TextStyle::Caption && c.start_frame < cue.end_frame && c.end_frame > cue.start_frame);
    said.filter_map(|c| layout(c, w, h)).map(|l| l.size.1 as u32 + h / 100).max().unwrap_or(0)
}

/// `lift` pixels above its usual place.
fn draw(cue: &TextCue, fw: u32, fh: u32, lift: u32) -> Option<Overlay> {
    let Layout { lines, measured, base, pad, size: (bw, bh) } = layout(cue, fw, fh)?;
    let (bold, semi) = fonts();
    let (w, h) = (fw as f32, fh as f32);
    let phone = safe::applies(fw, fh);
    // clear of the buttons phones draw at the bottom
    let bottom = if phone { safe::TEXT_BOTTOM } else { 0.93 };
    let middle = if phone { safe::TEXT_MIDDLE } else { 0.5 };
    let (x, y) = match cue.style {
        TextStyle::Title | TextStyle::Counter | TextStyle::Chart => ((w - bw as f32) / 2.0, h * middle - bh as f32 / 2.0),
        TextStyle::Caption => ((w - bw as f32) / 2.0, h * bottom - bh as f32),
        TextStyle::LowerThird => (w * if phone { (1.0 - safe::TEXT_WIDTH) / 2.0 } else { 0.07 }, h * if phone { bottom } else { 0.75 } - bh as f32 - lift as f32),
    };
    let mut o = Overlay { x: x.max(0.0) as usize, y: y.max(0.0) as usize, w: bw, ink: vec![0; bw * bh], shade: vec![0; bw * bh], cells: vec![] };
    let mut top = pad;
    let count = lines.len();
    for (n, (l, lw)) in lines.iter().zip(&measured).enumerate() {
        let left = if cue.style == TextStyle::LowerThird { pad } else { (bw as f32 - lw) / 2.0 };
        let ends = if l.bold { put(&bold, l, left, top, &mut o) } else { put(&semi, l, left, top, &mut o) };
        let y0 = if n == 0 { 0 } else { (top as usize).min(bh) };
        top += l.size * 1.22;
        let y1 = if n + 1 == count { bh } else { (top as usize).min(bh) };
        // words meet in the middle of the space between them
        let mut x0 = 0;
        let mut stops = vec![];
        for (i, c) in l.text.chars().enumerate() {
            if c == ' ' {
                let x1 = ((ends[i - 1] + ends[i]) / 2.0) as usize;
                o.cells.push(Cell { x: (x0, x1.min(bw)), y: (y0, y1), line: n, stops: std::mem::take(&mut stops), size: l.size });
                x0 = x1.min(bw);
            } else {
                stops.push((ends[i].round() as usize).min(bw));
            }
        }
        if let Some(s) = stops.last_mut() {
            *s = bw;
        }
        o.cells.push(Cell { x: (x0, bw), y: (y0, y1), line: n, stops, size: l.size });
    }
    if matches!(cue.style, TextStyle::Title | TextStyle::Counter) {
        // no panel: a soft dark edge keeps white text readable on bright pictures
        let r = (base * 0.09).ceil() as isize;
        o.shade = spread(&o.ink, bw, bh, r);
    }
    Some(o)
}

/// Draw a line and return where each letter ends.
fn put<F: Font>(font: &F, l: &Line, left: f32, top: f32, o: &mut Overlay) -> Vec<f32> {
    let f = font.as_scaled(PxScale::from(l.size));
    let base = top + (l.size * 1.22 - f.height()) / 2.0 + f.ascent();
    let (mut x, mut last) = (left, None);
    let mut ends = vec![];
    let h = o.ink.len() / o.w;
    for c in l.text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = last {
            x += f.kern(p, id);
        }
        let g: Glyph = id.with_scale_and_position(l.size, ab_glyph::point(x, base));
        x += f.h_advance(id);
        ends.push(x);
        last = Some(id);
        if let Some(q) = font.outline_glyph(g) {
            let b = q.px_bounds();
            q.draw(|gx, gy, a| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px >= 0 && py >= 0 && (px as usize) < o.w && (py as usize) < h {
                    let i = py as usize * o.w + px as usize;
                    o.ink[i] = o.ink[i].max((a * 255.0) as u8);
                }
            });
        }
    }
    ends
}

/// Box blur twice, then stronger: a halo of about `r` pixels.
fn spread(ink: &[u8], w: usize, h: usize, r: isize) -> Vec<u8> {
    let mut a: Vec<f32> = ink.iter().map(|v| *v as f32).collect();
    for _ in 0..2 {
        for (n, m, sx, sy) in [(h, w, w, 1), (w, h, 1, w)] {
            let mut b = vec![0f32; a.len()];
            for i in 0..n {
                let mut sum = 0.0;
                for j in -r..(m as isize + r) {
                    if j + r < m as isize && j + r >= 0 {
                        sum += a[i * sx + (j + r) as usize * sy];
                    }
                    if j - r > 0 && j - r - 1 < m as isize {
                        sum -= a[i * sx + (j - r - 1) as usize * sy];
                    }
                    if j >= 0 && j < m as isize {
                        b[i * sx + j as usize * sy] = sum / (2 * r + 1) as f32;
                    }
                }
            }
            a = b;
        }
    }
    a.iter().map(|v| (v * 1.6).min(190.0) as u8).collect()
}

/// How far a cell is on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    alpha: f32,
    dx: f32,
    dy: f32,
    ink: [f32; 3],
    /// nothing to the right of this is drawn yet
    until: usize,
}

const REST: Pose = Pose { alpha: 1.0, dx: 0.0, dy: 0.0, ink: WHITE, until: usize::MAX };

/// Fast at first, then settling: 0 at 0, 1 from 1 on.
fn settle(v: f64) -> f32 {
    (1.0 - (1.0 - v.clamp(0.0, 1.0)).powi(3)) as f32
}

/// Seconds since the text came in, including the frame being shown, and the
/// length of the text. Ways in take at most half of a short text.
struct Clock {
    t: f64,
    long: f64,
}

impl Clock {
    fn new(cue: &TextCue, k: i64, fps: f64) -> Self {
        Clock { t: (k - cue.start_frame + 1) as f64 / fps, long: (cue.end_frame - cue.start_frame) as f64 / fps }
    }
    fn way(&self, from: f64, over: f64) -> f32 {
        // scaled so that a way of up to a second fits in half of the text
        let k = (self.long / 2.0).min(1.0);
        settle((self.t / k - from) / over)
    }
    fn leaving(&self, fps: f64) -> f32 {
        let over = LEAVE.min(self.long / 4.0);
        ((self.long - self.t + 1.0 / fps) / over).clamp(0.0, 1.0) as f32
    }
}

/// Where every cell is, and how much of the panel shows: strength and share
/// of its width.
fn poses(o: &Overlay, cue: &TextCue, k: i64, fps: f64) -> (Vec<Pose>, f32, f32) {
    let c = Clock::new(cue, k, fps);
    let said = cue.style == TextStyle::Caption && matches!(cue.motion, Motion::Words | Motion::Highlight);
    let letters: Vec<usize> = o.cells.iter().map(|c| c.stops.len()).collect();
    let total: usize = letters.iter().sum();
    let lines = o.cells.last().map_or(1, |c| c.line + 1) as f64;
    let words = o.cells.len() as f64;
    // subtitles follow the voice, which ends a little before the text does
    let starts: Vec<f64> = spoken(&letters).iter().map(|s| s * c.long * 0.92).collect();
    let mut before = 0;
    let mut out: Vec<Pose> = vec![];
    for (i, cell) in o.cells.iter().enumerate() {
        // the last line or word starts at 0.45 at the latest
        let line = cell.line as f64 * (0.45 / lines).min(0.1);
        out.push(match cue.motion {
            Motion::None | Motion::Grow => REST,
            Motion::Fade => Pose { alpha: c.way(0.0, 0.6), ..REST },
            Motion::Rise => {
                let p = c.way(line, 0.55);
                Pose { alpha: p, dy: (1.0 - p) * cell.size * 0.6, ..REST }
            }
            Motion::Slide => {
                let p = c.way(0.1 + line, 0.45);
                Pose { alpha: p, dx: (p - 1.0) * cell.size * 1.2, ..REST }
            }
            Motion::Type => {
                // 22 letters a second, or faster to be done at 60 %
                let speed = (total as f64 / (c.long * 0.6)).max(22.0);
                let n = ((c.t * speed).ceil() as usize).saturating_sub(before).min(cell.stops.len());
                before += cell.stops.len();
                let until = if n == cell.stops.len() { usize::MAX } else { n.checked_sub(1).map_or(0, |i| cell.stops[i]) };
                Pose { until, ..REST }
            }
            Motion::Words => {
                let p = if said { settle((c.t - starts[i]) / 0.2) } else { c.way(i as f64 * (0.6 / words).min(0.12), 0.35) };
                Pose { alpha: p, dy: (1.0 - p) * cell.size * 0.25, ..REST }
            }
            Motion::Highlight => {
                let now = c.t > starts[i] && starts.get(i + 1).is_none_or(|n| c.t <= *n) && (i + 1 < o.cells.len() || c.t <= c.long * 0.92);
                Pose { ink: if now { cue.accent.map(|v| v as f32) } else { WHITE }, ..REST }
            }
        });
    }
    let (mut panel, mut wide) = (1.0, 1.0);
    match cue.motion {
        Motion::Slide => wide = c.way(0.0, 0.4),
        Motion::None => {}
        _ if !said => panel = c.way(0.0, 0.3),
        _ => {}
    }
    // subtitles that follow the voice come one after the other: no blinking
    if cue.motion != Motion::None && !said {
        let left = c.leaving(fps);
        panel *= left;
        for p in out.iter_mut() {
            p.alpha *= left;
        }
    }
    (out, panel, wide)
}

fn lay(p: &mut [u8], shade: f32, alpha: f32, ink: [f32; 3]) {
    for (v, ink) in p.iter_mut().zip(ink) {
        let under = *v as f32 * (1.0 - shade) + DARK * shade;
        *v = (under + (ink - under) * alpha + 0.5) as u8;
    }
}

/// One cell, moved by a part of a pixel if need be.
fn stamp(rgba: &mut [u8], (w, h): (usize, usize), o: &Overlay, c: &Cell, p: &Pose, halo: bool) {
    let right = c.x.1.min(p.until.max(c.x.0));
    if p.alpha <= 0.0 || right == c.x.0 {
        return;
    }
    let (fx, fy) = (p.dx.floor(), p.dy.floor());
    let (tx, ty) = (p.dx - fx, p.dy - fy);
    let get = |v: &[u8], x: isize, y: isize| {
        let inside = x >= c.x.0 as isize && x < right as isize && y >= c.y.0 as isize && y < c.y.1 as isize;
        if inside { v[y as usize * o.w + x as usize] as f32 / 255.0 } else { 0.0 }
    };
    let at = |v: &[u8], x: isize, y: isize| {
        if tx == 0.0 && ty == 0.0 {
            return get(v, x, y);
        }
        let row = |y| get(v, x, y) * (1.0 - tx) + get(v, x - 1, y) * tx;
        row(y) * (1.0 - ty) + row(y - 1) * ty
    };
    for y in c.y.0 as isize..c.y.1 as isize + (ty > 0.0) as isize {
        let py = y + o.y as isize + fy as isize;
        if py < 0 || py >= h as isize {
            continue;
        }
        for x in c.x.0 as isize..right as isize + (tx > 0.0) as isize {
            let px = x + o.x as isize + fx as isize;
            // a word on its way stays inside its panel
            let outside = !halo && (px < o.x as isize || px >= (o.x + o.w) as isize);
            if px < 0 || px >= w as isize || outside {
                continue;
            }
            let (a, s) = (at(&o.ink, x, y) * p.alpha, if halo { at(&o.shade, x, y) * p.alpha } else { 0.0 });
            if a > 0.0 || s > 0.0 {
                lay(&mut rgba[(py as usize * w + px as usize) * 4..][..3], s, a, p.ink);
            }
        }
    }
}

fn fill(rgba: &mut [u8], (w, h): (usize, usize), x: (f32, f32), y: (f32, f32), shade: f32, alpha: f32, ink: [f32; 3]) {
    // edges between two pixels are drawn as strong as the part they cover
    let cover = |i: usize, r: (f32, f32)| (r.1.min(i as f32 + 1.0) - r.0.max(i as f32)).clamp(0.0, 1.0);
    for py in y.0.max(0.0) as usize..(y.1.max(0.0).ceil() as usize).min(h) {
        for px in x.0.max(0.0) as usize..(x.1.max(0.0).ceil() as usize).min(w) {
            let c = cover(px, x) * cover(py, y);
            lay(&mut rgba[(py * w + px) * 4..][..3], shade * c, alpha * c, ink);
        }
    }
}

/// A line of text on its own, `x` from the left or, if `right`, to the right.
#[allow(clippy::too_many_arguments)]
fn write(rgba: &mut [u8], to: (usize, usize), text: &str, bold: bool, size: f32, x: f32, y: f32, right: bool, alpha: f32) {
    let font = FontRef::try_from_slice(if bold { BOLD } else { SEMI }).expect("bundled font");
    let w = width(&font, size, text).ceil();
    let bw = w as usize + 2;
    let bh = (size * 1.22).ceil() as usize;
    let mut o = Overlay { x: (if right { x - w } else { x }).max(0.0).round() as usize, y: y.max(0.0).round() as usize, w: bw, ink: vec![0; bw * bh], shade: vec![], cells: vec![] };
    put(&font, &Line { text: text.into(), bold, size }, 1.0, 0.0, &mut o);
    let cell = Cell { x: (0, bw), y: (0, bh), line: 0, stops: vec![], size };
    stamp(rgba, to, &o, &cell, &Pose { alpha, ..REST }, false);
}

/// Cut `text` with an ellipsis so that it is at most `max` wide.
fn shorten(text: &str, size: f32, max: f32) -> String {
    let font = FontRef::try_from_slice(SEMI).expect("bundled font");
    let mut t = text.to_string();
    while width(&font, size, &t) > max && t.pop().is_some() {
        let cut = t.trim_end_matches(['\u{2026}', ' ']).len();
        t.truncate(cut);
        if t.is_empty() {
            break;
        }
        t.push('\u{2026}');
        if width(&font, size, &t) > max {
            t.pop();
        }
    }
    t
}

/// Label and value above each bar: it reads the same in every ratio.
fn draw_chart(rgba: &mut [u8], w: u32, h: u32, cue: &TextCue, k: i64, fps: f64) {
    let Ok(c) = chart(&cue.text) else { return };
    let grow = cue.motion != Motion::None;
    let clock = Clock::new(cue, k, fps);
    let (wf, hf) = (w as f32, h as f32);
    let unit = wf.min(hf);
    let rows = c.rows.len() as f32;
    // heights in units of the letter size, so many rows shrink together
    let (pad, head, row) = (0.9, if c.heading.is_some() { 2.1 } else { 0.0 }, 2.25);
    let tall = pad * 2.0 + head + row * rows - 0.4;
    let size = (unit * 0.05).min(hf * if safe::applies(w, h) { 0.48 } else { 0.8 } / tall);
    let phone = safe::applies(w, h);
    let wide = (unit * 1.2).min(wf * if phone { safe::TEXT_WIDTH } else { 0.86 });
    let middle = if phone { safe::TEXT_MIDDLE } else { 0.5 };
    let (x0, y0) = ((wf - wide) / 2.0, (hf * middle - tall * size / 2.0).max(0.0));
    let left = if grow { clock.leaving(fps) } else { 1.0 };
    let show = if grow { clock.way(0.0, 0.3) * left } else { 1.0 };
    let to = (w as usize, h as usize);
    fill(rgba, to, (x0, x0 + wide), (y0, y0 + tall * size), PANEL * show, 0.0, WHITE);
    let (a, b) = (x0 + pad * size, x0 + wide - pad * size);
    let mut y = y0 + pad * size;
    if let Some(t) = &c.heading {
        write(rgba, to, &shorten(t, size * 1.25, (b - a) * 0.95), true, size * 1.25, a, y, false, show);
        y += head * size;
    }
    let most = c.rows.iter().map(|r| r.1.value).fold(0.0, f64::max);
    for (i, (label, n)) in c.rows.iter().enumerate() {
        let from = 0.1 + i as f64 * (0.4 / rows as f64).min(0.12);
        let (p, seen) = if grow { (clock.way(from, 0.9), clock.way(from, 0.3) * left) } else { (1.0, 1.0) };
        // the last step to a round number is not left to rounding
        let value = n.at(if p > 0.9995 { 1.0 } else { p as f64 });
        let bold = FontRef::try_from_slice(BOLD).expect("bundled font");
        let room = b - a - width(&bold, size, &n.at(1.0)) - size;
        write(rgba, to, &shorten(label, size, room), false, size, a, y, false, seen);
        write(rgba, to, &value, true, size, b, y, true, seen);
        let (top, len) = (y + size * 1.3, (b - a) * p * if most > 0.0 { (n.value / most) as f32 } else { 0.0 });
        fill(rgba, to, (a, b), (top, top + size * 0.42), 0.0, 0.16 * seen, WHITE);
        fill(rgba, to, (a, a + len), (top, top + size * 0.42), 0.0, seen, cue.accent.map(|v| v as f32));
        y += row * size;
    }
}

/// The first line of a counter with the number as far as it has counted.
fn counted(text: &str, share: f64) -> String {
    let text = text.trim();
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    match Number::read(first) {
        Some(n) => format!("{}\n{rest}", n.at(share)),
        None => text.into(),
    }
}

impl Titles {
    fn overlay(&mut self, cue: &TextCue, w: u32, h: u32, lift: u32) -> Option<&Overlay> {
        let key = (cue.text.clone(), cue.style, w, h, lift);
        if !self.drawn.contains_key(&key) {
            if self.drawn.len() > 32 {
                self.drawn.clear();
            }
            self.drawn.insert(key.clone(), draw(cue, w, h, lift)?);
        }
        self.drawn.get(&key)
    }

    /// Draw `cue` as it is on timeline frame `k`, `lift` pixels higher.
    pub fn draw(&mut self, rgba: &mut [u8], (w, h): (u32, u32), cue: &TextCue, lift: u32, k: i64, fps: f64) {
        if cue.style == TextStyle::Chart {
            return draw_chart(rgba, w, h, cue, k, fps);
        }
        let to = (w as usize, h as usize);
        if cue.style == TextStyle::Counter {
            let c = Clock::new(cue, k, fps);
            let (share, alpha) = if cue.motion == Motion::None { (1.0, 1.0) } else { (c.way(0.0, 1.4), c.way(0.0, 0.3) * c.leaving(fps)) };
            let text = if share > 0.9995 { cue.text.trim().into() } else { counted(&cue.text, share as f64) };
            let Some(o) = self.overlay(&TextCue { text, ..cue.clone() }, w, h, 0) else { return };
            for cell in &o.cells {
                stamp(rgba, to, o, cell, &Pose { alpha, ..REST }, true);
            }
            return;
        }
        let Some(o) = self.overlay(cue, w, h, lift) else { return };
        let (poses, panel, wide) = poses(o, cue, k, fps);
        let halo = cue.style == TextStyle::Title;
        if !halo {
            let (x, y) = (o.x as f32, o.y as f32);
            let tall = (o.ink.len() / o.w) as f32;
            fill(rgba, to, (x, x + o.w as f32 * wide), (y, y + tall), panel * (PANEL * 255.0).floor() / 255.0, 0.0, WHITE);
        }
        for (cell, p) in o.cells.iter().zip(&poses) {
            stamp(rgba, to, o, cell, p, halo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alur_core::model::ACCENT;

    fn cue(text: &str, style: TextStyle) -> TextCue {
        TextCue { start_frame: 0, end_frame: 10, text: text.into(), style, motion: Motion::None, accent: ACCENT }
    }

    #[test]
    fn text_stays_inside_every_shape_of_frame() {
        let long = "Nelayan berangkat sebelum subuh dan pulang ketika pasar sudah hampir tutup";
        for style in [TextStyle::Caption, TextStyle::Title, TextStyle::LowerThird] {
            for (w, h) in [(1920, 1080), (1080, 1920), (480, 270)] {
                let o = draw(&cue(long, style), w, h, 0).unwrap();
                assert!(o.x + o.w <= w as usize && o.y + o.ink.len() / o.w <= h as usize, "{style:?} {w}x{h}");
                assert!(o.ink.iter().any(|v| *v > 200));
                // nothing is cut at the sides of the block
                assert!(o.ink.chunks(o.w).all(|r| r[0] == 0 && r[o.w - 1] == 0), "{style:?} {w}x{h}");
            }
        }
        assert!(draw(&cue("  ", TextStyle::Title), 640, 360, 0).is_none());
    }

    #[test]
    fn text_on_a_phone_is_clear_of_the_buttons_of_every_app() {
        let long = "Nelayan berangkat sebelum subuh dan pulang ketika pasar";
        for style in [TextStyle::Caption, TextStyle::Title, TextStyle::LowerThird, TextStyle::Counter] {
            let text = if style == TextStyle::Counter { "1.250.000\nliter solar" } else { long };
            let o = draw(&cue(text, style), 1080, 1920, 0).unwrap();
            let (r, b) = (o.x + o.w, o.y + o.ink.len() / o.w);
            for a in safe::AREAS {
                let right = a.right.max(a.column.map_or(0.0, |c| c.0));
                assert!(o.x as f32 >= a.left * 1080.0 - 1.0 && r as f32 <= (1.0 - right) * 1080.0 + 1.0, "{style:?} {}: {} to {r}", a.id, o.x);
                assert!(o.y as f32 >= a.top * 1920.0 && b as f32 <= (1.0 - a.bottom) * 1920.0 + 1.0, "{style:?} {}: {} to {b}", a.id, o.y);
            }
        }
    }

    #[test]
    fn a_name_in_a_tall_picture_leaves_the_face_free_and_makes_room_for_subtitles() {
        let (w, h) = (1080, 1920);
        let name = TextCue { start_frame: 20, end_frame: 60, ..cue("Rina\nNelayan", TextStyle::LowerThird) };
        let place = |lift| {
            let o = draw(&name, w, h, lift).unwrap();
            (o.y, o.y + o.ink.len() / o.w)
        };
        let (top, bottom) = place(lift(&name, std::slice::from_ref(&name), w, h));
        assert!(top as f32 > h as f32 * 0.54 && bottom as f32 > h as f32 * 0.64, "{top} to {bottom}");
        let said = |start_frame, end_frame, text: &str| TextCue { start_frame, end_frame, ..cue(text, TextStyle::Caption) };
        // one place for as long as the name shows, above the tallest of them
        let long = said(50, 80, "Nelayan berangkat sebelum subuh dan pulang ketika pasar");
        let up = lift(&name, &[said(0, 30, "Halo"), long.clone()], w, h);
        assert!(place(up).1 <= draw(&long, w, h, 0).unwrap().y);
        assert_eq!(lift(&name, &[said(0, 20, "Halo"), said(60, 90, "Halo")], w, h), 0, "not at the same time");
        assert_eq!((lift(&long, &[name.clone()], w, h), lift(&name, &[long], 1920, 1080)), (0, 0));
    }

    #[test]
    fn a_word_without_spaces_is_broken() {
        let lines = wrap("aaaaaaaaaa bb", 4.0, |s| s.chars().count() as f32);
        assert_eq!(lines, ["aaaa", "aaaa", "aa", "bb"]);
    }

    #[test]
    fn drawing_changes_only_the_block() {
        let mut px = [200u8, 120, 40, 255].repeat(640 * 360);
        Titles::default().draw(&mut px, (640, 360), &cue("Halo", TextStyle::Caption), 0, 0, 25.0);
        assert_eq!(px[..3], [200, 120, 40]);
        let row = |y: usize| &px[y * 640 * 4..(y + 1) * 640 * 4];
        assert!((300..340).any(|y| row(y).chunks(4).any(|p| p[0] > 230 && p[2] > 230)));
        assert!((300..340).any(|y| row(y).chunks(4).any(|p| p[0] < 100)));
    }

    fn shown(text: &str, style: TextStyle, motion: Motion, k: i64, (w, h): (u32, u32)) -> Vec<u8> {
        let mut px = [90u8, 120, 60, 255].repeat((w * h) as usize);
        let c = TextCue { end_frame: 100, motion, ..cue(text, style) };
        Titles::default().draw(&mut px, (w, h), &c, 0, k, 25.0);
        px
    }

    const MOTIONS: [Motion; 6] = [Motion::Fade, Motion::Rise, Motion::Slide, Motion::Type, Motion::Words, Motion::Highlight];

    #[test]
    fn every_motion_ends_as_the_still_text_and_leaves_nothing_behind() {
        let text = "Nelayan pagi di pelabuhan\nBerangkat sebelum subuh";
        for style in [TextStyle::Caption, TextStyle::Title, TextStyle::LowerThird] {
            for size in [(640, 360), (360, 640)] {
                let still = shown(text, style, Motion::None, 0, size);
                for m in MOTIONS {
                    // subtitles that follow the voice are done at the end only
                    let k = if style == TextStyle::Caption { 93 } else { 60 };
                    if m != Motion::Highlight || style == TextStyle::Caption {
                        assert_eq!(shown(text, style, m, k, size), still, "{style:?} {m:?} {size:?}");
                    }
                    assert_ne!(shown(text, style, m, 1, size), still, "{style:?} {m:?} moves");
                }
            }
        }
        for (style, text) in [(TextStyle::Chart, "Kota\nJakarta: 45%\nBandung: 30%"), (TextStyle::Counter, "Rp 1.250.000\nterkumpul")] {
            let still = shown(text, style, Motion::None, 0, (640, 360));
            assert_eq!(shown(text, style, Motion::Grow, 60, (640, 360)), still, "{style:?}");
            assert_ne!(shown(text, style, Motion::Grow, 5, (640, 360)), still, "{style:?}");
        }
    }

    #[test]
    fn cells_cover_the_block_once() {
        for style in [TextStyle::Caption, TextStyle::Title, TextStyle::LowerThird, TextStyle::Counter] {
            let o = draw(&cue("Satu dua tiga empat lima enam tujuh delapan\nsembilan", style), 360, 640, 0).unwrap();
            let mut seen = vec![0; o.ink.len()];
            for c in &o.cells {
                for y in c.y.0..c.y.1 {
                    for x in c.x.0..c.x.1 {
                        seen[y * o.w + x] += 1;
                    }
                }
            }
            assert!(seen.iter().all(|n| *n == 1), "{style:?}");
        }
    }

    #[test]
    fn very_short_and_very_long_texts_do_not_break() {
        for style in [TextStyle::Caption, TextStyle::Title, TextStyle::LowerThird, TextStyle::Chart, TextStyle::Counter] {
            for text in ["9", "A: 1", &"panjangsekalitanpaspasi".repeat(20), &"Nama kota yang sangat panjang: 123.456.789\n".repeat(8)] {
                for m in MOTIONS.iter().chain([&Motion::Grow]) {
                    let mut px = vec![0u8; 128 * 72 * 4];
                    let c = TextCue { end_frame: 1, motion: *m, ..cue(text, style) };
                    Titles::default().draw(&mut px, (128, 72), &c, 0, 0, 25.0);
                }
            }
        }
    }

    #[test]
    fn longer_bars_for_larger_values_in_the_chosen_colour() {
        let px = shown("A: 40\nB: 20\nC: 0", TextStyle::Chart, Motion::Grow, 60, (640, 360));
        let mut rows: Vec<usize> = px.chunks(640 * 4).map(|r| r.chunks(4).filter(|p| p[..3] == ACCENT).count()).filter(|n| *n > 0).collect();
        rows.dedup();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows[0].abs_diff(rows[1] * 2) <= 2, "{rows:?}");
    }
}
