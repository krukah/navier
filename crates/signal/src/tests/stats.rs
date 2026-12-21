mod ewma_vol {
    use crate::{EwmaVol, VolEstimator};

    #[test]
    fn first_return_seeds_the_variance() {
        let mut e = EwmaVol::new(10);
        e.update(0.02, 5);
        assert!((e.variance() - 0.0004).abs() <= 1e-12); // r² = 0.02²
    }

    #[test]
    fn half_life_halves_the_old_weight() {
        // dt == halflife ⇒ λ = ½: v = ½·r1² + ½·r2².
        let mut e = EwmaVol::new(10);
        e.update(0.02, 0); // seed v = 4e-4
        e.update(0.0, 10); // r2 = 0 ⇒ v = ½·4e-4 + ½·0 = 2e-4
        assert!((e.variance() - 0.0002).abs() <= 1e-12);
    }
}

mod exp_decay {
    use crate::{ExpDecay, LevelWeights};

    #[test]
    fn halves_each_level_at_rho_one_half() {
        let w = ExpDecay::new(0.5);
        assert_eq!(w.weight(0), 1.0);
        assert_eq!(w.weight(1), 0.5);
        assert_eq!(w.weight(2), 0.25);
    }
}

mod normal {
    use crate::{CDF, Normal};

    #[test]
    fn matches_known_values_and_is_symmetric() {
        let n = Normal;
        assert!((n.cdf(0.0) - 0.5).abs() <= 1e-9);
        assert!((n.cdf(1.0) - 0.841_344_746).abs() <= 1e-6);
        assert!((n.cdf(-1.0) - (1.0 - n.cdf(1.0))).abs() <= 1e-9); // Φ(−x) = 1 − Φ(x)
        assert!(n.cdf(8.0) > 0.999_999);
        assert!(n.cdf(-8.0) < 0.000_001);
    }
}

mod sigma {
    use base::MonoInstant;

    use crate::{EwmaVol, Horizon, Sigma};

    const S: u64 = 1_000_000_000; // one second in nanos

    impl Sigma<EwmaVol> {
        fn horizons() -> Self {
            Sigma::ewma(10 * S, 60 * S, 1800 * S)
        }
    }

    #[test]
    fn no_sigma_before_a_return() {
        let mut s = Sigma::horizons();
        s.update(100.0, MonoInstant::new(0));
        assert_eq!(s.sigma(Horizon::Quote), None);
    }

    #[test]
    fn one_return_seeds_price_unit_sigma() {
        let mut s = Sigma::horizons();
        s.update(100.0, MonoInstant::new(0));
        s.update(101.0, MonoInstant::new(S));
        // σ_return = |ln(1.01)|, σ_price = σ_return · mid.
        let want = (101.0_f64 / 100.0).ln().abs() * 101.0;
        assert!((s.sigma(Horizon::Quote).unwrap() - want).abs() <= 1e-9);
        // All horizons equal on the seed (the first return ignores λ).
        assert_eq!(s.sigma(Horizon::Quote), s.sigma(Horizon::Carry));
    }

    #[test]
    fn shorter_halflife_weights_the_recent_move_more() {
        // A small move then a larger move 10s later: the short (Quote) horizon weights the
        // recent larger return more than the long (Carry) horizon → higher σ.
        let mut s = Sigma::horizons();
        s.update(100.0, MonoInstant::new(0));
        s.update(101.0, MonoInstant::new(S)); // small return, seeds all
        s.update(104.0, MonoInstant::new(11 * S)); // larger return, dt = 10s
        assert!(s.sigma(Horizon::Quote).unwrap() > s.sigma(Horizon::Carry).unwrap());
    }
}
