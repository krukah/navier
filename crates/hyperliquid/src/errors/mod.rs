//! The venue error enums: JSON [`ParseError`], REST [`MetaError`], and the WS [`WsError`]
//! error frame.

mod meta_error;
mod parse_error;
mod ws_error;

pub use meta_error::*;
pub use parse_error::*;
pub use ws_error::*;
