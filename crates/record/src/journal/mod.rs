//! The framed journal: the on-disk frame layout ([`Frame`]/`kind`/`FORMAT_VERSION`), the
//! low-level frame reader/writer, the [`JournalReader`]/[`JournalWriter`] cursors, and the
//! [`Recorder`] drain. `reader`/`writer` are internal framing primitives.

mod frame;
mod framing;
mod journal_reader;
mod journal_writer;
mod read_ext;
mod reader;
mod recorder;
mod writer;

pub use frame::*;
pub use framing::*;
pub use journal_reader::*;
pub use journal_writer::*;
pub(crate) use read_ext::*;
pub(crate) use reader::*;
pub use recorder::*;
pub(crate) use writer::*;
