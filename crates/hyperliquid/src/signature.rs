//! An secp256k1 signature in HL wire shape (`{r,s,v}`).

use alloy_primitives::U256;
use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};

/// A signature over an L1 or user-signed action (HYPERLIQUID §4.1). `r`/`s` are the secp256k1
/// scalars; `v` is the recovery id in HL's `27`/`28` convention. The action envelope (WP-5)
/// serializes `r`/`s` as minimal-length 0x-hex and `v` as an integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signature {
    r: U256,
    s: U256,
    v: u8,
}

impl Signature {
    /// Construct from the secp256k1 scalars and the `27`/`28` recovery id.
    pub(crate) fn new(r: U256, s: U256, v: u8) -> Self {
        Self { r, s, v }
    }

    /// `r` as minimal-length 0x-hex (matches the SDK's `to_hex(int)` — no leading zeros).
    pub fn r_hex(&self) -> String {
        minimal_hex(self.r)
    }

    /// `s` as minimal-length 0x-hex.
    pub fn s_hex(&self) -> String {
        minimal_hex(self.s)
    }

    /// The recovery id (`27`/`28`).
    pub fn v(&self) -> u8 {
        self.v
    }
}

/// Serializes to the venue's `{"r":<hex>,"s":<hex>,"v":<int>}` (HYPERLIQUID §4.1) — minimal-length
/// 0x-hex scalars and the integer recovery id. This JSON rides the `/exchange` body and the WS
/// `post` payload; it is never msgpacked (only the action is, for the hash).
impl Serialize for Signature {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sig = serializer.serialize_struct("Signature", 3)?;
        sig.serialize_field("r", &self.r_hex())?;
        sig.serialize_field("s", &self.s_hex())?;
        sig.serialize_field("v", &self.v)?;
        sig.end()
    }
}

/// Minimal-length lowercase 0x-hex of a scalar (leading zeros stripped, `0` for zero) — the
/// `eth_utils.to_hex(int)` convention the venue and the golden vectors use.
fn minimal_hex(x: U256) -> String {
    let full = format!("{x:x}");
    let trimmed = full.trim_start_matches('0');
    if trimmed.is_empty() {
        "0x0".to_string()
    } else {
        format!("0x{trimmed}")
    }
}
