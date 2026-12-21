//! Errors reading or writing a journal.

/// Errors reading or writing a journal.
#[derive(thiserror::Error, Debug)]
pub enum RecordError {
    /// Underlying I/O failure.
    #[error("journal io error: {0}")]
    Io(#[from] std::io::Error),

    /// The stream did not begin with the navier journal magic.
    #[error("not a navier journal segment (bad magic)")]
    BadMagic,

    /// A frame payload exceeds the `u32` length prefix.
    #[error("frame payload of {0} bytes exceeds the u32 length prefix")]
    FrameTooLarge(usize),

    /// The segment declares a format version this build does not understand.
    #[error("unsupported journal format version {0}")]
    UnsupportedVersion(u16),
}
