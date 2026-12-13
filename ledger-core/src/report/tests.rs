use super::*;
use crate::parse::parse;
use crate::replay::replay;

const SCENARIO: &str = "ACCOUNT A AED 100.00
ACCOUNT B BHD 0.000
EVENT H 1 1 A AUTHORIZATION AUTH-1 AED 60.00
EVENT Z 2 2 A SETTLEMENT AUTH-Z AED 5.00
EVENT S 2 2 A SETTLEMENT AUTH-1 AED 45.00
EVENT D 3 1 A DEBIT AED 80.00
EVENT X 3 3 B DEBIT BHD 1.000
";

const EXPECTED: &str = "Day 1
  A (AED)
    closing ledger balance: AED 100.00
    as known at end: AED 20.00 (restated by later entries)
    available at close: AED 40.00
    entries booked: none
    fees assessed: none
    authorizations:
      AUTH-1 AED 60.00 held since Day 1
  B (BHD)
    closing ledger balance: BHD 0.000
    as known at end: BHD 0.000
    available at close: BHD 0.000
    entries booked: none
    fees assessed: none
    authorizations: none
  errors: none

Day 2
  A (AED)
    closing ledger balance: AED 55.00
    as known at end: AED -50.00 (restated by later entries)
    available at close: AED 55.00
    entries booked:
      S settlement AED -45.00, value Day 2
    fees assessed: none
    authorizations:
      AUTH-1 settled AED 45.00 on Day 2, AED 15.00 of the AED 60.00 hold released
  B (BHD)
    closing ledger balance: BHD 0.000
    as known at end: BHD 0.000
    available at close: BHD 0.000
    entries booked: none
    fees assessed: none
    authorizations: none
  errors:
    Z rejected: unknown authorization

Day 3
  A (AED)
    closing ledger balance: AED -75.00
    as known at end: AED -75.00
    available at close: AED -75.00
    entries booked:
      D debit AED -80.00, value Day 1
    fees assessed:
      AED 25.00 for Day 2
      AED 25.00 for Day 3
    authorizations:
      AUTH-1 settled AED 45.00 on Day 2, AED 15.00 of the AED 60.00 hold released
  B (BHD)
    closing ledger balance: BHD -1.000
    as known at end: BHD -1.000
    available at close: BHD -1.000
    entries booked:
      X debit BHD -1.000, value Day 3
    fees assessed: none
    authorizations: none
  errors:
    B: Day 3 closed negative, no overdraft fee is defined for BHD

Day 4
  A (AED)
    closing ledger balance: AED -100.00
    as known at end: AED -100.00
    available at close: AED -100.00
    entries booked: none
    fees assessed:
      AED 25.00 for Day 4
    authorizations:
      AUTH-1 settled AED 45.00 on Day 2, AED 15.00 of the AED 60.00 hold released
  B (BHD)
    closing ledger balance: BHD -1.000
    as known at end: BHD -1.000
    available at close: BHD -1.000
    entries booked: none
    fees assessed: none
    authorizations: none
  errors:
    B: Day 4 closed negative, no overdraft fee is defined for BHD

Day 5
  A (AED)
    closing ledger balance: AED -125.00
    as known at end: AED -125.00
    available at close: AED -125.00
    entries booked: none
    fees assessed:
      AED 25.00 for Day 5
    authorizations:
      AUTH-1 settled AED 45.00 on Day 2, AED 15.00 of the AED 60.00 hold released
  B (BHD)
    closing ledger balance: BHD -1.000
    as known at end: BHD -1.000
    available at close: BHD -1.000
    entries booked: none
    fees assessed: none
    authorizations: none
  errors:
    B: Day 5 closed negative, no overdraft fee is defined for BHD

Day 6
  A (AED)
    closing ledger balance: AED -149.99
    as known at end: AED -149.99
    available at close: AED -149.99
    entries booked:
      interest capitalization AED 0.01, value Day 6
    fees assessed:
      AED 25.00 for Day 6
    authorizations:
      AUTH-1 settled AED 45.00 on Day 2, AED 15.00 of the AED 60.00 hold released
  B (BHD)
    closing ledger balance: BHD -1.000
    as known at end: BHD -1.000
    available at close: BHD -1.000
    entries booked: none
    fees assessed: none
    authorizations: none
  errors:
    B: Day 6 closed negative, no overdraft fee is defined for BHD

Interest, 0.04% a day on each day's final balance
  A (AED)
    Day 1: AED 0.01 on AED 20.00
    Day 2: AED 0.00 on AED -50.00
    Day 3: AED 0.00 on AED -75.00
    Day 4: AED 0.00 on AED -100.00
    Day 5: AED 0.00 on AED -125.00
    Day 6: AED 0.00 on AED -150.00
    capitalized on Day 6: AED 0.01
  B (BHD)
    Day 1: BHD 0.000 on BHD 0.000
    Day 2: BHD 0.000 on BHD 0.000
    Day 3: BHD 0.000 on BHD -1.000
    Day 4: BHD 0.000 on BHD -1.000
    Day 5: BHD 0.000 on BHD -1.000
    Day 6: BHD 0.000 on BHD -1.000
    capitalized: nothing

Fees to review for refund, their day is no longer negative without them: none
";

#[test]
fn renders_every_day_then_interest_then_fees_to_review() {
    let ledger = replay(&parse(SCENARIO).unwrap()).unwrap();
    assert_eq!(render(&ledger).unwrap(), EXPECTED);
}

#[test]
fn lists_fees_whose_day_is_no_longer_negative_without_them() {
    let ledger = replay(
        &parse(
            "ACCOUNT A AED 100.00
             EVENT D 2 2 A DEBIT AED 150.00
             EVENT R 3 2 A REVERSAL D",
        )
        .unwrap(),
    )
    .unwrap();
    let report = render(&ledger).unwrap();
    assert!(report.ends_with(
        "Fees to review for refund, their day is no longer negative without them:
  A fee AED 25.00 for Day 2, booked Day 2
"
    ));
}

#[test]
fn an_authorization_appears_from_the_day_it_is_placed() {
    let ledger = replay(
        &parse(
            "ACCOUNT A AED 100.00
             EVENT H 3 3 A AUTHORIZATION AUTH-1 AED 10.00",
        )
        .unwrap(),
    )
    .unwrap();
    let report = render(&ledger).unwrap();
    assert!(report.contains(
        "Day 2
  A (AED)
    closing ledger balance: AED 100.00
    as known at end: AED 100.00
    available at close: AED 100.00
    entries booked: none
    fees assessed: none
    authorizations: none
  errors: none
"
    ));
    assert!(report.contains(
        "Day 3
  A (AED)
    closing ledger balance: AED 100.00
    as known at end: AED 100.00
    available at close: AED 90.00
    entries booked: none
    fees assessed: none
    authorizations:
      AUTH-1 AED 10.00 held since Day 3
  errors: none
"
    ));
}

#[test]
fn a_declined_authorization_appears_from_the_day_it_is_declined() {
    let ledger = replay(
        &parse(
            "ACCOUNT A AED 100.00
             EVENT H 3 3 A AUTHORIZATION AUTH-1 AED 150.00",
        )
        .unwrap(),
    )
    .unwrap();
    let report = render(&ledger).unwrap();
    assert!(report.contains(
        "Day 2
  A (AED)
    closing ledger balance: AED 100.00
    as known at end: AED 100.00
    available at close: AED 100.00
    entries booked: none
    fees assessed: none
    authorizations: none
  errors: none
"
    ));
    assert!(report.contains(
        "    authorizations:
      AUTH-1 AED 150.00 declined on Day 3
  errors:
    H rejected: available balance"
    ));
    assert!(report.contains(
        "Day 4
  A (AED)
    closing ledger balance: AED 100.00
    as known at end: AED 100.00
    available at close: AED 100.00
    entries booked: none
    fees assessed: none
    authorizations:
      AUTH-1 AED 150.00 declined on Day 3
  errors: none
"
    ));
}
