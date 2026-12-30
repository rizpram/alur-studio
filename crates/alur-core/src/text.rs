//! Reading and writing the text files around an edit: subtitles (SRT, VTT)
//! and scripts or rundowns (plain text, Markdown, CSV).

use crate::model::{new_id, RundownItem, TranscriptLine, Word};
use crate::time::{Rational, Time, TimeRange};

/// `HH:MM:SS,mmm`, `MM:SS.mmm`; milliseconds are optional.
fn clock(s: &str) -> Option<Time> {
    let (hms, ms) = match s.trim().split_once([',', '.']) {
        Some((a, b)) => (a, format!("{:0<3}", b).get(..3)?.parse::<i64>().ok()?),
        None => (s.trim(), 0),
    };
    let mut total = 0i64;
    let parts: Vec<&str> = hms.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for p in parts {
        let v: i64 = p.parse().ok().filter(|v| (0..100_000).contains(v))?;
        total = total * 60 + v;
    }
    Some(Rational::new(total * 1000 + ms, 1000))
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// Cues of an SRT or VTT file, in time order. Cues that end before they
/// start are skipped; `Err` names what is wrong when nothing is usable.
pub fn parse_cues(text: &str) -> Result<Vec<TranscriptLine>, String> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut out: Vec<TranscriptLine> = vec![];
    let mut now: Option<(Time, Time, Vec<String>)> = None;
    let mut flush = |c: Option<(Time, Time, Vec<String>)>| {
        if let Some((a, b, lines)) = c {
            let text = strip_tags(&lines.join(" ")).trim().to_string();
            if b > a && !text.is_empty() {
                out.push(TranscriptLine {
                    range: TimeRange::from_bounds(a, b),
                    text,
                    words: vec![],
                });
            }
        }
    };
    for line in text.lines() {
        if let Some((a, b)) = line.split_once("-->") {
            let b = b.trim().split_whitespace().next().unwrap_or("");
            flush(now.take());
            now = clock(a).zip(clock(b)).map(|(a, b)| (a, b, vec![]));
        } else if line.trim().is_empty() {
            flush(now.take());
        } else if let Some((_, _, l)) = now.as_mut() {
            l.push(line.trim().to_string());
        }
    }
    flush(now.take());
    if out.is_empty() {
        return Err("no timed text found".into());
    }
    out.sort_by_key(|l| l.range.start);
    Ok(out)
}

/// Readable lines out of recognised words: a new line after a sentence, a
/// pause, or when the line gets long. Times are made to run forward and stay
/// inside `end`; recognisers return words of no length and small overlaps.
pub fn lines_from_words(words: Vec<Word>, end: Time) -> Vec<TranscriptLine> {
    let pause = Rational::new(8, 10);
    let mut out: Vec<TranscriptLine> = vec![];
    let mut last = Rational::ZERO;
    for w in words {
        let text = w.text.trim();
        let a = w.range.start.max(last);
        if text.is_empty() || a >= end {
            continue;
        }
        let b = w.range.end().max(a).min(end);
        let fits = out.last().is_some_and(|l| {
            let long = l.text.chars().count() + text.chars().count() > 160;
            !l.text.ends_with(['.', '?', '!', '…']) && !long && a - last < pause
        });
        let word = Word { range: TimeRange::from_bounds(a, b), text: text.into() };
        last = b;
        match out.last_mut().filter(|_| fits) {
            Some(l) => {
                l.text.push(' ');
                l.text.push_str(text);
                l.words.push(word);
            }
            None => out.push(TranscriptLine { range: word.range, text: text.into(), words: vec![word] }),
        }
    }
    let starts: Vec<Time> = out.iter().skip(1).map(|l| l.range.start).chain([end]).collect();
    for (l, next) in out.iter_mut().zip(starts) {
        let a = l.range.start;
        let b = l.words.last().map_or(a, |w| w.range.end());
        // a line of one zero-length word still has to be visible
        l.range = TimeRange::from_bounds(a, if b > a { b } else { (a + Rational::new(1, 5)).min(next) });
    }
    out.retain(|l| l.range.end() > l.range.start);
    out
}

fn stamp(t: Time) -> String {
    let ms = t.mul(Rational::int(1000)).floor();
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// SRT with times counted from `from`; only cues inside [from, to).
pub fn write_srt<'a>(
    cues: impl Iterator<Item = (TimeRange, &'a str)>,
    from: Time,
    to: Time,
) -> String {
    let mut out = String::new();
    let mut n = 0;
    for (r, text) in cues {
        let (a, b) = (r.start.max(from), r.end().min(to));
        if b <= a {
            continue;
        }
        n += 1;
        out += &format!("{n}\n{} --> {}\n{text}\n\n", stamp(a - from), stamp(b - from));
    }
    out
}

/// Length in seconds from `1:30`, `90`, `90s`, `90 detik`, `2 menit`.
fn seconds(s: &str) -> Option<u32> {
    let s = s.trim().to_lowercase();
    if let Some((m, sec)) = s.split_once(':') {
        let (m, sec): (u32, u32) = (m.trim().parse().ok()?, sec.trim().parse().ok()?);
        return (sec < 60 && m < 1000).then_some(m * 60 + sec);
    }
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: u32 = digits.parse().ok().filter(|n| *n < 100_000)?;
    match s[digits.len()..].trim() {
        "" | "s" | "dtk" | "det" | "detik" | "sec" => Some(n),
        "m" | "mnt" | "menit" | "min" => Some(n * 60),
        _ => None,
    }
}

fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let sep = if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let (mut rows, mut row, mut cell) = (vec![], vec![], String::new());
    let mut quoted = false;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    for r in rows.iter_mut() {
        for c in r.iter_mut() {
            *c = c.trim().to_string();
        }
    }
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    rows
}

fn item(title: &str, note: &str, target_s: Option<u32>) -> RundownItem {
    RundownItem {
        id: new_id(),
        title: title.chars().take(120).collect(),
        note: note.trim().into(),
        target_s,
    }
}

/// Parts of a rundown. CSV: title, seconds, note in any order when the
/// first row names them. Text: Markdown headings or numbered lines start a
/// part and the lines below are its note; without either, every paragraph
/// is a part. A length in brackets at the end of a title is its target.
pub fn parse_rundown(text: &str, csv: bool) -> Result<Vec<RundownItem>, String> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut out = vec![];
    if csv {
        let rows = csv_rows(&text);
        let head: Vec<String> = rows
            .first()
            .map(|r| r.iter().map(|c| c.to_lowercase()).collect())
            .unwrap_or_default();
        let find = |names: &[&str]| {
            head.iter()
                .position(|h| names.iter().any(|n| h.starts_with(n)))
        };
        let title = find(&["bagian", "judul", "segmen", "title", "nama"]);
        let target = find(&["target", "durasi", "detik", "duration"]);
        let note = find(&["catatan", "naskah", "isi", "note", "script"]);
        let (skip, title, target, note) = match title {
            Some(t) => (1, t, target, note),
            None => (0, 0, Some(1), Some(2)),
        };
        for r in rows.iter().skip(skip) {
            let get = |i: Option<usize>| i.and_then(|i| r.get(i)).map_or("", |s| s.as_str());
            if !get(Some(title)).is_empty() {
                out.push(item(get(Some(title)), get(note), seconds(get(target))));
            }
        }
    } else {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let heading = |l: &str| -> Option<String> {
            let h = l.trim_start_matches('#');
            if h.len() < l.len() && h.starts_with(' ') {
                return Some(h.trim().into());
            }
            let digits = l.chars().take_while(|c| c.is_ascii_digit()).count();
            let rest = &l[digits..];
            (digits > 0 && digits < 4)
                .then(|| rest.strip_prefix(['.', ')']))
                .flatten()
                .filter(|r| r.starts_with(' '))
                .map(|r| r.trim().into())
        };
        let split = |t: &str| -> (String, Option<u32>) {
            if let Some((a, b)) = t.strip_suffix(')').and_then(|t| t.rsplit_once('(')) {
                if let Some(s) = seconds(b) {
                    return (a.trim().into(), Some(s));
                }
            }
            (t.into(), None)
        };
        if lines.iter().any(|l| heading(l).is_some()) {
            for l in lines {
                match heading(l) {
                    Some(h) if !h.is_empty() => {
                        let (t, s) = split(&h);
                        out.push(item(&t, "", s));
                    }
                    _ => {
                        if let Some(last) = out.last_mut().filter(|_| !l.is_empty()) {
                            if !last.note.is_empty() {
                                last.note.push('\n');
                            }
                            last.note.push_str(l);
                        }
                    }
                }
            }
        } else {
            for p in lines.split(|l| l.is_empty()).filter(|p| !p.is_empty()) {
                let (t, s) = split(p[0]);
                out.push(item(&t, &p[1..].join("\n"), s));
            }
        }
    }
    if out.is_empty() {
        return Err("no parts found".into());
    }
    if out.len() > 500 {
        return Err("more than 500 parts".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitles_round_trip_and_reject_plain_text() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Halo</i> semua\r\nbaris dua\r\n\r\n2\r\n00:00:05,000 --> 00:00:04,000\r\nterbalik\r\n\r\n3\r\n01:00:00,000 --> 01:00:01,250\r\nakhir";
        let c = parse_cues(srt).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].text, "Halo semua baris dua");
        assert_eq!(c[0].range.start, Rational::new(3, 2));
        let vtt = parse_cues("WEBVTT\n\n01:02.5 --> 01:04.000 line:0\nHai\n").unwrap();
        assert_eq!(vtt[0].range.start, Rational::new(125, 2));
        let all = write_srt(c.iter().map(|l| (l.range, l.text.as_str())), Rational::int(2), Rational::int(9999));
        assert!(all.starts_with("1\n00:00:00,000 --> 00:00:01,000\nHalo semua baris dua\n\n2\n00:59:58,000 --> 00:59:59,250\nakhir"), "{all}");
        assert!(parse_cues("bukan subtitle").is_err());
    }

    #[test]
    fn words_become_lines_that_run_forward() {
        let w = |a: i64, b: i64, t: &str| Word { range: TimeRange::from_bounds(Rational::new(a, 1000), Rational::new(b, 1000)), text: t.into() };
        let l = lines_from_words(
            vec![w(100, 400, "Selamat"), w(350, 700, "pagi."), w(750, 750, "Kita"), w(750, 900, "meeting"), w(2000, 2000, "ya"), w(9000, 9500, "lewat")],
            Rational::int(3),
        );
        let got: Vec<_> = l.iter().map(|l| (l.text.as_str(), l.words.len())).collect();
        assert_eq!(got, [("Selamat pagi.", 2), ("Kita meeting", 2), ("ya", 1)]);
        assert_eq!(l[0].words[1].range.start, Rational::new(400, 1000), "overlap removed");
        assert_eq!(l[2].range.end(), Rational::new(2200, 1000), "a word without length keeps its line visible");
        let all: Vec<_> = l.iter().flat_map(|l| &l.words).collect();
        assert!(all.windows(2).all(|p| p[0].range.end() <= p[1].range.start));
        // projects saved before words existed still open
        let old = serde_json::to_string(&TranscriptLine { words: vec![], ..l[0].clone() }).unwrap();
        assert!(!old.contains("words"));
        assert!(serde_json::from_str::<TranscriptLine>(&old).unwrap().words.is_empty());
    }

    #[test]
    fn rundowns_from_markdown_numbers_paragraphs_and_csv() {
        let brief = |v: Vec<RundownItem>| v.into_iter().map(|i| (i.title, i.target_s, i.note)).collect::<Vec<_>>();
        let md = brief(parse_rundown("# Pembuka (10 detik)\nSapa penonton\nSebut tema\n\n## Harga (1:30)\n", false).unwrap());
        assert_eq!(md[0], ("Pembuka".into(), Some(10), "Sapa penonton\nSebut tema".into()));
        assert_eq!(md[1], ("Harga".into(), Some(90), "".into()));
        let num = brief(parse_rundown("1. Satu\n2) Dua (kain)\n", false).unwrap());
        assert_eq!(num[1], ("Dua (kain)".into(), None, "".into()));
        let par = brief(parse_rundown("Awal\ncatatan\n\nAkhir", false).unwrap());
        assert_eq!(par, [("Awal".into(), None, "catatan".into()), ("Akhir".into(), None, "".into())]);
        let csv = brief(parse_rundown("Durasi;Bagian;Naskah\n15;\"Buka; tutup\";\"kata \"\"ini\"\"\"\n", true).unwrap());
        assert_eq!(csv, [("Buka; tutup".into(), Some(15), "kata \"ini\"".into())]);
        assert!(parse_rundown("  \n", false).is_err());
    }
}
