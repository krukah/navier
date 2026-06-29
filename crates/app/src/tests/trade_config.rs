use crate::trade_config::TradeConfig;

/// The committed `config/trade.toml` parses and every typed builder accepts it (no edge-conversion
/// panic). Loading from the literal keeps the test hermetic while still checking the real file.
#[test]
fn the_committed_config_loads_and_builds_every_object() {
    let config: TradeConfig = toml::from_str(include_str!("../../../../config/trade.toml"))
        .expect("committed trade.toml parses");
    assert_eq!(config.coins(), ["ETH"]);
    assert_eq!(config.dead_man_lead_ms(), 15_000);
    assert_eq!(config.dead_man_refresh(), std::time::Duration::from_secs(6));
    let _ = config.mm_params();
    let _ = config.budget();
    let _ = config.limits();
    let _ = config.oms();
}

/// The optional `[margin]` section parses, and `cross` defaults to true when omitted.
#[test]
fn margin_section_parses_with_cross_defaulting_true() {
    let with = "coins=[\"ETH\"]\n\
        [strategy]\nhalf=1.0\nstep=0.5\nrungs=3\nsize=0.05\n\
        [margin]\nleverage=10\n\
        [budget]\nmax_levels=6\nmax_notional=700.0\n\
        [risk]\nprice_band_bps=500\nmax_level_qty=0.08\nmax_level_notional=150.0\ninventory_cap=0.4\n\
        [oms]\nprice_tol=0.5\nqty_tol=0.001\n\
        [dead_man]\nlead_ms=15000\nrefresh_secs=6\n";
    let config: TradeConfig = toml::from_str(with).expect("parses");
    assert_eq!(
        config.margin(),
        Some((true, 10)),
        "cross defaults true; leverage read"
    );
}

/// Omitting `[margin]` entirely leaves leverage untouched (None), so existing configs still load.
#[test]
fn margin_section_is_optional() {
    let without = "coins=[\"ETH\"]\n\
        [strategy]\nhalf=1.0\nstep=0.5\nrungs=3\nsize=0.05\n\
        [budget]\nmax_levels=6\nmax_notional=700.0\n\
        [risk]\nprice_band_bps=500\nmax_level_qty=0.08\nmax_level_notional=150.0\ninventory_cap=0.4\n\
        [oms]\nprice_tol=0.5\nqty_tol=0.001\n\
        [dead_man]\nlead_ms=15000\nrefresh_secs=6\n";
    let config: TradeConfig = toml::from_str(without).expect("parses");
    assert_eq!(config.margin(), None);
}
