//! Atomic save, write-ahead journal, recovery and format migration.
//!
//! Layout next to `name.alur`:
//!   name.alur          manifest (JSON), replaced atomically
//!   name.alur.bak      previous manifest
//!   name.alur.journal  one committed transaction per line since last save

use crate::history::{Editor, Transaction};
use crate::model::{Project, PROJECT_FORMAT_VERSION};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum PersistError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("project file is corrupt: {0}")]
    Corrupt(String),
    #[error("project format {found} is newer than this build supports ({supported}); open it with a newer Alur Studio")]
    NewerFormat { found: u32, supported: u32 },
}

fn sibling(p: &Path, ext: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

pub fn journal_path(p: &Path) -> PathBuf {
    sibling(p, ".journal")
}

fn write_file_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

fn sync_dir(dir: &Path) {
    // Directory fsync makes the rename durable on POSIX; not available on Windows.
    #[cfg(unix)]
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Write the manifest atomically: temp file + fsync + rename. The old
/// manifest is kept as `.bak`. On success the journal is truncated.
pub fn save(path: &Path, editor: &mut Editor) -> Result<(), PersistError> {
    let json = serde_json::to_vec_pretty(&editor.project).map_err(|e| PersistError::Corrupt(e.to_string()))?;
    let tmp = sibling(path, ".tmp");
    write_file_synced(&tmp, &json)?;
    if path.exists() {
        fs::copy(path, sibling(path, ".bak"))?;
    }
    fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent() {
        sync_dir(dir);
    }
    let _ = fs::remove_file(journal_path(path));
    editor.pending_journal.clear();
    Ok(())
}

/// Append committed transactions to the journal (call after each commit;
/// cheap compared with a full save).
pub fn append_journal(path: &Path, editor: &mut Editor) -> Result<(), PersistError> {
    if editor.pending_journal.is_empty() {
        return Ok(());
    }
    let mut f = OpenOptions::new().create(true).append(true).open(journal_path(path))?;
    for tx in editor.pending_journal.drain(..) {
        let mut line = serde_json::to_vec(&tx).map_err(|e| PersistError::Corrupt(e.to_string()))?;
        line.push(b'\n');
        f.write_all(&line)?;
    }
    f.sync_all()?;
    Ok(())
}

fn load_manifest(path: &Path) -> Result<Project, PersistError> {
    let bytes = fs::read(path)?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| PersistError::Corrupt(e.to_string()))?;
    let found = v.get("format_version").and_then(|x| x.as_u64()).ok_or_else(|| PersistError::Corrupt("missing format_version".into()))? as u32;
    if found > PROJECT_FORMAT_VERSION {
        return Err(PersistError::NewerFormat { found, supported: PROJECT_FORMAT_VERSION });
    }
    if found < PROJECT_FORMAT_VERSION {
        // Back up before any migration step touches the data.
        fs::copy(path, sibling(path, &format!(".v{found}.bak")))?;
        // No older formats exist yet; migrations are added here per version.
    }
    serde_json::from_value(v).map_err(|e| PersistError::Corrupt(e.to_string()))
}

#[derive(Debug, Default)]
pub struct RecoveryReport {
    pub replayed: usize,
    pub skipped_torn_lines: usize,
    pub failed: Vec<String>,
    pub used_backup: bool,
}

/// Open a project, replaying any journal left by a crash.
pub fn open_with_recovery(path: &Path) -> Result<(Editor, RecoveryReport), PersistError> {
    let mut rep = RecoveryReport::default();
    let project = match load_manifest(path) {
        Ok(p) => p,
        Err(PersistError::Corrupt(_)) | Err(PersistError::Io(_)) if sibling(path, ".bak").exists() => {
            rep.used_backup = true;
            load_manifest(&sibling(path, ".bak"))?
        }
        Err(e) => return Err(e),
    };
    let mut editor = Editor::new(project);
    let jp = journal_path(path);
    if jp.exists() {
        let f = File::open(&jp)?;
        for line in BufReader::new(f).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Transaction>(&line) {
                Ok(tx) => match editor.commit(tx) {
                    Ok(_) => rep.replayed += 1,
                    Err(e) => rep.failed.push(e.to_string()),
                },
                // a crash mid-append leaves a partial last line
                Err(_) => rep.skipped_torn_lines += 1,
            }
        }
    }
    Ok((editor, rep))
}
