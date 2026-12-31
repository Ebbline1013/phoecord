//! PhoeCord core: the shared value model and the small pieces every other crate needs.
//!
//! Every other crate depends on this one and on nothing else of ours. It must stay small and
//! free of I/O (the exceptions: [`portable`] looks for `portable.txt` beside the executable,
//! [`atomic`] replaces a file, [`verbose`] reads its marker file).

pub mod atomic;
pub mod portable;
pub mod profile;
pub mod route;
pub mod settings;
pub mod stall;
mod val;
pub mod verbose;

pub use settings::{SettingKind, SettingSpec};
pub use val::Val;
