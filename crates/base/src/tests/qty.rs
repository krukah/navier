mod scalar {
    use crate::Qty;

    #[test]
    fn decimal_strings_parse_exactly() {
        // Size zero is a valid level removal.
        assert_eq!(Qty::from_decimal_str("0").unwrap().mantissa(), 0);
        assert_eq!(Qty::from_decimal_str("1.25").unwrap().as_f64(), 1.25);
    }
}

mod quote {
    use crate::{AssetId, Instrument};

    fn btc() -> Instrument {
        Instrument::builder(AssetId::new(0), "BTC")
            .sz_decimals(5)
            .max_leverage(50)
            .build()
    }

    fn sol() -> Instrument {
        Instrument::builder(AssetId::new(2), "SOL")
            .sz_decimals(2)
            .max_leverage(20)
            .build()
    }

    #[test]
    fn rejects_non_finite_and_non_positive_qty() {
        let i = btc();
        assert!(i.qty(f64::NAN).nearest().is_err());
        assert!(i.qty(0.0).nearest().is_err());
        assert!(i.qty(-0.5).nearest().is_err());
    }

    #[test]
    fn rounds_to_sz_decimals() {
        // SOL szDecimals = 2: 1.2399 -> 1.24 nearest, 1.23 down.
        assert_eq!(sol().qty(1.2399).nearest().unwrap().as_f64(), 1.24);
        assert_eq!(sol().qty(1.2399).down().unwrap().as_f64(), 1.23);
    }
}

mod signed {
    use crate::{Qty, Side, SignedQty};

    #[test]
    fn sign_follows_side() {
        let long = SignedQty::new(Side::Bid, Qty::from_mantissa(500));
        let short = SignedQty::new(Side::Ask, Qty::from_mantissa(500));
        assert_eq!(long.mantissa(), 500);
        assert_eq!(short.mantissa(), -500);
        assert_eq!(long.side(), Some(Side::Bid));
        assert_eq!(short.side(), Some(Side::Ask));
        assert_eq!(SignedQty::zero().side(), None);
    }
}
