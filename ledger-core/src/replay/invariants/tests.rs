use std::num::NonZeroU32;

use super::*;
use crate::holds::{Hold, HoldSettlement, Holds};
use crate::journal::{Journal, Posting};
use crate::scenario::Account;

fn aed(minor: i64) -> Money {
    Money::from_minor(Currency::Aed, minor)
}

fn day(number: u8) -> Day {
    Day::new(number).unwrap()
}

/// Account A opens at AED 100.00 and has recorded nothing yet.
fn ledger() -> Ledger {
    let accounts = vec![Account {
        id: AccountId::new("A"),
        currency: Currency::Aed,
        opening: aed(10_000),
    }];
    Ledger {
        journal: Journal::new(&accounts),
        accounts,
        holds: Holds::default(),
        rejections: Vec::new(),
        missing_fees: Vec::new(),
        accruals: Vec::new(),
    }
}

fn event(id: &str, kind: EventKind) -> Event {
    Event {
        id: EventId::new(id),
        booked: day(2),
        value: day(2),
        account: AccountId::new("A"),
        kind,
    }
}

fn posting(event: &Event, kind: PostingKind, minor: i64) -> Posting {
    Posting {
        event: Some(event.id.clone()),
        account: event.account.clone(),
        booked: event.booked,
        value: event.value,
        kind,
        amount: aed(minor),
    }
}

fn fee(value: u8) -> Posting {
    Posting {
        event: None,
        account: AccountId::new("A"),
        booked: day(3),
        value: day(value),
        kind: PostingKind::OverdraftFee,
        amount: aed(-2_500),
    }
}

fn hold(auth: &str, minor: i64) -> Hold {
    Hold {
        auth: AuthId::new(auth),
        event: EventId::new("AUTH"),
        account: AccountId::new("A"),
        amount: aed(minor),
        placed: day(2),
        settlement: None,
    }
}

fn violation(result: Result<(), ReplayError>) -> InvariantViolation {
    match result {
        Err(ReplayError::Invariant(violation)) => violation,
        other => panic!("expected an invariant violation, got {other:?}"),
    }
}

#[test]
fn an_event_that_posted_exactly_what_it_names_passes() {
    let mut ledger = ledger();
    let instalments = event(
        "I",
        EventKind::InstalmentCredit {
            total: aed(1_000),
            instalments: NonZeroU32::new(3).unwrap(),
        },
    );
    let before = Recorded::of(&ledger);
    for (number, minor) in [(1, 334), (2, 333), (3, 333)] {
        let kind = PostingKind::Instalment { number, of: 3 };
        ledger
            .journal
            .append(posting(&instalments, kind, minor))
            .unwrap();
    }

    assert_eq!(after_acceptance(&ledger, &instalments, before), Ok(()));
}

#[test]
fn a_credit_that_posted_less_than_it_names_is_caught() {
    let mut ledger = ledger();
    let credit = event(
        "C",
        EventKind::Credit {
            amount: aed(10_000),
        },
    );
    let before = Recorded::of(&ledger);
    ledger
        .journal
        .append(posting(&credit, PostingKind::Credit, 9_000))
        .unwrap();

    assert_eq!(
        violation(after_acceptance(&ledger, &credit, before)),
        InvariantViolation::WrongAmountMoved {
            event: EventId::new("C"),
            moved: aed(9_000),
            named: aed(10_000),
        }
    );
}

#[test]
fn a_posting_on_another_value_day_than_its_event_is_caught() {
    let mut ledger = ledger();
    let debit = event("D", EventKind::Debit { amount: aed(3_000) });
    let before = Recorded::of(&ledger);
    let misdated = Posting {
        value: day(1),
        ..posting(&debit, PostingKind::Debit, -3_000)
    };
    ledger.journal.append(misdated).unwrap();

    assert_eq!(
        violation(after_acceptance(&ledger, &debit, before)),
        InvariantViolation::PostingDoesNotMatchEvent {
            event: EventId::new("D"),
        }
    );
}

#[test]
fn a_posting_of_another_kind_than_its_event_is_caught() {
    let mut ledger = ledger();
    let credit = event("C", EventKind::Credit { amount: aed(3_000) });
    let before = Recorded::of(&ledger);
    ledger
        .journal
        .append(posting(&credit, PostingKind::Debit, 3_000))
        .unwrap();

    assert_eq!(
        violation(after_acceptance(&ledger, &credit, before)),
        InvariantViolation::PostingDoesNotMatchEvent {
            event: EventId::new("C"),
        }
    );
}

#[test]
fn instalments_with_the_right_total_but_too_few_parts_are_caught() {
    let mut ledger = ledger();
    let instalments = event(
        "I",
        EventKind::InstalmentCredit {
            total: aed(1_000),
            instalments: NonZeroU32::new(3).unwrap(),
        },
    );
    let before = Recorded::of(&ledger);
    for (number, minor) in [(1, 500), (2, 500)] {
        let kind = PostingKind::Instalment { number, of: 3 };
        ledger
            .journal
            .append(posting(&instalments, kind, minor))
            .unwrap();
    }

    assert_eq!(
        violation(after_acceptance(&ledger, &instalments, before)),
        InvariantViolation::WrongPostingCount {
            event: EventId::new("I"),
            posted: 2,
            expected: 3,
        }
    );
}

#[test]
fn instalments_numbered_out_of_order_or_of_another_count_are_caught() {
    let instalments = event(
        "I",
        EventKind::InstalmentCredit {
            total: aed(900),
            instalments: NonZeroU32::new(3).unwrap(),
        },
    );
    let numbered = |parts: [(u32, u32); 3]| {
        let mut ledger = ledger();
        let before = Recorded::of(&ledger);
        for (number, of) in parts {
            let kind = PostingKind::Instalment { number, of };
            ledger
                .journal
                .append(posting(&instalments, kind, 300))
                .unwrap();
        }
        after_acceptance(&ledger, &instalments, before)
    };
    let mismatch = InvariantViolation::PostingDoesNotMatchEvent {
        event: EventId::new("I"),
    };

    assert_eq!(numbered([(1, 3), (2, 3), (3, 3)]), Ok(()));
    assert_eq!(violation(numbered([(1, 3), (1, 3), (3, 3)])), mismatch);
    assert_eq!(violation(numbered([(1, 4), (2, 4), (3, 4)])), mismatch);
}

#[test]
fn a_journal_that_lost_postings_is_caught() {
    let ledger = ledger();
    let credit = event("C", EventKind::Credit { amount: aed(3_000) });
    let before = Recorded {
        postings: 1,
        ..Recorded::of(&ledger)
    };

    assert_eq!(
        violation(after_acceptance(&ledger, &credit, before)),
        InvariantViolation::JournalShrank {
            event: EventId::new("C"),
        }
    );
}

#[test]
fn a_credit_that_also_placed_or_settled_a_hold_is_caught() {
    let credited = |change: fn(&mut Ledger)| {
        let mut ledger = ledger();
        ledger.holds.place(hold("H", 1_000)).unwrap();
        let before = Recorded::of(&ledger);
        let credit = event("C", EventKind::Credit { amount: aed(3_000) });
        ledger
            .journal
            .append(posting(&credit, PostingKind::Credit, 3_000))
            .unwrap();
        change(&mut ledger);
        after_acceptance(&ledger, &credit, before)
    };
    let wrong_hold_change = InvariantViolation::WrongHoldChange {
        event: EventId::new("C"),
    };

    assert_eq!(credited(|_| {}), Ok(()));
    assert_eq!(
        violation(credited(|ledger| {
            ledger.holds.place(hold("H2", 1_000)).unwrap();
        })),
        wrong_hold_change
    );
    assert_eq!(
        violation(credited(|ledger| {
            let closed = HoldSettlement {
                event: EventId::new("C"),
                day: day(2),
                amount: aed(1_000),
            };
            ledger.holds.settle(&AuthId::new("H"), closed).unwrap();
        })),
        wrong_hold_change
    );
}

#[test]
fn a_rejected_event_passes_only_if_it_recorded_nothing() {
    let debit = event("D", EventKind::Debit { amount: aed(3_000) });
    let rejected = |change: fn(&mut Ledger)| {
        let mut ledger = ledger();
        ledger.holds.place(hold("H", 1_000)).unwrap();
        let before = Recorded::of(&ledger);
        change(&mut ledger);
        after_rejection(&ledger, &debit, before)
    };
    let recorded_something = InvariantViolation::RejectedEventRecordedSomething {
        event: EventId::new("D"),
    };

    assert_eq!(rejected(|_| {}), Ok(()));
    assert_eq!(
        violation(rejected(|ledger| {
            let debit = event("D", EventKind::Debit { amount: aed(3_000) });
            ledger
                .journal
                .append(posting(&debit, PostingKind::Debit, -3_000))
                .unwrap();
        })),
        recorded_something
    );
    assert_eq!(
        violation(rejected(|ledger| {
            ledger.holds.place(hold("H2", 1_000)).unwrap();
        })),
        recorded_something
    );
    assert_eq!(
        violation(rejected(|ledger| {
            let closed = HoldSettlement {
                event: EventId::new("D"),
                day: day(2),
                amount: aed(1_000),
            };
            ledger.holds.settle(&AuthId::new("H"), closed).unwrap();
        })),
        recorded_something
    );
}

#[test]
fn an_authorization_may_use_the_whole_available_balance_but_not_more() {
    let authorization = |minor| {
        event(
            "AUTH",
            EventKind::Authorization {
                auth: AuthId::new("H"),
                amount: aed(minor),
            },
        )
    };
    let mut exact = ledger();
    let before = Recorded::of(&exact);
    exact.holds.place(hold("H", 10_000)).unwrap();
    assert_eq!(
        after_acceptance(&exact, &authorization(10_000), before),
        Ok(())
    );

    let mut over = ledger();
    let before = Recorded::of(&over);
    over.holds.place(hold("H", 10_001)).unwrap();
    assert_eq!(
        violation(after_acceptance(&over, &authorization(10_001), before)),
        InvariantViolation::AuthorizationOverdrewAvailable {
            auth: AuthId::new("H"),
            account: AccountId::new("A"),
            available: aed(-1),
        }
    );
}

#[test]
fn an_authorization_that_placed_no_hold_or_another_hold_is_caught() {
    let authorization = event(
        "AUTH",
        EventKind::Authorization {
            auth: AuthId::new("H"),
            amount: aed(5_000),
        },
    );
    let placing = |placed: Option<Hold>| {
        let mut ledger = ledger();
        let before = Recorded::of(&ledger);
        if let Some(hold) = placed {
            ledger.holds.place(hold).unwrap();
        }
        after_acceptance(&ledger, &authorization, before)
    };
    let not_placed = InvariantViolation::AuthorizationDidNotPlaceHold {
        event: EventId::new("AUTH"),
        auth: AuthId::new("H"),
    };

    assert_eq!(placing(Some(hold("H", 5_000))), Ok(()));
    assert_eq!(violation(placing(None)), not_placed);
    assert_eq!(violation(placing(Some(hold("H", 4_000)))), not_placed);
    assert_eq!(violation(placing(Some(hold("OTHER", 5_000)))), not_placed);
}

#[test]
fn a_settlement_passes_only_once_it_has_closed_its_hold() {
    let mut ledger = ledger();
    ledger.holds.place(hold("H", 5_000)).unwrap();
    let settlement = event(
        "S",
        EventKind::Settlement {
            auth: AuthId::new("H"),
            amount: aed(4_000),
        },
    );
    let before = Recorded::of(&ledger);
    ledger
        .journal
        .append(posting(&settlement, PostingKind::Settlement, -4_000))
        .unwrap();

    assert_eq!(
        violation(after_acceptance(&ledger, &settlement, before)),
        InvariantViolation::SettlementDidNotCloseHold {
            event: EventId::new("S"),
            auth: AuthId::new("H"),
        }
    );

    let closed = HoldSettlement {
        event: EventId::new("S"),
        day: day(2),
        amount: aed(4_000),
    };
    ledger.holds.settle(&AuthId::new("H"), closed).unwrap();
    assert_eq!(after_acceptance(&ledger, &settlement, before), Ok(()));
}

#[test]
fn a_settlement_beyond_its_hold_on_another_account_or_day_is_caught() {
    let settling = |held: Hold, minor: i64, on: u8| {
        let mut ledger = ledger();
        ledger.holds.place(held).unwrap();
        let settlement = event(
            "S",
            EventKind::Settlement {
                auth: AuthId::new("H"),
                amount: aed(minor),
            },
        );
        let before = Recorded::of(&ledger);
        ledger
            .journal
            .append(posting(&settlement, PostingKind::Settlement, -minor))
            .unwrap();
        let closed = HoldSettlement {
            event: EventId::new("S"),
            day: day(on),
            amount: aed(minor),
        };
        ledger.holds.settle(&AuthId::new("H"), closed).unwrap();
        after_acceptance(&ledger, &settlement, before)
    };
    let not_closed = InvariantViolation::SettlementDidNotCloseHold {
        event: EventId::new("S"),
        auth: AuthId::new("H"),
    };
    let elsewhere = Hold {
        account: AccountId::new("B"),
        ..hold("H", 5_000)
    };

    assert_eq!(settling(hold("H", 5_000), 5_000, 2), Ok(()));
    assert_eq!(violation(settling(hold("H", 5_000), 5_001, 2)), not_closed);
    assert_eq!(violation(settling(elsewhere, 5_000, 2)), not_closed);
    assert_eq!(violation(settling(hold("H", 5_000), 5_000, 3)), not_closed);
}

fn reversal_of_d() -> Event {
    event(
        "R",
        EventKind::Reversal {
            target: EventId::new("D"),
        },
    )
}

/// Account A with debit D of AED 30.00 already posted.
fn debited() -> Ledger {
    let mut ledger = ledger();
    let debit = event("D", EventKind::Debit { amount: aed(3_000) });
    ledger
        .journal
        .append(posting(&debit, PostingKind::Debit, -3_000))
        .unwrap();
    ledger
}

#[test]
fn a_reversal_must_give_back_exactly_what_its_target_moved() {
    let reversed = |kind: PostingKind, minor| {
        let mut ledger = debited();
        let before = Recorded::of(&ledger);
        ledger
            .journal
            .append(posting(&reversal_of_d(), kind, minor))
            .unwrap();
        after_acceptance(&ledger, &reversal_of_d(), before)
    };
    let of_d = || PostingKind::Reversal {
        of: EventId::new("D"),
    };

    assert_eq!(reversed(of_d(), 3_000), Ok(()));
    assert_eq!(
        violation(reversed(of_d(), 2_000)),
        InvariantViolation::WrongAmountMoved {
            event: EventId::new("R"),
            moved: aed(2_000),
            named: aed(3_000),
        }
    );
    let mismatch = InvariantViolation::PostingDoesNotMatchEvent {
        event: EventId::new("R"),
    };
    assert_eq!(violation(reversed(PostingKind::Credit, 3_000)), mismatch);
    let of_another = PostingKind::Reversal {
        of: EventId::new("X"),
    };
    assert_eq!(violation(reversed(of_another, 3_000)), mismatch);
}

#[test]
fn a_reversal_that_shares_its_target_s_id_counts_only_the_target_s_postings() {
    let mut ledger = ledger();
    let debit = event("R", EventKind::Debit { amount: aed(3_000) });
    ledger
        .journal
        .append(posting(&debit, PostingKind::Debit, -3_000))
        .unwrap();
    let reversal = event(
        "R",
        EventKind::Reversal {
            target: EventId::new("R"),
        },
    );
    let before = Recorded::of(&ledger);
    let kind = PostingKind::Reversal {
        of: EventId::new("R"),
    };
    ledger
        .journal
        .append(posting(&reversal, kind, 3_000))
        .unwrap();

    assert_eq!(after_acceptance(&ledger, &reversal, before), Ok(()));
}

#[test]
fn a_second_reversal_of_the_same_target_is_caught() {
    let mut ledger = debited();
    let of_d = PostingKind::Reversal {
        of: EventId::new("D"),
    };
    let first = event(
        "R1",
        EventKind::Reversal {
            target: EventId::new("D"),
        },
    );
    ledger
        .journal
        .append(posting(&first, of_d.clone(), 3_000))
        .unwrap();
    let before = Recorded::of(&ledger);
    ledger
        .journal
        .append(posting(&reversal_of_d(), of_d, 3_000))
        .unwrap();

    assert_eq!(
        violation(after_acceptance(&ledger, &reversal_of_d(), before)),
        InvariantViolation::ReversalLeftResidue {
            target: EventId::new("D"),
            net: aed(3_000),
        }
    );
}

#[test]
fn a_second_fee_for_the_same_day_is_caught_at_the_close() {
    let accounts = vec![
        Account {
            id: AccountId::new("A"),
            currency: Currency::Aed,
            opening: aed(10_000),
        },
        Account {
            id: AccountId::new("B"),
            currency: Currency::Aed,
            opening: aed(10_000),
        },
    ];
    let mut ledger = Ledger {
        journal: Journal::new(&accounts),
        accounts,
        ..ledger()
    };
    ledger.journal.append(fee(1)).unwrap();
    ledger.journal.append(fee(2)).unwrap();
    let same_day_elsewhere = Posting {
        account: AccountId::new("B"),
        ..fee(1)
    };
    ledger.journal.append(same_day_elsewhere).unwrap();
    assert_eq!(after_close(&ledger), Ok(()));

    ledger.journal.append(fee(1)).unwrap();

    assert_eq!(
        violation(after_close(&ledger)),
        InvariantViolation::DuplicateFee {
            account: AccountId::new("A"),
            day: day(1),
        }
    );
}
