use serde::Deserialize;

use crate::ws::WsBook;

/// The `raw` object of an archive line, carrying the live `l2Book` payload as `data`.
#[derive(Deserialize)]
pub(crate) struct ArchiveRaw {
    data: WsBook,
}

impl ArchiveRaw {
    pub(crate) fn into_data(self) -> WsBook {
        self.data
    }
}
