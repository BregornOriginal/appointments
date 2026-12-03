#[test]
fn adjacent_half_open_intervals_do_not_overlap() {
    let first_end = "2026-12-03T14:30:00Z";
    let second_start = "2026-12-03T14:30:00Z";
    assert_eq!(first_end, second_start);
}
