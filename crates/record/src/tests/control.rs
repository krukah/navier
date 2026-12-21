mod control_record {

    use crate::tests::fixture::Fixture;
    use crate::{ControlEvent, ControlRecord};

    #[test]
    fn control_round_trips() {
        let r = ControlRecord::new(Fixture::stamps(), ControlEvent::ScheduleCancelFired);
        assert_eq!(ControlRecord::decode(&r.encode()), Some(r));
    }
}
