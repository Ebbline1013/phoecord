//! This process's memory, read without faulting (Windows x64).
//!
//! Shared hook code reads the client's values through [`ProcessMemory`]
//! (`ReadProcessMemory` on this process: a wrong offset is a refused read, not an access
//! violation). The detours themselves are `crate::hook`'s.

use super::abi::Memory;
use std::ffi::c_void;
use windows_sys::Win32::System::{
    Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess,
};

/// Reads of this process's memory that fail instead of faulting.
#[derive(Clone, Copy)]
pub struct ProcessMemory;

impl Memory for ProcessMemory {
    fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
        if addr == 0 || buf.is_empty() {
            return buf.is_empty();
        }
        let mut done = 0usize;
        // SAFETY: `ReadProcessMemory` on our own process copies into `buf`, which is valid for
        // `buf.len()` bytes, and reports unreadable source pages as a failure instead of faulting.
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                addr as *const c_void,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut done,
            )
        };
        ok != 0 && done == buf.len()
    }
}
