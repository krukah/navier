use hyperliquid::{
    BatchModifyAction, CancelAction, CancelByCloidAction, L1Action, ModifyTarget, OrderAction, OrderWire,
    ScheduleCancelAction, Tif, UpdateIsolatedMarginAction, UpdateLeverageAction,
};

use crate::dummy::Dummy;
use crate::vector::Vector;

const FIXTURE: &str = include_str!("../golden/l1_vectors.json");
const CLOID: &str = "0x00000000000000000000000000000001";

/// The SDK-generated vector file: one agent key and the vectors signed with it.
#[derive(serde::Deserialize)]
pub(crate) struct Fixture {
    key: String,
    vectors: Vec<Vector>,
}

impl Fixture {
    pub(crate) fn load() -> Self {
        serde_json::from_str(FIXTURE).expect("parse fixture")
    }

    /// Rebuild each named vector's action and check it against the SDK's hash and signatures.
    pub(crate) fn check(&self) {
        let key = self.key();
        for vector in self.vectors() {
            match vector.name() {
                "dummy" => vector.check(key, &Dummy::new(100_000_000_000)),
                "order_gtc_eth" => vector.check(key, &Self::order(1, true, "100", "100", Tif::Gtc, None)),
                "order_ioc_production" => vector.check(key, &Self::order(4, true, "1670.1", "0.0147", Tif::Ioc, None)),
                "order_alo_btc_cloid" => {
                    vector.check(key, &Self::order(0, true, "50000", "0.001", Tif::Alo, Some(CLOID)));
                }
                "order_alo_vault" => vector.check(key, &Self::order(0, true, "50000", "0.001", Tif::Alo, None)),
                "cancel" => vector.check(key, &L1Action::Cancel(CancelAction::new([(0u32, 77u64)]))),
                "cancel_by_cloid" => {
                    vector.check(key, &L1Action::CancelByCloid(CancelByCloidAction::new([(0u32, CLOID.to_string())])));
                }
                "batch_modify" => vector.check(
                    key,
                    &L1Action::BatchModify(BatchModifyAction::new([(
                        ModifyTarget::Oid(77),
                        Self::wire(0, false, "50001", "0.002", Tif::Alo, Some(CLOID)),
                    )])),
                ),
                "batch_modify_cloid" => vector.check(
                    key,
                    &L1Action::BatchModify(BatchModifyAction::new([(
                        ModifyTarget::Cloid(CLOID.to_string()),
                        Self::wire(0, false, "50001", "0.002", Tif::Alo, Some(CLOID)),
                    )])),
                ),
                "schedule_cancel_none" => {
                    vector.check(key, &L1Action::ScheduleCancel(ScheduleCancelAction::new(None)));
                }
                "schedule_cancel_time" => {
                    vector.check(key, &L1Action::ScheduleCancel(ScheduleCancelAction::new(Some(123_456_789))));
                }
                "update_leverage" => {
                    vector.check(key, &L1Action::UpdateLeverage(UpdateLeverageAction::new(0, true, 5)));
                }
                "update_isolated_margin" => vector
                    .check(key, &L1Action::UpdateIsolatedMargin(UpdateIsolatedMarginAction::new(4, true, 100_000_000))),
                other => panic!("unhandled golden vector: {other}"),
            }
        }
    }

    fn wire(asset: u32, is_buy: bool, px: &str, sz: &str, tif: Tif, cloid: Option<&str>) -> OrderWire {
        OrderWire::new(asset, is_buy, px.to_string(), sz.to_string(), false, tif, cloid.map(str::to_string))
    }

    fn order(asset: u32, is_buy: bool, px: &str, sz: &str, tif: Tif, cloid: Option<&str>) -> L1Action {
        L1Action::Order(OrderAction::new(vec![Self::wire(asset, is_buy, px, sz, tif, cloid)]))
    }

    const fn key(&self) -> &str {
        self.key.as_str()
    }

    const fn vectors(&self) -> &[Vector] {
        self.vectors.as_slice()
    }
}
