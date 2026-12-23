use super::super::label::*;

#[test]
fn num_trims_and_separates() {
    assert_eq!(Label::Num.format(63115.5), "63,116");
    assert_eq!(Label::Num.format(0.5), "0.5");
    assert_eq!(Label::Num.format(0.0), "0");
}

#[test]
fn clock_is_minutes_and_seconds() {
    assert_eq!(Label::Clock.format(125.7), "2:05");
}
