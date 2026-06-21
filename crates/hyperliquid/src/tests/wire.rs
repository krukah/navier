mod wire_decimal {
    use crate::wire_decimal;

    #[test]
    fn formats_like_float_to_wire() {
        assert_eq!(wire_decimal(5_000_000_000_000), "50000"); // 50000.0 → integer, no dot
        assert_eq!(wire_decimal(5_000_100_000_000), "50001"); // 50001.0
        assert_eq!(wire_decimal(100_000), "0.001"); // 0.001
        assert_eq!(wire_decimal(200_000), "0.002"); // 0.002
        assert_eq!(wire_decimal(167_010_000_000), "1670.1"); // 1670.1
        assert_eq!(wire_decimal(1_470_000), "0.0147"); // 0.0147 (leading frac zero kept)
        assert_eq!(wire_decimal(1), "0.00000001"); // one tick at 8 dp
        assert_eq!(wire_decimal(0), "0");
    }

    /// Round to HL's 5 significant figures, directionally (bid floors, ask ceils — never crosses).
    #[test]
    fn round_px_to_five_sig_figs_directionally() {
        use crate::round_px;
        // 1730.847 (7 sig figs): bid floors to 1730.8, ask ceils to 1730.9.
        assert_eq!(round_px(173_084_700_000, true), 173_080_000_000);
        assert_eq!(round_px(173_084_700_000, false), 173_090_000_000);
        // already ≤5 sig figs → unchanged (idempotent), either direction.
        assert_eq!(round_px(173_080_000_000, true), 173_080_000_000);
        // integer price (BTC 100000) passes through.
        assert_eq!(round_px(10_000_000_000_000, false), 10_000_000_000_000);
        assert_eq!(round_px(0, true), 0);
    }

    /// `wire_decimal` is the exact inverse of `base`'s venue-string parse — this is the contract
    /// that keeps the two scales locked together regardless of `base::SCALE_DECIMALS`.
    #[test]
    fn inverse_of_from_decimal_str() {
        for mantissa in [
            1i64,
            100_000,
            200_000,
            1_470_000,
            167_010_000_000,
            5_000_100_000_000,
        ] {
            let string = wire_decimal(mantissa);
            assert_eq!(
                base::Pxx::from_decimal_str(&string).unwrap().mantissa(),
                mantissa,
                "{string}"
            );
        }
    }
}
