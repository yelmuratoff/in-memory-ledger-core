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
fn a_rejected_event_passes_only_if_it_recorded_nothing() {
    let mut ledger = ledger();
    let debit = event("D", EventKind::Debit { amount: aed(3_000) });
    let before = Recorded::of(&ledger);
    assert_eq!(after_rejection(&ledger, &debit, before), Ok(()));

    ledger
        .journal
        .append(posting(&debit, PostingKind::Debit, -3_000))
        .unwrap();

    assert_eq!(
        violation(after_rejection(&ledger, &debit, before)),
        InvariantViolation::RejectedEventRecordedSomething {
            event: EventId::new("D"),
        }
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
fn a_reversal_passes_only_if_its_target_nets_to_zero() {
    let reversed_by = |minor| {
        let mut ledger = ledger();
        let debit = event("D", EventKind::Debit { amount: aed(3_000) });
        ledger
            .journal
            .append(posting(&debit, PostingKind::Debit, -3_000))
            .unwrap();
        let reversal = event(
            "R",
            EventKind::Reversal {
                target: EventId::new("D"),
            },
        );
        let before = Recorded::of(&ledger);
        let kind = PostingKind::Reversal {
            of: EventId::new("D"),
        };
        ledger
            .journal
            .append(posting(&reversal, kind, minor))
            .unwrap();
        after_acceptance(&ledger, &reversal, before)
    };

    assert_eq!(reversed_by(3_000), Ok(()));
    assert_eq!(
        violation(reversed_by(2_000)),
        InvariantViolation::ReversalLeftResidue {
            target: EventId::new("D"),
            net: aed(-1_000),
        }
    );
}

#[test]
fn a_second_fee_for_the_same_day_is_caught_at_the_close() {
    let mut ledger = ledger();
    ledger.journal.append(fee(1)).unwrap();
    ledger.journal.append(fee(2)).unwrap();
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
