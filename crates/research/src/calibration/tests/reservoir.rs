use super::super::reservoir::*;

#[test]
fn bucket_usd_halves_and_divides_by_fifty() {
    // 7 days, $700B both-sides ⇒ one-sided $350B ⇒ $50B/day ⇒ /50 = $1B bucket.
    assert!((Reservoir::bucket_usd(700e9, 7) - 1e9).abs() < 1e-3);
    // Halving is real: doubling the both-sides input doubles the bucket.
    assert!((Reservoir::bucket_usd(1400e9, 7) - 2e9).abs() < 1e-3);
}
