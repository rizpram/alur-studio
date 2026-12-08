//! AI edit proposals: draft -> validating -> ready -> applied/rejected.
//! A proposal is data. It is validated deterministically against the
//! current sequence and applied as one undoable transaction.

use crate::edit::{Command, Origin};
use crate::history::{Editor, Transaction, TxError};
use crate::model::{Id, StreamKind};
use crate::time::TimeRange;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SourceRef {
    pub asset_id: Id,
    pub kind: StreamKind,
    pub range: TimeRange,
    /// e.g. the transcript text the model is quoting
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProposedOp {
    pub op_id: Id,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub command: Command,
    pub rationale: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AiProposal {
    pub id: Id,
    pub project_id: Id,
    pub sequence_id: Id,
    pub base_revision: u64,
    pub source_refs: Vec<SourceRef>,
    pub operations: Vec<ProposedOp>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    Draft,
    Validating,
    Ready,
    Invalid,
    Stale,
    Applied,
    Rejected,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ValidationReport {
    pub state: ProposalState,
    pub errors: Vec<String>,
    pub target_duration_before: String,
    pub duration_after: Option<String>,
}

pub fn validate(editor: &Editor, p: &AiProposal) -> ValidationReport {
    let mut errors = vec![];
    let mk = |state, errors, after: Option<String>| ValidationReport {
        state,
        errors,
        target_duration_before: editor.sequence(p.sequence_id).map(|s| s.duration().to_string()).unwrap_or_default(),
        duration_after: after,
    };
    if p.project_id != editor.project.id {
        return mk(ProposalState::Invalid, vec!["proposal belongs to another project".into()], None);
    }
    let Some(seq) = editor.sequence(p.sequence_id) else {
        return mk(ProposalState::Invalid, vec!["unknown sequence".into()], None);
    };
    if p.base_revision != seq.revision {
        return mk(
            ProposalState::Stale,
            vec![format!("proposal based on revision {}, sequence is at {}", p.base_revision, seq.revision)],
            None,
        );
    }
    for r in &p.source_refs {
        match editor.project.assets.get(&r.asset_id).and_then(|a| a.duration(r.kind)) {
            None => errors.push(format!("source {} does not exist", r.asset_id)),
            Some(d) if r.range.start.is_negative() || r.range.end() > d => {
                errors.push(format!("source range {:?} outside media {}", r.range, r.asset_id))
            }
            _ => {}
        }
    }
    for op in &p.operations {
        if !op.command.allowed_for_ai() {
            errors.push(format!("op {}: '{}' not allowed for AI", op.op_id, op.command.name()));
        }
    }
    if !errors.is_empty() {
        return mk(ProposalState::Invalid, errors, None);
    }
    match editor.check(&to_tx(p)) {
        Ok(after) => mk(ProposalState::Ready, vec![], Some(after.duration().to_string())),
        Err(e) => mk(ProposalState::Invalid, vec![e.to_string()], None),
    }
}

fn to_tx(p: &AiProposal) -> Transaction {
    Transaction {
        sequence_id: p.sequence_id,
        label: format!("Alur AI proposal {}", p.id),
        origin: Origin::Ai,
        commands: p.operations.iter().filter(|o| o.enabled).map(|o| o.command.clone()).collect(),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error("proposal is {0:?}: {1:?}")]
    NotReady(ProposalState, Vec<String>),
    #[error(transparent)]
    Tx(#[from] TxError),
}

/// Validate again and apply as one transaction (one undo step).
pub fn apply_proposal(editor: &mut Editor, p: &AiProposal) -> Result<u64, ApplyError> {
    let rep = validate(editor, p);
    if rep.state != ProposalState::Ready {
        return Err(ApplyError::NotReady(rep.state, rep.errors));
    }
    Ok(editor.commit(to_tx(p))?)
}
