//! Crash-tolerant fixed-width reads over any [`Read`].

use std::io::{ErrorKind, Read};

use crate::record_error::RecordError;

/// Fixed-width journal reads, so the framing layout reads the same everywhere.
pub(crate) trait ReadExt: Read {
    /// Fill `buf` exactly, mapping a short/empty read at end-of-stream to `Ok(false)` so the reader
    /// stays crash-tolerant.
    fn read_exact_opt(&mut self, buf: &mut [u8]) -> Result<bool, RecordError> {
        match self.read_exact(buf) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(false),
            Err(e) => Err(RecordError::Io(e)),
        }
    }

    /// Read exactly `N` bytes.
    fn read_fixed<const N: usize>(&mut self) -> Result<[u8; N], RecordError> {
        let mut buf = [0u8; N];
        self.read_exact(&mut buf)?;
        Ok(buf)
    }
}

impl<R> ReadExt for R where R: Read + ?Sized {}
