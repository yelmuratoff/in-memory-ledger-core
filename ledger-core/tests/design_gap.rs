//! The one test that fails against this design, on purpose. It is ignored so the suite
//! stays green; run it with `cargo test -p ledger-core --test design_gap -- --ignored`.

use ledger_core::ids::AccountId;
use ledger_core::journal::PostingKind;
use ledger_core::money::{Currency, Money};
use ledger_core::replay::replay;
use ledger_core::scenario::Scenario;

#[test]
#[ignore = "fails by design: fees made unnecessary by a reversal are flagged, not refunded"]
fn fees_caused_only_by_a_reversed_debit_are_refunded() {
    let ledger = replay(&Scenario::fixture().unwrap()).unwrap();

    // E7 back-dated a debit of AED 620.00 to Day 2. At the Day 5 close it left Days 2, 4 and 5
    // negative, and each was charged AED 25.00. E9 reversed E7 on Day 6, so without E7 none of
    // those days would have closed negative: every one of the three fees lost its cause.
    assert_eq!(ledger.fees_to_review().unwrap().len(), 3);

    let fees_kept = ledger
        .journal
        .postings_of(&AccountId::new("ACC-001"))
        .filter(|posting| posting.kind == PostingKind::OverdraftFee)
        .try_fold(Money::zero(Currency::Aed), |total, fee| {
            total.checked_add(fee.amount)
        })
        .unwrap();

    // A customer would expect the AED 75.00 back once the debit is reversed. This design
    // keeps it: the journal is append-only, the spec sets no refund policy, and each fee was
    // right on the facts known when it was charged (AMBIGUITIES.md §5). The fees are only
    // flagged for a person to refund, so the customer stays overcharged until someone acts.
    // Closing the gap takes a refund posting at the close, dated on the fee's value day, and a
    // rule for a fee that only an earlier flagged fee caused, which the flag does not catch.
    assert_eq!(fees_kept, Money::zero(Currency::Aed));
}
