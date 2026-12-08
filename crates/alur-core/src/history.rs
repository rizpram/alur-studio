//! Transactions, revisions and undo/redo.

use crate::edit::{apply, check_invariants, Command, Ctx, EditError, Origin};
use crate::model::{Id, Project, Sequence};
use serde::{Deserialize, Serialize};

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
    Command { index: usize, name: &'static str, source: EditError },
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
}

struct Entry {
    sequence_id: Id,
    label: String,
    before: Sequence,
    after: Sequence,
}

/// Owns the project and its edit history. All sequence changes go through
/// `commit`, which is atomic: either every command applies or none do.
pub struct Editor {
    pub project: Project,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// Committed transactions not yet in a saved manifest (for the journal).
    pub pending_journal: Vec<Transaction>,
}

impl Editor {
    pub fn new(project: Project) -> Self {
        Editor { project, undo: vec![], redo: vec![], pending_journal: vec![] }
    }

    pub fn sequence(&self, id: Id) -> Option<&Sequence> {
        self.project.sequences.get(&id)
    }

    /// Dry run: validate a transaction without changing anything.
    pub fn check(&self, tx: &Transaction) -> Result<Sequence, TxError> {
        let seq = self.project.sequences.get(&tx.sequence_id).ok_or(TxError::SequenceNotFound(tx.sequence_id))?;
        let ctx = Ctx { assets: &self.project.assets, sync_groups: &self.project.sync_groups };
        let mut scratch = seq.clone();
        for (index, cmd) in tx.commands.iter().enumerate() {
            apply(&mut scratch, &ctx, cmd, tx.origin).map_err(|source| TxError::Command { index, name: cmd.name(), source })?;
        }
        check_invariants(&scratch).map_err(|source| TxError::Command { index: tx.commands.len().saturating_sub(1), name: "invariants", source })?;
        Ok(scratch)
    }

    /// Apply a transaction. Returns the new revision.
    pub fn commit(&mut self, tx: Transaction) -> Result<u64, TxError> {
        let mut next = self.check(&tx)?;
        let seq = self.project.sequences.get_mut(&tx.sequence_id).unwrap();
        next.revision = seq.revision + 1;
        let before = std::mem::replace(seq, next.clone());
        self.undo.push(Entry { sequence_id: tx.sequence_id, label: tx.label.clone(), before, after: next.clone() });
        self.redo.clear();
        self.pending_journal.push(tx);
        Ok(next.revision)
    }

    /// Undo restores the previous content. The revision still moves forward
    /// so that proposals computed against any earlier state become stale.
    pub fn undo(&mut self) -> Result<String, TxError> {
        let e = self.undo.pop().ok_or(TxError::NothingToUndo)?;
        let seq = self.project.sequences.get_mut(&e.sequence_id).unwrap();
        let rev = seq.revision + 1;
        *seq = e.before.clone();
        seq.revision = rev;
        let label = e.label.clone();
        self.redo.push(e);
        Ok(label)
    }

    pub fn redo(&mut self) -> Result<String, TxError> {
        let e = self.redo.pop().ok_or(TxError::NothingToRedo)?;
        let seq = self.project.sequences.get_mut(&e.sequence_id).unwrap();
        let rev = seq.revision + 1;
        *seq = e.after.clone();
        seq.revision = rev;
        let label = e.label.clone();
        self.undo.push(e);
        Ok(label)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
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
