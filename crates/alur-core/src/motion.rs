//! Moving texts: which motion suits which style, when each word is said,
//! the numbers in charts and counters, and motion for a whole timeline.
//! Drawing is in `alur_media::titles`.

use crate::model::{Motion, Sequence, Subtitle, TextStyle};
use crate::time::{Rational, TimeRange};

impl TextStyle {
    pub fn motions(self) -> &'static [Motion] {
        use Motion::*;
        match self {
            TextStyle::Chart | TextStyle::Counter => &[None, Grow],
            _ => &[None, Fade, Rise, Slide, Type, Words, Highlight],
        }
    }

    /// What a text of this style gets when nobody chose.
    pub fn usual_motion(self) -> Motion {
        match self {
            TextStyle::Caption => Motion::Highlight,
            TextStyle::Title => Motion::Rise,
            TextStyle::LowerThird => Motion::Slide,
            TextStyle::Chart | TextStyle::Counter => Motion::Grow,
        }
    }
}

/// Start of each word as a share of the cue, by its length in letters. An
/// estimate: the project does not store when each word is said.
pub fn spoken(letters: &[usize]) -> Vec<f64> {
    let total: usize = letters.iter().map(|n| n + 1).sum();
    let mut at = 0;
    letters
        .iter()
        .map(|n| {
            let s = at as f64 / total as f64;
            at += n + 1;
            s
        })
        .collect()
}

/// A number inside a text, written again with another value the same way.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    before: String,
    after: String,
    pub value: f64,
    decimals: usize,
    decimal_mark: char,
    /// mark between thousands
    group: Option<char>,
}

impl Number {
    /// The last number in `s`. `1.250.000` and `1,250` have thousands,
    /// `12,5` and `12.5` decimals.
    pub fn read(s: &str) -> Option<Number> {
        let end = s.rfind(|c: char| c.is_ascii_digit())? + 1;
        let start = s[..end].rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).map_or(0, |i| i + s[i..].chars().next().unwrap().len_utf8());
        let start = start + s[start..end].find(|c: char| c.is_ascii_digit())?;
        let digits = &s[start..end];
        if s[..start].ends_with(['-', '\u{2212}']) || digits.len() > 18 {
            return None;
        }
        let mark = digits.rfind(['.', ',']);
        let last = mark.map(|i| digits.as_bytes()[i] as char);
        let other = |c: char| if c == '.' { ',' } else { '.' };
        let thousands = |t: &str, c: char| {
            let mut p = t.split(c);
            let first = p.next().unwrap_or("");
            (1..=3).contains(&first.len()) && first != "0" && p.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
        };
        let (whole, part, group, decimal_mark) = match (mark, last) {
            (Some(_), Some(c)) if thousands(digits, c) => (digits, "", Some(c), other(c)),
            (Some(i), Some(c)) => {
                let w = &digits[..i];
                let g = other(c);
                if w.contains(c) || (w.contains(g) && !thousands(w, g)) {
                    return None;
                }
                (w, &digits[i + 1..], w.contains(g).then_some(g), c)
            }
            _ => (digits, "", None, ','),
        };
        let plain: String = whole.chars().filter(|c| c.is_ascii_digit()).collect();
        Some(Number {
            before: s[..start].into(),
            after: s[end..].into(),
            value: format!("{plain}.{part}0").parse().ok()?,
            decimals: part.len(),
            decimal_mark,
            group,
        })
    }

    /// The text with `share` (0..1) of the value in it.
    pub fn at(&self, share: f64) -> String {
        let n = format!("{:.*}", self.decimals, self.value * share);
        let (whole, part) = n.split_once('.').unwrap_or((&n, ""));
        let mut out = self.before.clone();
        for (i, c) in whole.chars().enumerate() {
            if let Some(g) = self.group.filter(|_| i > 0 && (whole.len() - i) % 3 == 0) {
                out.push(g);
            }
            out.push(c);
        }
        if !part.is_empty() {
            out.push(self.decimal_mark);
            out += part;
        }
        out + &self.after
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub heading: Option<String>,
    pub rows: Vec<(String, Number)>,
}

pub const MAX_ROWS: usize = 8;

/// Read `Label: 45%` lines; a first line without a colon is the heading.
/// `Err` is the number of the first line (from 1) that has no value, or 0
/// when there are no rows or more than `MAX_ROWS`.
pub fn chart(text: &str) -> Result<Chart, usize> {
    let mut out = Chart { heading: None, rows: vec![] };
    for (i, l) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let row = l.rsplit_once(':').and_then(|(a, b)| Some((a.trim().to_string(), Number::read(b.trim())?)));
        match row {
            Some(r) => out.rows.push(r),
            None if out.rows.is_empty() && out.heading.is_none() => out.heading = Some(l.trim().trim_end_matches(':').into()),
            None => return Err(i + 1),
        }
    }
    if (1..=MAX_ROWS).contains(&out.rows.len()) {
        Ok(out)
    } else {
        Err(0)
    }
}

/// Texts of a timeline after motion was added by itself.
pub struct Auto {
    pub texts: Vec<Subtitle>,
    pub moved: usize,
    pub titles: usize,
}

/// Give every still text its usual motion (`moving`) and every story
/// section without a title at its start one that comes in (`titles`).
/// Texts that already move keep what was chosen for them.
pub fn auto(seq: &Sequence, moving: bool, titles: bool) -> Auto {
    let mut out = Auto { texts: seq.subtitles.clone(), moved: 0, titles: 0 };
    if moving {
        for t in out.texts.iter_mut().filter(|t| t.motion == Motion::None) {
            t.motion = t.style.usual_motion();
            out.moved += 1;
        }
    }
    if titles {
        let end = seq.duration();
        for (i, b) in seq.story.iter().enumerate() {
            let next = seq.story.get(i + 1).map_or(end, |n| n.time).min(end);
            let range = TimeRange::from_bounds(b.time, next.min(b.time + Rational::int(3)).max(b.time));
            let taken = |t: &Subtitle| t.style != TextStyle::Caption && t.style != TextStyle::LowerThird && t.range.start < range.end() && t.range.end() > range.start;
            if b.title.trim().is_empty() || range.duration < Rational::int(1) || out.texts.iter().any(taken) {
                continue;
            }
            out.texts.push(Subtitle { motion: Motion::Rise, ..Subtitle::still(range, b.title.trim().into(), TextStyle::Title) });
            out.titles += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_back_the_way_they_were() {
        for (s, v) in [("45", 45.0), ("45%", 45.0), ("Rp 1.250.000", 1_250_000.0), ("1,250 orang", 1250.0), ("12,5 juta", 12.5), ("3.5x", 3.5), ("1.234,75", 1234.75), ("0.125", 0.125), ("007", 7.0)] {
            let n = Number::read(s).unwrap();
            assert_eq!(n.value, v, "{s}");
            if s != "007" {
                assert_eq!(n.at(1.0), s);
            }
        }
        let n = Number::read("Rp 1.250.000").unwrap();
        assert_eq!((n.at(0.0), n.at(0.5)), ("Rp 0".into(), "Rp 625.000".into()));
        for s in ["", "tidak ada", "-4", "1.2.3", "1,2,3"] {
            assert!(Number::read(s).is_none(), "{s}");
        }
    }

    #[test]
    fn chart_rows_need_a_number() {
        let c = chart("Penonton per kota\nJakarta: 45%\n\nBandung barat: 30%").unwrap();
        assert_eq!(c.heading.as_deref(), Some("Penonton per kota"));
        assert_eq!((c.rows.len(), c.rows[1].0.as_str(), c.rows[1].1.value), (2, "Bandung barat", 30.0));
        assert_eq!(chart("A: 1\nB: dua"), Err(2));
        assert_eq!(chart("Judul saja"), Err(0));
        assert_eq!(chart(&"A: 1\n".repeat(MAX_ROWS + 1)), Err(0));
    }

    #[test]
    fn longer_words_are_said_longer() {
        assert_eq!(spoken(&[1, 5]), [0.0, 0.25]);
        assert!(spoken(&[]).is_empty());
    }
}
