use hyperliquid::Signature;

/// An SDK signature: minimal 0x-hex `r`/`s` and the `27`/`28` recovery id.
#[derive(serde::Deserialize)]
pub(crate) struct Sig {
    r: String,
    s: String,
    v: u8,
}

impl Sig {
    pub(crate) fn assert_matches(&self, sig: &Signature, label: &str) {
        assert_eq!(sig.r_hex(), self.r(), "{label} r");
        assert_eq!(sig.s_hex(), self.s(), "{label} s");
        assert_eq!(sig.v(), self.v(), "{label} v");
    }

    const fn r(&self) -> &str {
        self.r.as_str()
    }

    const fn s(&self) -> &str {
        self.s.as_str()
    }

    const fn v(&self) -> u8 {
        self.v
    }
}
