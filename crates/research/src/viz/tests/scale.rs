use super::super::scale::*;

#[test]
fn scale_maps_endpoints_and_midpoint() {
    let s = Scale::new(0.0, 10.0, 100.0, 200.0);
    assert_eq!(s.at(0.0), 100.0);
    assert_eq!(s.at(10.0), 200.0);
    assert_eq!(s.at(5.0), 150.0);
}

#[test]
fn ticks_are_round_and_in_range() {
    let t = Scale::new(0.0, 1.0, 0.0, 100.0).ticks(4);
    assert!(t.contains(&0.5));
    assert!(t.iter().all(|&v| (-1e-9..=1.0 + 1e-9).contains(&v)));
}
