use crate::Side;

#[test]
fn opposite_round_trips() {
    assert_eq!(Side::Bid.opposite(), Side::Ask);
    assert_eq!(Side::Ask.opposite().opposite(), Side::Ask);
}
