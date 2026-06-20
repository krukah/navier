mod universe {
    use crate::{AssetId, Instrument, Universe};

    fn universe() -> Universe {
        Universe::new(vec![
            Instrument::new(AssetId::new(0), "BTC", 5, 50),
            Instrument::new(AssetId::new(2), "SOL", 2, 20),
        ])
    }

    #[test]
    fn resolves_both_directions() {
        let u = universe();
        assert_eq!(u.resolve("SOL"), Some(AssetId::new(2)));
        assert_eq!(u.resolve("DOGE"), None);
        assert_eq!(u.name(AssetId::new(0)), Some("BTC"));
        assert_eq!(u.name(AssetId::new(9)), None);
        assert_eq!(u.coins(), vec!["BTC".to_string(), "SOL".to_string()]);
    }
}
