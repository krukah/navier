mod manual {
    use crate::{Clock, ManualClock, MonoInstant};

    #[test]
    fn manual_clock_advances_monotonically() {
        let c = ManualClock::new(1_000);
        assert_eq!(c.now(), MonoInstant::new(1_000));
        c.advance(250);
        assert_eq!(c.now(), MonoInstant::new(1_250));
        let t0 = MonoInstant::new(1_000);
        assert_eq!(c.now().saturating_nanos_since(t0), 250);
        assert_eq!(t0.saturating_nanos_since(c.now()), 0);
    }
}
