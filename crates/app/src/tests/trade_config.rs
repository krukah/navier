use crate::trade_config::TradeConfig;

/// The committed `config/trade.toml` parses and every typed builder accepts it (no edge-conversion
/// panic). Loading from the literal keeps the test hermetic while still checking the real file.
#[test]
fn the_committed_config_loads_and_builds_every_object() {
    let config: TradeConfig = toml::from_str(include_str!("../../../../config/trade.toml"))
        .expect("committed trade.toml parses");
    assert_eq!(config.coins(), ["BTC", "ETH", "SOL"]);
    assert_eq!(config.dead_man_lead_ms(), 15_000);
    assert_eq!(config.dead_man_refresh(), std::time::Duration::from_secs(6));
    let _ = config.mm_params();
    let _ = config.budget();
    let _ = config.limits();
    let _ = config.oms();
}
