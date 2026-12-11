//! Editor support for NetLogo code: the analysis behind editor features, diagnostics, and the
//! language server (`logos lsp`).
//!
//! The modules, from the text up:
//!
//! - `text`: positions. NetLogo counts UTF-16 code units, Logos counts bytes, and the Language
//!   Server Protocol counts lines and UTF-16 code units; this module converts between them.
//! - `program`: documents and the programs they belong to (a model and the `.nls` files its
//!   `__includes` names).
//! - `analysis`: a program's sources parsed with the primitive table, and an index of where each
//!   name is defined and used.
//! - `diagnostics` and `warnings`: problems to show. Compile errors come from NetLogo, the
//!   parser adds the syntax errors NetLogo does not report, and warnings are code that compiles
//!   but is likely a mistake.
//! - `unbound`: names a model uses but never defines, and the interface widget each would need.
//! - `server`: the language server, speaking the Language Server Protocol over a connection
//!   (standard input and output for `logos lsp`).
//!
//! The server answers document symbols, go to definition, references, hover and completion, and
//! publishes diagnostics.
//!
//! The one rule: the editor and the engine agree on what code means. This crate uses the same
//! parser (`logos-syntax`) as the engine, and every position is converted in one place (`text`),
//! so a byte offset is never mixed with a UTF-16 one.

pub mod analysis;
pub mod diagnostics;
pub mod program;
pub mod server;
pub mod text;
pub mod unbound;
pub mod warnings;

pub use diagnostics::{Diagnostic, Origin, diagnostics};
