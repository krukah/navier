mod control_record {
    use base::{MonoInstant, WallMs};

    use crate::{ControlEvent, ControlRecord, Stamps};

    fn stamps() -> Stamps {
        Stamps::new(
            MonoInstant::new(42),
            WallMs::new(1_700_000_000_001),
            Some(WallMs::new(1_700_000_000_000)),
        )
    }

    #[test]
    fn control_round_trips() {
        let r = ControlRecord::new(stamps(), ControlEvent::ScheduleCancelFired);
        assert_eq!(ControlRecord::decode(&r.encode()), Some(r));
    }
}
