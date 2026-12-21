//! The `request` body of a WS `post` frame.

use serde::Serialize;

use crate::ExchangeRequest;

/// `{type:"action", payload:<ExchangeRequest>}`.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PostBody {
    #[serde(rename = "type")]
    kind: &'static str,
    payload: ExchangeRequest,
}

impl PostBody {
    pub(crate) fn action(payload: ExchangeRequest) -> Self {
        Self {
            kind: "action",
            payload,
        }
    }
}
