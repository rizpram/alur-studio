//! Finding moved originals again, and packing a project with its media.
//! A file only counts as the same media when its fingerprint matches; a
//! matching name alone never does.

use crate::probe::fingerprint;
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Wanted {
    pub fingerprint: String,
    pub size_bytes: u64,
    /// file name the media had when it was last seen
    pub file_name: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Located {
    /// fingerprint -> path
    pub found: HashMap<String, PathBuf>,
    /// wanted names that exist in the folder with other content
    pub same_name_other_content: Vec<String>,
    pub files_seen: usize,
    pub folders_unreadable: usize,
    pub cancelled: bool,
}

/// Search `root` and everything below it. Only files with a wanted size are
/// read, so a large footage drive costs a directory walk, not a full scan.
/// `tick(files_seen)` returns false to stop early.
pub fn locate(
    root: &Path,
    wanted: &[Wanted],
    mut tick: impl FnMut(usize) -> bool,
) -> Result<Located> {
    if !root.is_dir() {
        bail!("{} is not a folder", root.display());
    }
    let mut out = Located::default();
    let mut missing: Vec<&Wanted> = wanted.iter().collect();
    let mut other: Vec<String> = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            out.folders_unreadable += 1;
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // `file_type` does not follow links, so a link loop cannot trap us
            let Ok(ft) = e.file_type() else { continue };
            if name.starts_with('.') {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            out.files_seen += 1;
            if !tick(out.files_seen) {
                out.cancelled = true;
                return Ok(finish(out, missing, other));
            }
            let named = missing
                .iter()
                .any(|w| w.file_name.eq_ignore_ascii_case(&name));
            let Ok(meta) = e.metadata() else { continue };
            let mut hit = None;
            if missing.iter().any(|w| w.size_bytes == meta.len()) {
                if let Ok((fp, _)) = fingerprint(&e.path()) {
                    if missing.iter().any(|w| w.fingerprint == fp) {
                        hit = Some(fp);
                    }
                }
            }
            match hit {
                Some(fp) => {
                    missing.retain(|w| w.fingerprint != fp);
                    out.found.insert(fp, e.path());
                    if missing.is_empty() {
                        return Ok(finish(out, missing, other));
                    }
                }
                None if named => other.push(name),
                None => {}
            }
        }
    }
    Ok(finish(out, missing, other))
}

fn finish(mut out: Located, missing: Vec<&Wanted>, other: Vec<String>) -> Located {
    out.same_name_other_content = missing
        .iter()
        .filter(|w| other.iter().any(|n| n.eq_ignore_ascii_case(&w.file_name)))
        .map(|w| w.file_name.clone())
        .collect();
    out
}

/// Copy `src` into `dir` and return the new file name. Names already in
/// `taken` get a numbered suffix. The copy is checked against `expect`
/// before it gets its final name.
pub fn copy_verified(
    src: &Path,
    dir: &Path,
    expect: &str,
    taken: &mut Vec<String>,
) -> Result<String> {
    let base = src
        .file_name()
        .context("no file name")?
        .to_string_lossy()
        .into_owned();
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (base.clone(), String::new()),
    };
    let mut name = base.clone();
    let mut n = 2;
    // compare without case: the archive may be opened on Windows or macOS
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name = format!("{stem} ({n}){ext}");
        n += 1;
    }
    let tmp = dir.join(format!("{name}.partial"));
    let copied = std::fs::copy(src, &tmp)
        .with_context(|| format!("copy {}", src.display()))
        .and_then(|_| fingerprint(&tmp));
    match copied {
        Ok((fp, _)) if fp == expect => {
            std::fs::rename(&tmp, dir.join(&name))?;
            taken.push(name.clone());
            Ok(name)
        }
        r => {
            let _ = std::fs::remove_file(&tmp);
            r?;
            bail!("{base} changed since it was imported")
        }
    }
}
