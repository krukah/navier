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
        let request = ExchangeRequest::sign(&wallet, order(), 0, None, None, Vec::new()).unwrap();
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
        let request =
            ExchangeRequest::sign(&wallet, order(), 7, Some(vault), None, Vec::new()).unwrap();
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

    #[test]
    fn arm_signs_a_schedule_cancel_through_the_shared_nonce_cursor() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut exec = sink(tx);
        // An order takes the first nonce off the agent's cursor...
        exec.submit(&OrderPlan {
            actions: vec![OrderAction::Place(vec![place(1)])],
        })
        .unwrap();
        assert_eq!(rx.try_recv().unwrap().nonce(), 1_700_000_000_000);
        // ...and arming the dead-man's switch takes the next nonce from the SAME cursor.
        exec.arm(crate::ScheduleCancelAction::new(Some(1_700_000_015_000)))
            .unwrap();
        let armed = rx.try_recv().unwrap();
        assert_eq!(
            armed.nonce(),
            1_700_000_000_001,
            "shared, strictly-increasing nonce"
        );
        assert_eq!(
            serde_json::to_value(&armed).unwrap()["action"]["type"],
            "scheduleCancel"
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
        let request = ExchangeRequest::sign(&wallet, action, 0, None, None, Vec::new()).unwrap();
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
