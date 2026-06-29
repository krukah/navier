mod scalar {
    use crate::Pxx;

    #[test]
    fn mantissa_round_trips() {
        assert_eq!(Pxx::from_mantissa(123_456_789).mantissa(), 123_456_789);
    }

    #[test]
    fn decimal_strings_parse_exactly() {
        assert_eq!(
            Pxx::from_decimal_str("104250.0").unwrap().as_f64(),
            104_250.0
        );
        assert_eq!(Pxx::from_decimal_str("0.04321").unwrap().as_f64(), 0.043_21);
        assert_eq!(
            Pxx::from_decimal_str("142").unwrap(),
            Pxx::from_mantissa(142 * 100_000_000)
        );
    }

    #[test]
    fn decimal_strings_reject_garbage() {
        assert!(Pxx::from_decimal_str("").is_err());
        assert!(Pxx::from_decimal_str("abc").is_err());
        assert!(Pxx::from_decimal_str("1.2.3").is_err());
        assert!(Pxx::from_decimal_str("0").is_err()); // non-positive price
        assert!(Pxx::from_decimal_str("1.123456789").is_err()); // too many fractional digits
    }
}

mod quote {
    use crate::{AssetId, Instrument, Side};

    fn btc() -> Instrument {
        // BTC-like: szDecimals = 5 ⇒ max 1 price decimal, and <=5 sig figs.
        Instrument::builder(AssetId::new(0), "BTC")
            .sz_decimals(5)
            .max_leverage(50)
            .build()
    }

    fn sol() -> Instrument {
        // SOL-like: szDecimals = 2 ⇒ max 4 price decimals.
        Instrument::builder(AssetId::new(2), "SOL")
            .sz_decimals(2)
            .max_leverage(20)
            .build()
    }

    #[test]
    fn rejects_non_finite_and_non_positive_price() {
        let i = btc();
        assert!(i.price(f64::NAN).nearest().is_err());
        assert!(i.price(f64::INFINITY).nearest().is_err());
        assert!(i.price(0.0).nearest().is_err());
        assert!(i.price(-1.0).nearest().is_err());
    }

    #[test]
    fn rounds_to_five_sig_figs_for_btc() {
        // 50000.123 has too many sig figs (and decimals): nearest valid is the integer.
        assert_eq!(
            btc().price(50_000.123).nearest().unwrap().as_f64(),
            50_000.0
        );
    }

    #[test]
    fn respects_decimal_cap_for_sol() {
        // SOL max 4 decimals; non-integer ⇒ also capped to 5 sig figs ⇒ 142.12.
        assert_eq!(sol().price(142.123456).nearest().unwrap().as_f64(), 142.12);
    }

    #[test]
    fn passive_rounds_by_side() {
        let i = sol();
        assert!(
            i.price(142.126).passive(Side::Ask).unwrap()
                >= i.price(142.126).passive(Side::Bid).unwrap()
        );
        assert_eq!(
            i.price(142.126).passive(Side::Bid).unwrap(),
            i.price(142.126).down().unwrap()
        );
        assert_eq!(
            i.price(142.126).passive(Side::Ask).unwrap(),
            i.price(142.126).up().unwrap()
        );
    }
}
