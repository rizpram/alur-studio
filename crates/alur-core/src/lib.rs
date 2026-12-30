//! Alur Studio project core: rational time, data model, timeline commands,
//! transactions with undo/redo, AI proposal validation and atomic persistence.
//! No UI and no media decoding live here.

pub mod edit;
pub mod history;
pub mod look;
pub mod model;
pub mod motion;
pub mod persist;
pub mod proposal;
pub mod render;
pub mod safe;
pub mod text;
pub mod time;
