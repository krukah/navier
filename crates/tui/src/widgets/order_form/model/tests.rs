use crate::venue::{MockVenue, Venue};
use crate::widgets::order_form::OrderFormState;

#[test]
fn valid_fields_build_a_rounded_order() {
    let venue = MockVenue::new();
    let universe = venue.universe();
    let mut state = OrderFormState::new(universe);
    state.next_field(); // → side
    state.next_field(); // → price
    "3000".chars().for_each(|c| state.input_char(c));
    state.next_field(); // → size
    "0.5".chars().for_each(|c| state.input_char(c));
    let order = state.validate(universe).expect("should validate");
    assert_eq!(order.instrument().coin(), "BTC");
    assert!(order.is_buy());
    assert_eq!(order.px().as_f64(), 3000.0);
    assert_eq!(order.sz().as_f64(), 0.5);
    assert!(state.errors().is_empty());
}

#[test]
fn empty_price_fails_with_a_field_error() {
    let venue = MockVenue::new();
    let universe = venue.universe();
    let mut state = OrderFormState::new(universe);
    state.next_field(); // → side
    state.next_field(); // → price
    state.next_field(); // → size
    "0.5".chars().for_each(|c| state.input_char(c));
    assert!(state.validate(universe).is_none());
    assert!(!state.errors().is_empty());
    assert!(state.price().invalid().is_some());
}
