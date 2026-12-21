mod universe {
    use crate::{AssetId, Instrument, Universe};

    #[test]
    fn resolves_both_directions() {
        let u = Universe::new(vec![Instrument::btc(), Instrument::sol()]);
        assert_eq!(u.resolve("SOL"), Some(AssetId::new(2)));
        assert_eq!(u.resolve("DOGE"), None);
        assert_eq!(u.name(AssetId::new(0)), Some("BTC"));
        assert_eq!(u.name(AssetId::new(9)), None);
        assert_eq!(u.coins(), vec!["BTC".to_string(), "SOL".to_string()]);
    }
}

mod tiers {
    use crate::{AssetId, Instrument, MarginTier, Notional};

    #[test]
    fn max_leverage_steps_down_by_notional() {
        let btc = Instrument::builder(AssetId::new(0), "BTC")
            .sz_decimals(5)
            .max_leverage(50)
            .margin_tiers(vec![
                MarginTier::new(Notional::usd("0"), 50),
                MarginTier::new(Notional::usd("150000000"), 25),
            ])
            .build();
        // Below the second tier's lower bound → first tier; at/above → reduced.
        assert_eq!(btc.max_leverage_at(Notional::usd("100000")), 50);
        assert_eq!(btc.max_leverage_at(Notional::usd("150000000")), 25);
        assert_eq!(btc.max_leverage_at(Notional::usd("200000000")), 25);
    }

    #[test]
    fn no_tiers_falls_back_to_flat_max() {
        let sol = Instrument::builder(AssetId::new(2), "SOL").max_leverage(20).build();
        assert!(sol.margin_tiers().is_empty());
        assert_eq!(sol.max_leverage_at(Notional::usd("1000000")), 20);
    }
}
