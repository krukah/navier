use serde::Deserialize;

use crate::account::RawPosition;

/// One `assetPositions` element: the position nested under `position`.
#[derive(Deserialize)]
pub(crate) struct RawAssetPosition {
    pub(crate) position: RawPosition,
}
