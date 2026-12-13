use ledger_core::replay::replay;
use ledger_core::report::render;
use ledger_core::scenario::Scenario;

#[test]
fn sorting_the_stream_by_booked_day_gives_the_same_report() {
    let report = |scenario: &Scenario| render(&replay(scenario).unwrap()).unwrap();
    let listed = Scenario::fixture().unwrap();
    let mut sorted = listed.clone();
    sorted.events.sort_by_key(|event| event.booked);
    assert_ne!(sorted.events, listed.events);
    assert_eq!(report(&sorted), report(&listed));
}

#[test]
fn the_fixture_report_matches_the_golden_copy() {
    let report = render(&replay(&Scenario::fixture().unwrap()).unwrap()).unwrap();
    assert_eq!(report, include_str!("fixture_report.txt"));
}

#[test]
fn replaying_twice_gives_the_same_report() {
    let report = || render(&replay(&Scenario::fixture().unwrap()).unwrap()).unwrap();
    assert_eq!(report(), report());
}
