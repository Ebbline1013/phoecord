//! PhoeCord core: the small pieces every other crate needs.
//!
//! Every other crate depends on this one and on nothing else of ours. It must stay small and
//! free of I/O (the exceptions: [`portable`] looks for `portable.txt` beside the executable,
//! [`atomic`] replaces a file, [`verbose`] reads its marker file, [`biometric`]
//! asks the OS to verify the person at the keyboard).

pub mod atomic;
pub mod biometric;
pub mod portable;
pub mod profile;
pub mod stall;
pub mod verbose;
