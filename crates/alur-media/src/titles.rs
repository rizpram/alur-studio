//! Subtitles, titles and name straps drawn over the finished picture, laid
//! out for the size that is exported so vertical versions wrap by themselves.

use ab_glyph::{Font, FontRef, Glyph, PxScale, ScaleFont};
use alur_core::model::TextStyle;
use alur_core::render::TextCue;
use std::collections::HashMap;

const SEMI: &[u8] = include_bytes!("../fonts/IBMPlexSansCondensed-SemiBold.ttf");
const BOLD: &[u8] = include_bytes!("../fonts/IBMPlexSansCondensed-Bold.ttf");

/// How dark the panel behind subtitles and names is.
const PANEL: f32 = 0.62;

/// Ready to lay over a picture: how white the text is and how dark the panel.
struct Overlay {
    x: usize,
    y: usize,
    w: usize,
    ink: Vec<u8>,
    shade: Vec<u8>,
}

#[derive(Default)]
pub struct Titles {
    drawn: HashMap<(String, TextStyle, u32, u32), Overlay>,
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

fn draw(cue: &TextCue, fw: u32, fh: u32) -> Option<Overlay> {
    let semi = FontRef::try_from_slice(SEMI).expect("bundled font");
    let bold = FontRef::try_from_slice(BOLD).expect("bundled font");
    let (w, h) = (fw as f32, fh as f32);
    let unit = w.min(h);
    let base = match cue.style {
        TextStyle::Caption => unit * 0.052,
        TextStyle::Title => unit * 0.11,
        TextStyle::LowerThird => unit * 0.06,
    };
    let max = w * if cue.style == TextStyle::LowerThird { 0.7 } else { 0.84 };
    let mut lines: Vec<Line> = vec![];
    for (i, part) in cue.text.trim().lines().enumerate() {
        // a name is bold, what is under it smaller
        let strong = cue.style == TextStyle::Title || (cue.style == TextStyle::LowerThird && i == 0);
        let size = if cue.style == TextStyle::LowerThird && i > 0 { base * 0.68 } else { base };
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
    let (bw, bh) = (bw.min(fw as usize), bh.min(fh as usize));
    // clear of the buttons phones draw at the bottom; a name stays above two
    // lines of subtitle
    let bottom = if h > w { 0.78 } else { 0.93 };
    let (x, y) = match cue.style {
        TextStyle::Title => ((w - bw as f32) / 2.0, (h - bh as f32) / 2.0),
        TextStyle::Caption => ((w - bw as f32) / 2.0, h * bottom - bh as f32),
        TextStyle::LowerThird => (w * 0.07, h * if h > w { 0.66 } else { 0.75 } - bh as f32),
    };
    let mut o = Overlay { x: x.max(0.0) as usize, y: y.max(0.0) as usize, w: bw, ink: vec![0; bw * bh], shade: vec![0; bw * bh] };
    let mut top = pad;
    for (l, lw) in lines.iter().zip(&measured) {
        let left = if cue.style == TextStyle::LowerThird { pad } else { (bw as f32 - lw) / 2.0 };
        if l.bold {
            put(&bold, l, left, top, &mut o);
        } else {
            put(&semi, l, left, top, &mut o);
        }
        top += step(l);
    }
    if cue.style == TextStyle::Title {
        // no panel: a soft dark edge keeps white text readable on bright pictures
        let r = (base * 0.09).ceil() as isize;
        o.shade = spread(&o.ink, bw, bh, r);
    } else {
        o.shade.fill((PANEL * 255.0) as u8);
    }
    Some(o)
}

fn put<F: Font>(font: &F, l: &Line, left: f32, top: f32, o: &mut Overlay) {
    let f = font.as_scaled(PxScale::from(l.size));
    let base = top + (l.size * 1.22 - f.height()) / 2.0 + f.ascent();
    let (mut x, mut last) = (left, None);
    let h = o.ink.len() / o.w;
    for c in l.text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = last {
            x += f.kern(p, id);
        }
        let g: Glyph = id.with_scale_and_position(l.size, ab_glyph::point(x, base));
        x += f.h_advance(id);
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

impl Titles {
    pub fn draw(&mut self, rgba: &mut [u8], w: u32, h: u32, cue: &TextCue) {
        let key = (cue.text.clone(), cue.style, w, h);
        if !self.drawn.contains_key(&key) {
            if self.drawn.len() > 32 {
                self.drawn.clear();
            }
            let Some(o) = draw(cue, w, h) else { return };
            self.drawn.insert(key.clone(), o);
        }
        let o = &self.drawn[&key];
        for (row, (ink, shade)) in o.ink.chunks(o.w).zip(o.shade.chunks(o.w)).enumerate() {
            let y = o.y + row;
            if y >= h as usize {
                break;
            }
            for (i, (a, s)) in ink.iter().zip(shade).enumerate() {
                let x = o.x + i;
                if x >= w as usize {
                    break;
                }
                let p = &mut rgba[(y * w as usize + x) * 4..][..3];
                let (a, s) = (*a as f32 / 255.0, *s as f32 / 255.0);
                for v in p {
                    let under = *v as f32 * (1.0 - s) + 18.0 * s;
                    *v = (under + (245.0 - under) * a + 0.5) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(text: &str, style: TextStyle) -> TextCue {
        TextCue { start_frame: 0, end_frame: 10, text: text.into(), style }
    }

    #[test]
    fn text_stays_inside_every_shape_of_frame() {
        let long = "Nelayan berangkat sebelum subuh dan pulang ketika pasar sudah hampir tutup";
        for style in [TextStyle::Caption, TextStyle::Title, TextStyle::LowerThird] {
            for (w, h) in [(1920, 1080), (1080, 1920), (480, 270)] {
                let o = draw(&cue(long, style), w, h).unwrap();
                assert!(o.x + o.w <= w as usize && o.y + o.ink.len() / o.w <= h as usize, "{style:?} {w}x{h}");
                assert!(o.ink.iter().any(|v| *v > 200));
                // nothing is cut at the sides of the block
                assert!(o.ink.chunks(o.w).all(|r| r[0] == 0 && r[o.w - 1] == 0), "{style:?} {w}x{h}");
            }
        }
        assert!(draw(&cue("  ", TextStyle::Title), 640, 360).is_none());
    }

    #[test]
    fn a_word_without_spaces_is_broken() {
        let lines = wrap("aaaaaaaaaa bb", 4.0, |s| s.chars().count() as f32);
        assert_eq!(lines, ["aaaa", "aaaa", "aa", "bb"]);
    }

    #[test]
    fn drawing_changes_only_the_block() {
        let mut px = [200u8, 120, 40, 255].repeat(640 * 360);
        Titles::default().draw(&mut px, 640, 360, &cue("Halo", TextStyle::Caption));
        assert_eq!(px[..3], [200, 120, 40]);
        let row = |y: usize| &px[y * 640 * 4..(y + 1) * 640 * 4];
        assert!((300..340).any(|y| row(y).chunks(4).any(|p| p[0] > 230 && p[2] > 230)));
        assert!((300..340).any(|y| row(y).chunks(4).any(|p| p[0] < 100)));
    }
}
