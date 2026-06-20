mod dead_mans_switch {
    use base::WallMs;

    use crate::{DeadMansSwitch, ScheduleCancelAction};

    fn ms(v: u64) -> WallMs {
        WallMs::new(v)
    }

    #[test]
    fn first_refresh_arms_lead_ms_out() {
        let mut switch = DeadMansSwitch::new(10_000);
        assert_eq!(
            switch.refresh(ms(1_000_000)),
            Some(ScheduleCancelAction::new(Some(1_010_000)))
        );
    }

    #[test]
    fn a_refresh_inside_the_5s_floor_is_skipped() {
        let mut switch = DeadMansSwitch::new(10_000);
        switch.refresh(ms(1_000_000));
        assert_eq!(switch.refresh(ms(1_004_999)), None); // 4.999s later — too soon
        assert_eq!(
            switch.refresh(ms(1_005_000)), // exactly 5s later — allowed, re-armed
            Some(ScheduleCancelAction::new(Some(1_015_000)))
        );
    }

    #[test]
    fn lead_is_clamped_up_to_the_5s_minimum_future() {
        let mut switch = DeadMansSwitch::new(1_000); // below the 5s floor
        assert_eq!(
            switch.refresh(ms(0)),
            Some(ScheduleCancelAction::new(Some(5_000)))
        );
    }

    #[test]
    fn disarm_removes_the_schedule_and_respects_spacing() {
        let mut switch = DeadMansSwitch::new(10_000);
        switch.refresh(ms(0));
        assert_eq!(switch.disarm(ms(4_000)), None); // too soon after the arm
        assert_eq!(
            switch.disarm(ms(5_000)),
            Some(ScheduleCancelAction::new(None))
        );
    }
}

mod exchange {
    use serde_json::json;

    use crate::{AgentWallet, ExchangeRequest, L1Action, Network, OrderAction, OrderWire, Tif};
    use alloy_primitives::Address;

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    fn order() -> L1Action {
        L1Action::Order(OrderAction::new(vec![OrderWire::new(
            1,
            true,
            "100".to_string(),
            "100".to_string(),
            false,
            Tif::Gtc,
            None,
        )]))
    }

    #[test]
    fn body_matches_the_sdk_order_vector_with_no_vault_or_expiry() {
        let wallet = AgentWallet::from_hex(KEY, Network::Mainnet).unwrap();
        let request = ExchangeRequest::sign(&wallet, order(), 0, None, None).unwrap();
        let value = serde_json::to_value(&request).unwrap();
        // Reproduces SDK test_l1_action_signing_order_matches (mainnet r/s/v), no extra keys.
        assert_eq!(
            value,
            json!({
                "action": {"type": "order", "orders": [{"a": 1, "b": true, "p": "100", "s": "100", "r": false, "t": {"limit": {"tif": "Gtc"}}}], "grouping": "na"},
                "nonce": 0,
                "signature": {
                    "r": "0xd65369825a9df5d80099e513cce430311d7d26ddf477f5b3a33d2806b100d78e",
                    "s": "0x2b54116ff64054968aa237c20ca9ff68000f977c93289157748a3162b6ea940e",
                    "v": 28
                }
            })
        );
    }

    #[test]
    fn a_vault_serializes_lowercase_hex_under_vault_address() {
        let wallet = AgentWallet::from_hex(KEY, Network::Mainnet).unwrap();
        let vault: Address = "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
            .parse()
            .unwrap();
        let request = ExchangeRequest::sign(&wallet, order(), 7, Some(vault), None).unwrap();
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(
            value["vaultAddress"],
            "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
        );
        assert_eq!(value["nonce"], 7);
        assert!(value.get("expiresAfter").is_none());
    }
}

mod execution {
    use base::{AssetId, Cloid, Exec, Pxx, Qty, Side, WallClock, WallMs};
    use tokio::sync::mpsc;
    use tokio::sync::mpsc::Sender;
    use venue::{ExecutionSink, OrderAction, OrderPlan, PlaceOrder, VenueError};

    use crate::{AgentWallet, ExchangeRequest, Execution, Network};

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";
    const BTC: AssetId = AssetId::new(0);

    struct FixedWall(u64);
    impl WallClock for FixedWall {
        fn now_unix_ms(&self) -> WallMs {
            WallMs::new(self.0)
        }
    }

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn place(cloid: u128) -> PlaceOrder {
        PlaceOrder {
            asset: BTC,
            side: Side::Bid,
            exec: Exec::new(px(50000.0), qty(0.001)),
            cloid: Cloid::new(cloid),
            reduce_only: false,
        }
    }

    fn sink(egress: Sender<ExchangeRequest>) -> Execution<FixedWall> {
        Execution::new(
            AgentWallet::from_hex(KEY, Network::Mainnet).unwrap(),
            FixedWall(1_700_000_000_000),
            egress,
        )
    }

    #[test]
    fn submit_signs_and_enqueues_one_request_per_action_at_the_wall_nonce() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut exec = sink(tx);
        let plan = OrderPlan {
            actions: vec![OrderAction::Place(vec![place(1)])],
        };
        exec.submit(&plan).unwrap();
        let request = rx.try_recv().expect("one enqueued request");
        assert_eq!(request.nonce(), 1_700_000_000_000);
        assert!(rx.try_recv().is_err(), "exactly one request");
    }

    #[test]
    fn a_cancel_only_plan_resolves_its_asset_from_a_prior_place() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut exec = sink(tx);
        exec.submit(&OrderPlan {
            actions: vec![OrderAction::Place(vec![place(1)])],
        })
        .unwrap();
        let _ = rx.try_recv(); // drain the place
        // Cancel by cloid only — no order-bearing action; asset must come from the index.
        exec.submit(&OrderPlan {
            actions: vec![OrderAction::CancelByCloid(vec![Cloid::new(1)])],
        })
        .unwrap();
        assert!(
            rx.try_recv().is_ok(),
            "cancel-only plan was signed and enqueued"
        );
    }

    #[test]
    fn an_unknown_cancel_only_plan_is_rejected_not_silently_dropped() {
        let (tx, _rx) = mpsc::channel(8);
        let mut exec = sink(tx);
        let err = exec
            .submit(&OrderPlan {
                actions: vec![OrderAction::CancelByCloid(vec![Cloid::new(99)])],
            })
            .unwrap_err();
        assert!(matches!(err, VenueError::Rejected(_)));
    }

    #[test]
    fn a_full_channel_is_backpressure_not_a_panic() {
        let (tx, _rx) = mpsc::channel(1); // capacity one, never drained
        let mut exec = sink(tx);
        // A plan with two actions (cancel then place) signs two requests; the second can't enqueue.
        let plan = OrderPlan {
            actions: vec![
                OrderAction::CancelByCloid(vec![]),
                OrderAction::Place(vec![place(1)]),
            ],
        };
        let err = exec.submit(&plan).unwrap_err();
        assert!(matches!(err, VenueError::Transport(_)));
    }
}

mod master_wallet {
    use alloy_primitives::Address;

    use crate::{MasterWallet, Network};

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    fn agent() -> Address {
        "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
            .parse()
            .unwrap()
    }

    /// Each case reproduces `hyperliquid-python-sdk`'s `sign_agent` for this key/agent/nonce.
    fn check(network: Network, name: &str, r: &str, s: &str, v: u8) {
        let master = MasterWallet::from_hex(KEY, network).unwrap();
        let (_, sig) = master
            .approve_agent(agent(), name, 1_700_000_000_000)
            .unwrap();
        assert_eq!(sig.r_hex(), r);
        assert_eq!(sig.s_hex(), s);
        assert_eq!(sig.v(), v);
    }

    #[test]
    fn named_agent_matches_the_sdk_on_both_networks() {
        check(
            Network::Mainnet,
            "navier",
            "0xe9cafd3793d21ac560e93a9665ed27b2291bd15ce91921de60e4b8c27e884e07",
            "0x1b0eeb5d59e15ff024631b236c6215dcd2f0ad83c3a208cb76a135c649699591",
            28,
        );
        check(
            Network::Testnet,
            "navier",
            "0x12df462ae6c284c47ee55274b8473d355ba55e7b5ce334a040e218ddb82d9c8e",
            "0x588b8480016b248fa9dd05e4eb53fef01a7f62c1777e5c5a51537dded6800df",
            28,
        );
    }

    #[test]
    fn unnamed_agent_matches_the_sdk_on_both_networks() {
        check(
            Network::Mainnet,
            "",
            "0x4557e5fccc29a84766d1b69cb06d5e46c8925787ffcf3db0209ebf42e9ecbd04",
            "0x11e9193edd94c7674ae1ad0dfe28968ddb2270d38a3dbe5a2bfab3cca385d3a7",
            28,
        );
        check(
            Network::Testnet,
            "",
            "0x86fcb2d9e904d58bcc20429ca4a98576093344aec235ab73a87595682479a022",
            "0x1fac7a43a8733be44a4c9b68ab36874d7f31ce19e0ae842f92a5234a9122c762",
            28,
        );
    }
}

mod nonce {
    use base::WallMs;

    use crate::Nonce;

    fn ms(v: u64) -> WallMs {
        WallMs::new(v)
    }

    #[test]
    fn tracks_wall_clock_when_advancing() {
        let mut nonce = Nonce::new();
        assert_eq!(nonce.next(ms(1_000)), 1_000);
        assert_eq!(nonce.next(ms(1_001)), 1_001);
        assert_eq!(nonce.next(ms(2_000)), 2_000);
        assert_eq!(nonce.last(), 2_000);
    }

    #[test]
    fn bumps_on_collision_within_a_millisecond() {
        let mut nonce = Nonce::new();
        assert_eq!(nonce.next(ms(1_000)), 1_000);
        assert_eq!(nonce.next(ms(1_000)), 1_001);
        assert_eq!(nonce.next(ms(1_000)), 1_002);
    }

    #[test]
    fn never_regresses_under_backward_skew() {
        let mut nonce = Nonce::new();
        assert_eq!(nonce.next(ms(5_000)), 5_000);
        assert_eq!(nonce.next(ms(4_000)), 5_001); // clock jumped back — still strictly increasing
        assert_eq!(nonce.next(ms(4_500)), 5_002);
        assert_eq!(nonce.next(ms(9_000)), 9_000); // wall passes the cursor — tracks it again
    }
}

mod post_request {
    use crate::{
        AgentWallet, ExchangeRequest, L1Action, Network, PostRequest, ScheduleCancelAction,
    };

    #[test]
    fn wraps_an_action_in_the_post_channel_frame() {
        let key = "0x0123456789012345678901234567890123456789012345678901234567890123";
        let wallet = AgentWallet::from_hex(key, Network::Mainnet).unwrap();
        let action = L1Action::ScheduleCancel(ScheduleCancelAction::new(None));
        let request = ExchangeRequest::sign(&wallet, action, 0, None, None).unwrap();
        let value = serde_json::to_value(PostRequest::new(42, request)).unwrap();
        assert_eq!(value["method"], "post");
        assert_eq!(value["id"], 42);
        assert_eq!(value["request"]["type"], "action");
        assert_eq!(
            value["request"]["payload"]["action"]["type"],
            "scheduleCancel"
        );
    }
}

mod translate {
    use base::{AssetId, Cloid, Exec, Oid, Pxx, Qty, Side};
    use venue::{OrderAction as VenueAction, OrderPlan, PlaceOrder};

    use crate::{
        BatchModifyAction, CancelAction, CancelByCloidAction, L1Action, ModifyTarget, OrderAction,
        OrderWire, Tif, translate,
    };

    const BTC: AssetId = AssetId::new(0);

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn place(side: Side, price: f64, size: f64, cloid: u128) -> PlaceOrder {
        PlaceOrder {
            asset: BTC,
            side,
            exec: Exec::new(px(price), qty(size)),
            cloid: Cloid::new(cloid),
            reduce_only: false,
        }
    }

    #[test]
    fn place_maps_to_an_alo_order_with_wire_px_sz_and_cloid() {
        let plan = OrderPlan {
            actions: vec![VenueAction::Place(vec![place(
                Side::Bid,
                50000.0,
                0.001,
                1,
            )])],
        };
        let expect = vec![L1Action::Order(OrderAction::new(vec![OrderWire::new(
            0,
            true,
            "50000".to_string(),
            "0.001".to_string(),
            false,
            Tif::Alo,
            Some("0x00000000000000000000000000000001".to_string()),
        )]))];
        assert_eq!(translate(BTC, &plan), expect);
    }

    #[test]
    fn cancel_by_cloid_carries_asset_and_padded_hex() {
        let plan = OrderPlan {
            actions: vec![VenueAction::CancelByCloid(vec![
                Cloid::new(1),
                Cloid::new(255),
            ])],
        };
        let expect = vec![L1Action::CancelByCloid(CancelByCloidAction::new([
            (0u32, "0x00000000000000000000000000000001".to_string()),
            (0u32, "0x000000000000000000000000000000ff".to_string()),
        ]))];
        assert_eq!(translate(BTC, &plan), expect);
    }

    #[test]
    fn cancel_by_oid_carries_asset_and_oid() {
        let plan = OrderPlan {
            actions: vec![VenueAction::Cancel(vec![Oid::new(77)])],
        };
        let expect = vec![L1Action::Cancel(CancelAction::new([(0u32, 77u64)]))];
        assert_eq!(translate(BTC, &plan), expect);
    }

    #[test]
    fn batch_modify_targets_the_resting_order_by_cloid() {
        let plan = OrderPlan {
            actions: vec![VenueAction::BatchModify(vec![place(
                Side::Ask,
                50001.0,
                0.002,
                1,
            )])],
        };
        let expect = vec![L1Action::BatchModify(BatchModifyAction::new([(
            ModifyTarget::Cloid("0x00000000000000000000000000000001".to_string()),
            OrderWire::new(
                0,
                false,
                "50001".to_string(),
                "0.002".to_string(),
                false,
                Tif::Alo,
                Some("0x00000000000000000000000000000001".to_string()),
            ),
        )]))];
        assert_eq!(translate(BTC, &plan), expect);
    }

    #[test]
    fn a_grouped_plan_yields_one_l1_action_per_venue_action() {
        let plan = OrderPlan {
            actions: vec![
                VenueAction::CancelByCloid(vec![Cloid::new(9)]),
                VenueAction::Place(vec![place(Side::Bid, 50000.0, 0.001, 10)]),
            ],
        };
        let out = translate(BTC, &plan);
        assert_eq!(out.len(), 2);
        assert!(matches!(out[0], L1Action::CancelByCloid(_)));
        assert!(matches!(out[1], L1Action::Order(_)));
    }
}

mod wire_decimal {
    use crate::write::wire_decimal;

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

mod agent_wallet {
    use alloy_signer_local::PrivateKeySigner;

    use crate::generate_agent_key;

    #[test]
    fn a_generated_key_round_trips_to_its_address() {
        let (key, address) = generate_agent_key();
        assert!(
            key.starts_with("0x") && key.len() == 66,
            "0x + 32 bytes: {key}"
        );
        let parsed: PrivateKeySigner = key.parse().expect("re-parse generated key");
        assert_eq!(
            parsed.address(),
            address,
            "key must derive the reported address"
        );
    }
}

mod approve_agent_request {
    use crate::{MasterWallet, Network};

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    #[test]
    fn body_carries_the_action_nonce_and_golden_signature() {
        let master = MasterWallet::from_hex(KEY, Network::Testnet).unwrap();
        let agent = "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
            .parse()
            .unwrap();
        let request = master
            .approve_agent_request(agent, "navier", 1_700_000_000_000)
            .unwrap();
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["action"]["type"], "approveAgent");
        assert_eq!(
            value["action"]["agentAddress"],
            "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
        );
        assert_eq!(value["nonce"], 1_700_000_000_000_u64);
        // Reuses the user-signed scheme proven byte-for-byte in master_wallet's golden tests.
        assert_eq!(
            value["signature"]["r"],
            "0x12df462ae6c284c47ee55274b8473d355ba55e7b5ce334a040e218ddb82d9c8e"
        );
        assert_eq!(value["signature"]["v"], 28);
    }
}
