//! The venue error enums: JSON [`ParseError`], REST [`MetaError`], frame [`NormalizeError`],
//! archive [`ArchiveError`], and the WS [`WsError`].

mod archive_error;
mod meta_error;
mod normalize_error;
mod parse_error;
mod ws_error;

pub use archive_error::*;
pub use meta_error::*;
pub use normalize_error::*;
pub use parse_error::*;
pub use ws_error::*;
