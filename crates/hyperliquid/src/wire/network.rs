//! Mainnet vs testnet — the one config toggle that changes wire-critical signing bytes.

/// The HL network. Selects the EIP712 phantom-agent `source` byte (`"a"`/`"b"`, HYPERLIQUID
/// §4.1) and, for user-signed actions, the `hyperliquidChain` field (§4.2). Mixing the two
/// yields a valid-looking signature the venue rejects (§0), so it is threaded from one config
/// root into every signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    /// Production.
    Mainnet,
    /// Test network.
    Testnet,
}

impl Network {
    /// The phantom-agent `source`: `"a"` mainnet, `"b"` testnet (HYPERLIQUID §4.1).
    #[must_use]
    pub fn source(self) -> &'static str {
        match self {
            Self::Mainnet => "a",
            Self::Testnet => "b",
        }
    }

    /// The user-signed `hyperliquidChain`: `"Mainnet"`/`"Testnet"` (HYPERLIQUID §4.2).
    #[must_use]
    pub fn chain(self) -> &'static str {
        match self {
            Self::Mainnet => "Mainnet",
            Self::Testnet => "Testnet",
        }
    }

    /// The REST base URL (HYPERLIQUID §0). `info`/`exchange` are paths under it.
    #[must_use]
    pub fn rest_url(self) -> &'static str {
        match self {
            Self::Mainnet => "https://api.hyperliquid.xyz",
            Self::Testnet => "https://api.hyperliquid-testnet.xyz",
        }
    }

    /// The WebSocket URL (HYPERLIQUID §0) — market-data subs and the outbound `post` channel.
    #[must_use]
    pub fn ws_url(self) -> &'static str {
        match self {
            Self::Mainnet => "wss://api.hyperliquid.xyz/ws",
            Self::Testnet => "wss://api.hyperliquid-testnet.xyz/ws",
        }
    }
}
