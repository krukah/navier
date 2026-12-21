mod cvd {
    use base::{MonoInstant, Side};

    use crate::CVD;
    use crate::tests::fixture::Fixture;

    #[test]
    fn cumulative_sums_signed_volume_in_order() {
        let mut cvd = CVD::new();
        cvd.update(Side::Bid, Fixture::qty(3.0), MonoInstant::new(1)); // +3
        cvd.update(Side::Ask, Fixture::qty(1.0), MonoInstant::new(2)); // −1
        cvd.update(Side::Bid, Fixture::qty(2.0), MonoInstant::new(3)); // +2
        assert!((cvd.cvd() - 4.0).abs() <= 1e-9);
    }

    #[test]
    fn flow_is_the_windowed_first_difference() {
        let mut cvd = CVD::new();
        cvd.update(Side::Bid, Fixture::qty(5.0), MonoInstant::new(10)); // CVD = 5
        cvd.update(Side::Ask, Fixture::qty(2.0), MonoInstant::new(20)); // CVD = 3
        cvd.update(Side::Bid, Fixture::qty(4.0), MonoInstant::new(30)); // CVD = 7
        // Window 15ns at now=30 ⇒ cutoff 15: baseline is the t=10 sample (CVD 5).
        assert!((cvd.flow(MonoInstant::new(30), 15) - 2.0).abs() <= 1e-9); // 7 − 5
        // A window covering all history has baseline 0 ⇒ flow == cumulative.
        assert!((cvd.flow(MonoInstant::new(30), u64::MAX) - 7.0).abs() <= 1e-9);
    }

    #[test]
    fn reseed_drops_pre_gap_window_but_keeps_cumulative() {
        let mut cvd = CVD::new();
        cvd.update(Side::Bid, Fixture::qty(5.0), MonoInstant::new(10));
        cvd.reseed();
        cvd.update(Side::Ask, Fixture::qty(1.0), MonoInstant::new(40)); // CVD = 4
        // The flow window cannot reach across the gap: baseline 0 over post-gap history.
        assert!((cvd.cvd() - 4.0).abs() <= 1e-9);
        assert!((cvd.flow(MonoInstant::new(40), 5) - 4.0).abs() <= 1e-9);
    }
}

mod depth_imbalance {
    use book::Book;

    use crate::tests::fixture::Fixture;
    use crate::{DepthImbalance, ExpDecay};

    #[test]
    fn golden_vector_matches_the_hand_checked_value() {
        // ρ=0.5, L=5: W_bid = 3 + 0.5·5 + 0.25·8 = 7.5; W_ask = 2 + 0.5·4 + 0.25·6 = 5.5.
        let i = DepthImbalance::new(5, ExpDecay::new(0.5))
            .of(&Fixture::reference())
            .unwrap();
        assert!((i - 7.5 / 13.0).abs() <= 1e-12);
    }

    #[test]
    fn reduces_to_best_level_imbalance_at_l_one() {
        // L=1 ignores depth: 3 / (3 + 2) = 0.6, the best-level I.
        let i = DepthImbalance::new(1, ExpDecay::new(0.5))
            .of(&Fixture::reference())
            .unwrap();
        assert!((i - 0.6).abs() <= 1e-12);
    }

    #[test]
    fn empty_book_has_no_imbalance() {
        assert_eq!(DepthImbalance::new(5, ExpDecay::new(0.5)).of(&Book::new()), None);
    }
}

mod fair {
    use book::Book;

    use crate::Fair;
    use crate::Micro;
    use crate::tests::fixture::Fixture;

    #[test]
    fn closed_form_matches_the_hand_checked_golden_vector() {
        let fair = Fair::from_book(&Fixture::golden());
        assert_eq!(fair.mid(), Some(100.25));
        assert_eq!(fair.spread(), Some(0.5));
        assert_eq!(fair.imbalance(), Some(0.6)); // 3 / (3 + 2)
        assert_eq!(fair.microprice(), Some(100.3)); // 0.6·100.5 + 0.4·100.0
        assert_eq!(fair.microprice(), fair.microprice()); // P_micro := P_wmid stand-in
        assert!(!fair.degraded());
    }

    #[test]
    fn calibrated_microprice_applies_g_of_i_else_falls_back() {
        // golden: mid 100.25, imbalance 0.6 → bin ⌊0.6·10⌋ = 6. A table with g[6] = 0.2 anchors
        // P_micro = M + g = 100.45, distinct from the weighted-mid stand-in 100.3.
        let mut g = vec![0.0; 10];
        g[6] = 0.2;
        let micro = Micro::new(g);
        let fair = Fair::with_micro(&Fixture::golden(), Some(&micro));
        assert_eq!(fair.microprice(), Some(100.45));
        // No table ⇒ the weighted-mid stand-in; a degraded book ⇒ None (never panics).
        assert_eq!(Fair::with_micro(&Fixture::golden(), None).microprice(), Some(100.3));
        assert_eq!(Fair::with_micro(&Book::new(), Some(&micro)).microprice(), None);
    }

    #[test]
    fn empty_book_is_degraded_with_no_fair_value() {
        let fair = Fair::from_book(&Book::new());
        assert_eq!(fair.mid(), None);
        assert_eq!(fair.imbalance(), None);
        assert_eq!(fair.microprice(), None);
        assert!(fair.degraded());
    }

    #[test]
    fn locked_touch_has_mid_but_no_imbalance_anchor() {
        // Zero resting size on both touches: mid/spread defined, imbalance undefined.
        let mut book = Book::new();
        book.apply_snapshot(&[Fixture::lvl(100.0, 0.0)], &[Fixture::lvl(101.0, 0.0)]);
        let fair = Fair::from_book(&book);
        assert_eq!(fair.mid(), Some(100.5));
        assert_eq!(fair.imbalance(), None);
        assert_eq!(fair.microprice(), None);
        assert!(fair.degraded());
    }
}

mod multi_ofi {
    use base::MonoInstant;

    use crate::tests::fixture::Fixture;
    use crate::{ExpDecay, MultiOfi};

    const ALL: u64 = u64::MAX;

    #[test]
    fn reduces_to_best_level_at_l_one() {
        let mut ofi = MultiOfi::new(1, ExpDecay::new(0.5));
        ofi.update(&[Fixture::lvl(100.0, 5.0)], &[Fixture::lvl(101.0, 3.0)], MonoInstant::new(1)); // seed → 0
        assert!((ofi.ofi(MonoInstant::new(1), ALL) - 0.0).abs() <= 1e-9);
        // Best bid size +3 at the same price ⇒ +3 (w_0 = 1).
        ofi.update(&[Fixture::lvl(100.0, 8.0)], &[Fixture::lvl(101.0, 3.0)], MonoInstant::new(2));
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 3.0).abs() <= 1e-9);
    }

    #[test]
    fn weights_a_deeper_level_change_by_rho() {
        let mut ofi = MultiOfi::new(2, ExpDecay::new(0.5)); // ρ=0.5 ⇒ w_0=1, w_1=0.5
        ofi.update(
            &[Fixture::lvl(100.0, 5.0), Fixture::lvl(99.0, 3.0)],
            &[Fixture::lvl(101.0, 4.0), Fixture::lvl(102.0, 6.0)],
            MonoInstant::new(1),
        );
        // Level-2 bid size 3 → 7 (Δ+4), everything else unchanged ⇒ 0.5·4 = 2.0.
        ofi.update(
            &[Fixture::lvl(100.0, 5.0), Fixture::lvl(99.0, 7.0)],
            &[Fixture::lvl(101.0, 4.0), Fixture::lvl(102.0, 6.0)],
            MonoInstant::new(2),
        );
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 2.0).abs() <= 1e-9);
    }

    #[test]
    fn a_level_appearing_and_disappearing_contributes_its_size() {
        let mut ofi = MultiOfi::new(2, ExpDecay::new(0.5));
        ofi.update(&[Fixture::lvl(100.0, 5.0)], &[Fixture::lvl(101.0, 4.0)], MonoInstant::new(1)); // seed, only 1 bid level
        // A second bid level appears ⇒ +3 at rank 1 (w_1=0.5) ⇒ 1.5.
        ofi.update(
            &[Fixture::lvl(100.0, 5.0), Fixture::lvl(99.0, 3.0)],
            &[Fixture::lvl(101.0, 4.0)],
            MonoInstant::new(2),
        );
        assert!((ofi.ofi(MonoInstant::new(2), 1) - 1.5).abs() <= 1e-9);
        // It disappears again ⇒ −3 at rank 1 ⇒ −1.5 over a tight window.
        ofi.update(&[Fixture::lvl(100.0, 5.0)], &[Fixture::lvl(101.0, 4.0)], MonoInstant::new(3));
        assert!((ofi.ofi(MonoInstant::new(3), 1) - (-1.5)).abs() <= 1e-9);
    }
}

mod ofi {
    use base::MonoInstant;

    use crate::Ofi;
    use crate::tests::fixture::Fixture;

    const ALL: u64 = u64::MAX;

    #[test]
    fn seed_contributes_zero_then_sums_in_event_order() {
        let mut ofi = Ofi::new();
        ofi.update(Some(Fixture::lvl(100.0, 5.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(1)); // seed → 0
        assert!((ofi.ofi(MonoInstant::new(1), ALL) - 0.0).abs() <= 1e-9);

        // Bid size +3 at the same price; ask unchanged ⇒ e = +3.
        ofi.update(Some(Fixture::lvl(100.0, 8.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(2));
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 3.0).abs() <= 1e-9);

        // Best ask moves down 101→100.5 ⇒ new supply −q^a = −4; bid unchanged ⇒ e = −4.
        ofi.update(Some(Fixture::lvl(100.0, 8.0)), Some(Fixture::lvl(100.5, 4.0)), MonoInstant::new(3));
        assert!((ofi.ofi(MonoInstant::new(3), ALL) - (-1.0)).abs() <= 1e-9); // 3 − 4

        // Best bid moves down 100→99 ⇒ demand pulled −q^b⁻ = −8; ask unchanged ⇒ e = −8.
        ofi.update(Some(Fixture::lvl(99.0, 6.0)), Some(Fixture::lvl(100.5, 4.0)), MonoInstant::new(4));
        assert!((ofi.ofi(MonoInstant::new(4), ALL) - (-9.0)).abs() <= 1e-9); // −1 − 8
    }

    #[test]
    fn ask_up_move_pulls_supply_with_positive_sign() {
        let mut ofi = Ofi::new();
        ofi.update(Some(Fixture::lvl(100.0, 5.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(1)); // seed
        // Best ask moves up 101→102 ⇒ supply pulled +q^a⁻ = +3; bid unchanged ⇒ e = +3.
        ofi.update(Some(Fixture::lvl(100.0, 5.0)), Some(Fixture::lvl(102.0, 7.0)), MonoInstant::new(2));
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 3.0).abs() <= 1e-9);
    }

    #[test]
    fn window_excludes_aged_out_contributions() {
        let mut ofi = Ofi::new();
        ofi.update(Some(Fixture::lvl(100.0, 5.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(10)); // seed → 0
        ofi.update(Some(Fixture::lvl(100.0, 9.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(20)); // +4
        ofi.update(Some(Fixture::lvl(100.0, 11.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(40)); // +2
        // Window 15ns at now=40 ⇒ cutoff 25: only the t=40 contribution survives.
        assert!((ofi.ofi(MonoInstant::new(40), 15) - 2.0).abs() <= 1e-9);
    }

    #[test]
    fn reseed_sets_prior_without_contributing_and_clears_window() {
        let mut ofi = Ofi::new();
        ofi.update(Some(Fixture::lvl(100.0, 5.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(1));
        ofi.update(Some(Fixture::lvl(100.0, 9.0)), Some(Fixture::lvl(101.0, 3.0)), MonoInstant::new(2)); // +4
        ofi.reseed(Some(Fixture::lvl(200.0, 1.0)), Some(Fixture::lvl(201.0, 1.0)));
        // Post-reseed window is empty; the next update differences against the reseed touch.
        assert!((ofi.ofi(MonoInstant::new(3), ALL) - 0.0).abs() <= 1e-9);
        ofi.update(Some(Fixture::lvl(200.0, 4.0)), Some(Fixture::lvl(201.0, 1.0)), MonoInstant::new(4)); // +3
        assert!((ofi.ofi(MonoInstant::new(4), ALL) - 3.0).abs() <= 1e-9);
    }
}

mod vpin {
    use crate::tests::fixture::Fixture;
    use crate::{Normal, Vpin};

    #[test]
    fn none_until_the_window_is_full() {
        let mut v = Vpin::new(Fixture::usd(100.0), 4, Normal);
        // Two closed buckets (open 100 → close 110, then → 100); window of 4 not yet full.
        v.update(Fixture::px(100.0), Fixture::qty(0.5)); // open 100, filled 50
        v.update(Fixture::px(110.0), Fixture::qty(1.0)); // crosses → close b1 at 110 (ΔP +10)
        v.update(Fixture::px(100.0), Fixture::qty(1.0)); // crosses → close b2 at 100 (ΔP −10)
        assert_eq!(v.vpin(), None);
    }

    #[test]
    fn alternating_moves_give_the_hand_checked_value() {
        // ΔP = [+10, −10, +10, −10] ⇒ σ = 10, ΔP/σ = ±1, VPIN = |1 − 2·Φ(1)| = erf(1/√2).
        let mut v = Vpin::new(Fixture::usd(100.0), 4, Normal);
        v.update(Fixture::px(100.0), Fixture::qty(0.5)); // open b1 = 100
        v.update(Fixture::px(110.0), Fixture::qty(1.0)); // close b1 @110 (+10), open b2 @110
        v.update(Fixture::px(100.0), Fixture::qty(1.0)); // close b2 @100 (−10), open b3 @100
        v.update(Fixture::px(110.0), Fixture::qty(1.0)); // close b3 @110 (+10), open b4 @110
        v.update(Fixture::px(100.0), Fixture::qty(1.0)); // close b4 @100 (−10)
        assert!((v.vpin().unwrap() - 0.682_689).abs() <= 1e-4);
    }

    #[test]
    fn flat_buckets_are_not_toxic() {
        // Price never moves ⇒ every ΔP = 0 ⇒ σ = 0 ⇒ VPIN = 0.
        let mut v = Vpin::new(Fixture::usd(100.0), 2, Normal);
        for _ in 0..6 {
            v.update(Fixture::px(100.0), Fixture::qty(1.0));
        }
        assert_eq!(v.vpin(), Some(0.0));
    }
}
