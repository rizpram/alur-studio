//! Transactions, revisions and undo/redo.

use crate::edit::{apply, check_invariants, Command, Ctx, EditError, Origin};
use crate::look::Fit;
use crate::model::{new_id, Id, Project, Sequence, Snapshot};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Transaction {
    pub sequence_id: Id,
    pub label: String,
    pub origin: Origin,
    pub commands: Vec<Command>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TxError {
    #[error("sequence {0} not found")]
    SequenceNotFound(Id),
    #[error("command #{index} ({name}) failed: {source}")]
    Command {
        index: usize,
        name: &'static str,
        source: EditError,
    },
    #[error("a project needs at least one sequence")]
    LastSequence,
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SnapshotError {
    #[error("sequence {0} not found")]
    SequenceNotFound(Id),
    #[error("snapshot {0} not found")]
    SnapshotNotFound(Id),
    #[error("snapshot name is empty")]
    EmptyName,
    #[error("snapshot content is invalid: {0}")]
    Invalid(String),
}

struct Entry {
    sequence_id: Id,
    label: String,
    /// `None`: the sequence did not exist
    before: Option<Sequence>,
    after: Option<Sequence>,
}

/// Owns the project and its edit history. All sequence changes go through
/// `commit`, which is atomic: either every command applies or none do.
pub struct Editor {
    pub project: Project,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    touched: Option<Id>,
    /// Committed transactions not yet in a saved manifest (for the journal).
    pub pending_journal: Vec<Transaction>,
}

impl Editor {
    pub fn new(project: Project) -> Self {
        Editor {
            project,
            undo: vec![],
            redo: vec![],
            touched: None,
            pending_journal: vec![],
        }
    }

    pub fn sequence(&self, id: Id) -> Option<&Sequence> {
        self.project.sequences.get(&id)
    }

    /// Dry run: validate a transaction without changing anything.
    pub fn check(&self, tx: &Transaction) -> Result<Sequence, TxError> {
        let seq = self
            .project
            .sequences
            .get(&tx.sequence_id)
            .ok_or(TxError::SequenceNotFound(tx.sequence_id))?;
        let ctx = Ctx {
            assets: &self.project.assets,
            sync_groups: &self.project.sync_groups,
        };
        let mut scratch = seq.clone();
        for (index, cmd) in tx.commands.iter().enumerate() {
            apply(&mut scratch, &ctx, cmd, tx.origin).map_err(|source| TxError::Command {
                index,
                name: cmd.name(),
                source,
            })?;
        }
        check_invariants(&scratch).map_err(|source| TxError::Command {
            index: tx.commands.len().saturating_sub(1),
            name: "invariants",
            source,
        })?;
        Ok(scratch)
    }

    /// Apply a transaction. Returns the new revision.
    pub fn commit(&mut self, tx: Transaction) -> Result<u64, TxError> {
        let mut next = self.check(&tx)?;
        let seq = self.project.sequences.get_mut(&tx.sequence_id).unwrap();
        next.revision = seq.revision + 1;
        let before = std::mem::replace(seq, next.clone());
        self.undo.push(Entry {
            sequence_id: tx.sequence_id,
            label: tx.label.clone(),
            before: Some(before),
            after: Some(next.clone()),
        });
        self.redo.clear();
        self.pending_journal.push(tx);
        Ok(next.revision)
    }

    /// Undo restores the previous content. The revision still moves forward
    /// so that proposals computed against any earlier state become stale.
    pub fn undo(&mut self) -> Result<String, TxError> {
        let e = self.undo.pop().ok_or(TxError::NothingToUndo)?;
        self.put(e.sequence_id, e.before.clone());
        let label = e.label.clone();
        self.redo.push(e);
        Ok(label)
    }

    pub fn redo(&mut self) -> Result<String, TxError> {
        let e = self.redo.pop().ok_or(TxError::NothingToRedo)?;
        self.put(e.sequence_id, e.after.clone());
        let label = e.label.clone();
        self.undo.push(e);
        Ok(label)
    }

    fn put(&mut self, id: Id, content: Option<Sequence>) {
        let now = self.project.sequences.remove(&id).map_or(0, |s| s.revision);
        if let Some(mut s) = content {
            s.revision = s.revision.max(now) + 1;
            self.project.sequences.insert(id, s);
        }
        self.touched = Some(id);
    }

    /// The sequence the last undo or redo changed; it may be gone now.
    pub fn touched(&self) -> Option<Id> {
        self.touched
    }

    /// A copy of a sequence in another shape; the original stays as it is.
    /// Undoing takes the copy away. Like a restored snapshot this is not a
    /// journaled transaction: the caller must save the whole manifest.
    pub fn copy_in_shape(&mut self, from: Id, name: &str, (width, height): (u32, u32), fit: Fit) -> Result<Id, TxError> {
        let command = Command::SetFrame { width, height, fit };
        let tx = Transaction { sequence_id: from, label: String::new(), origin: Origin::User, commands: vec![command] };
        let mut seq = self.check(&tx)?;
        seq.id = new_id();
        seq.name = self.free_name(name);
        seq.revision += 1;
        let id = seq.id;
        self.project.sequences.insert(id, seq.clone());
        self.undo.push(Entry { sequence_id: id, label: format!("Buat {}", seq.name), before: None, after: Some(seq) });
        self.redo.clear();
        Ok(id)
    }

    fn free_name(&self, name: &str) -> String {
        let taken = |n: &str| self.project.sequences.values().any(|s| s.name == n);
        let more = (2..).map(|i| format!("{name} ({i})"));
        std::iter::once(name.to_string()).chain(more).find(|n| !taken(n)).unwrap()
    }

    /// Undoable; the caller must save the whole manifest.
    pub fn remove_sequence(&mut self, id: Id) -> Result<(), TxError> {
        if !self.project.sequences.contains_key(&id) {
            return Err(TxError::SequenceNotFound(id));
        }
        if self.project.sequences.len() == 1 {
            return Err(TxError::LastSequence);
        }
        let seq = self.project.sequences.remove(&id);
        self.undo.push(Entry { sequence_id: id, label: "Hapus sequence".into(), before: seq, after: None });
        self.redo.clear();
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Take a named snapshot of a sequence's current content. Snapshotting is
    /// not a timeline edit: the revision does not move and it is not undoable.
    pub fn create_snapshot(
        &mut self,
        sequence_id: Id,
        name: &str,
        note: Option<String>,
    ) -> Result<Id, SnapshotError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(SnapshotError::EmptyName);
        }
        let seq = self
            .project
            .sequences
            .get(&sequence_id)
            .ok_or(SnapshotError::SequenceNotFound(sequence_id))?
            .clone();
        check_invariants(&seq).map_err(|e| SnapshotError::Invalid(e.to_string()))?;
        let id = new_id();
        let created_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        let snap = Snapshot {
            id,
            sequence_id,
            name: name.to_string(),
            note,
            created_unix,
            revision: seq.revision,
            sequence: seq,
        };
        self.project.snapshots.insert(id, snap);
        Ok(id)
    }

    /// Snapshots of one sequence, newest first.
    pub fn snapshots(&self, sequence_id: Id) -> Vec<&Snapshot> {
        let mut v: Vec<&Snapshot> = self
            .project
            .snapshots
            .values()
            .filter(|s| s.sequence_id == sequence_id)
            .collect();
        v.sort_by(|a, b| {
            b.created_unix
                .cmp(&a.created_unix)
                .then(b.revision.cmp(&a.revision))
                .then(a.id.cmp(&b.id))
        });
        v
    }

    pub fn delete_snapshot(&mut self, id: Id) -> Result<(), SnapshotError> {
        self.project
            .snapshots
            .remove(&id)
            .map(|_| ())
            .ok_or(SnapshotError::SnapshotNotFound(id))
    }

    /// Restore a snapshot as a new revision of its sequence. Undoable like any
    /// other edit (undo brings back what was there before the restore, also at
    /// a newer revision). The caller must persist the whole manifest: a
    /// restore is not representable as a journaled transaction.
    pub fn restore_snapshot(&mut self, id: Id) -> Result<u64, SnapshotError> {
        let snap = self
            .project
            .snapshots
            .get(&id)
            .ok_or(SnapshotError::SnapshotNotFound(id))?
            .clone();
        check_invariants(&snap.sequence).map_err(|e| SnapshotError::Invalid(e.to_string()))?;
        let seq = self
            .project
            .sequences
            .get_mut(&snap.sequence_id)
            .ok_or(SnapshotError::SequenceNotFound(snap.sequence_id))?;
        let mut next = snap.sequence.clone();
        next.revision = seq.revision + 1;
        let before = std::mem::replace(seq, next.clone());
        self.undo.push(Entry {
            sequence_id: snap.sequence_id,
            label: format!("Pulihkan snapshot \"{}\"", snap.name),
            before: Some(before),
            after: Some(next),
        });
        self.redo.clear();
        Ok(self.project.sequences[&snap.sequence_id].revision)
    }
}

/// Compare sequence content ignoring the revision counter.
pub fn same_content(a: &Sequence, b: &Sequence) -> bool {
    let mut a = a.clone();
    let mut b = b.clone();
    a.revision = 0;
    b.revision = 0;
    a == b
}
