//! The host side of the editors that write model code: the Behavior, environmental-process and
//! Equation editors (`behavior`, `ecology`, `equation`), model flowcharts (`flow`), splitting code
//! into sections and `.nls` files (`codesplit`), images and videos in the Info tab (`infomedia`),
//! compiling code typed into a widget (`snippet`), and edits to the Interface's widgets
//! (`widgets`).
//!
//! Each edit is one undo step in the model's history, and each has a preview that says what it
//! would change before it is applied. The code generation itself lives in `logos-capabilities`
//! and `logos-project`; these modules apply it to an open model.

pub(crate) mod behavior;
pub(crate) mod codesplit;
pub(crate) mod ecology;
pub(crate) mod equation;
pub(crate) mod flow;
pub(crate) mod infomedia;
pub(crate) mod snippet;
pub(crate) mod widgets;
