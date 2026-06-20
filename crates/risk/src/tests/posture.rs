use crate::Posture;

#[test]
fn normal_quotes_and_does_not_widen_or_cancel() {
    let p = Posture::Normal;
    assert!(p.quoting());
    assert!(!p.widening());
    assert!(!p.cancelling());
}

#[test]
fn degraded_widens_but_still_quotes() {
    let p = Posture::Normal.degraded();
    assert_eq!(p, Posture::Widen);
    assert!(p.quoting() && p.widening());
}

#[test]
fn halt_stops_quoting() {
    assert!(!Posture::Normal.halted().quoting());
}

#[test]
fn kill_stops_quoting_and_cancels_everything() {
    let p = Posture::Normal.killed();
    assert_eq!(p, Posture::Kill);
    assert!(!p.quoting() && p.cancelling());
}

#[test]
fn escalation_never_downgrades_a_more_severe_posture() {
    assert_eq!(Posture::Halt.degraded(), Posture::Halt); // degraded can't relax a halt
    assert_eq!(Posture::Kill.halted(), Posture::Kill); // halt can't relax a kill
}

#[test]
fn connected_recovers_everything_except_a_kill() {
    assert_eq!(Posture::Widen.connected(), Posture::Normal);
    assert_eq!(Posture::Halt.connected(), Posture::Normal);
    assert_eq!(Posture::Kill.connected(), Posture::Kill); // kill is terminal
}

#[test]
fn reset_clears_a_kill() {
    assert_eq!(Posture::Kill.reset(), Posture::Normal);
}
