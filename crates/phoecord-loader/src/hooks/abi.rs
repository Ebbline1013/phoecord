//! Reading the client's memory without faulting.
//!
//! The hooks read the client's structures through a [`Memory`] that may refuse any read. Nothing
//! here dereferences a raw pointer: the DLL reads through `ReadProcessMemory` on its own process
//! ([`super::detour`]), Linux and macOS through their own process-memory readers, so a wrong
//! offset costs one refused read, not a crash, and the tests read from plain byte buffers on
//! every OS.

/// Reads of the client's memory that may fail instead of faulting.
pub trait Memory {
    /// Fills `buf` from `addr`; `false` when any byte of the range is not readable.
    fn read(&self, addr: usize, buf: &mut [u8]) -> bool;

    fn word(&self, addr: usize) -> Option<usize> {
        // A word that wraps past the top of the address space is not read at
        // all, whatever the reader would do with the wrapped range.
        addr.checked_add(8)?;
        let mut b = [0u8; 8];
        self.read(addr, &mut b)
            .then(|| u64::from_le_bytes(b) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bytes(Vec<u8>);

    impl Memory for Bytes {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            match addr
                .checked_add(buf.len())
                .and_then(|end| self.0.get(addr..end))
            {
                Some(bytes) => {
                    buf.copy_from_slice(bytes);
                    true
                }
                None => false,
            }
        }
    }

    #[test]
    fn a_word_is_read_little_endian_or_not_at_all() {
        let mem = Bytes(vec![1, 0, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!(mem.word(0), Some(1));
        assert_eq!(mem.word(2), None);
        assert_eq!(mem.word(usize::MAX - 3), None);
    }
}
