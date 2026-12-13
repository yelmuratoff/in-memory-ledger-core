#![cfg(test)]

use ledger_core::day::Day;
use ledger_core::holds::HoldSettlement;
use ledger_core::ids::{AccountId, AuthId, EventId};
use ledger_core::journal::{AsOf, Posting, PostingKind};
use ledger_core::money::{Currency, Money};
use ledger_core::replay::{Ledger, RejectReason, replay};
use ledger_core::scenario::Scenario;

fn fixture() -> Scenario {
    Scenario::fixture().unwrap()
}

fn without_e7_and_e9() -> Scenario {
    let mut scenario = fixture();
    scenario
        .events
        .retain(|event| !matches!(event.id.as_str(), "E7" | "E9"));
    scenario
}

fn ledger_of(scenario: &Scenario) -> Ledger {
    replay(scenario).unwrap()
}

fn day(number: u8) -> Day {
    Day::new(number).unwrap()
}

fn aed(text: &str) -> Money {
    Money::parse(Currency::Aed, text).unwrap()
}

fn bhd(text: &str) -> Money {
    Money::parse(Currency::Bhd, text).unwrap()
}

fn sum(currency: Currency, amounts: impl IntoIterator<Item = Money>) -> Money {
    amounts
        .into_iter()
        .try_fold(Money::zero(currency), Money::checked_add)
        .unwrap()
}

fn postings<'a>(ledger: &'a Ledger, account: &'a str) -> impl Iterator<Item = &'a Posting> {
    ledger
        .journal
        .postings()
        .iter()
        .filter(move |posting| posting.account.as_str() == account)
}

fn balance(ledger: &Ledger, account: &str, value: u8, booked: u8) -> Money {
    let as_of = AsOf {
        value_through: day(value),
        booked_through: day(booked),
    };
    ledger
        .journal
        .balance(&AccountId::new(account), as_of)
        .unwrap()
}

/// `(value day, booked day)` of every overdraft fee on ACC-001.
fn fee_days(ledger: &Ledger) -> Vec<(u8, u8)> {
    postings(ledger, "ACC-001")
        .filter(|posting| posting.kind == PostingKind::OverdraftFee)
        .map(|posting| (posting.value.number(), posting.booked.number()))
        .collect()
}

fn rejection_of<'a>(ledger: &'a Ledger, event: &str) -> Option<&'a RejectReason> {
    ledger
        .rejections
        .iter()
        .find(|rejection| rejection.event.as_str() == event)
        .map(|rejection| &rejection.reason)
}

#[test]
fn criterion_1_holds_day_2_stands_at_minus_370_at_the_end_of_day_5_before_fees() {
    let ledger = ledger_of(&fixture());
    let before_fees = postings(&ledger, "ACC-001")
        .filter(|posting| posting.kind != PostingKind::OverdraftFee)
        .filter(|posting| posting.value <= day(2) && posting.booked <= day(5))
        .map(|posting| posting.amount);
    assert_eq!(sum(Currency::Aed, before_fees), aed("-370.00"));
}

#[test]
fn criterion_2_is_rejected_e7_causes_three_fees_not_one() {
    assert_eq!(fee_days(&ledger_of(&fixture())), [(2, 5), (4, 5), (5, 5)]);
    assert!(fee_days(&ledger_of(&without_e7_and_e9())).is_empty());
}

#[test]
fn criterion_3_holds_the_day_4_settlement_of_auth_a_is_accepted() {
    let ledger = ledger_of(&fixture());
    assert_eq!(rejection_of(&ledger, "E5"), None);
    assert_eq!(
        ledger.holds.get(&AuthId::new("Auth-A")).unwrap().settlement,
        Some(HoldSettlement {
            event: EventId::new("E5"),
            day: day(4),
            amount: aed("185.00"),
        })
    );
}

#[test]
fn criterion_4_holds_a_settlement_for_an_unknown_authorization_moves_no_money() {
    let ledger = ledger_of(&fixture());
    assert_eq!(
        rejection_of(&ledger, "E6"),
        Some(&RejectReason::UnknownAuthorization)
    );
    assert!(
        ledger
            .journal
            .postings()
            .iter()
            .all(|posting| posting.event != Some(EventId::new("E6")))
    );
}

#[test]
fn criterion_5_holds_a_hold_lowers_the_available_balance_but_not_the_ledger_balance() {
    let ledger = ledger_of(&fixture());
    assert_eq!(
        rejection_of(&ledger, "E8"),
        Some(&RejectReason::InsufficientAvailable {
            available: aed("-155.00")
        })
    );
    let held_at_day_2 = sum(
        Currency::Aed,
        ledger
            .holds
            .of(&AccountId::new("ACC-001"))
            .filter(|hold| hold.is_active_at_close_of(day(2)))
            .map(|hold| hold.amount),
    );
    assert_eq!(balance(&ledger, "ACC-001", 2, 2), aed("250.00"));
    assert_eq!(held_at_day_2, aed("200.00"));
}

#[test]
fn criterion_6_is_rejected_after_e9_the_fees_stay_and_the_balances_differ_from_before_e7() {
    let with_e7 = ledger_of(&fixture());
    let without_e7 = ledger_of(&without_e7_and_e9());
    assert_eq!(fee_days(&with_e7).len(), 3);
    assert!(fee_days(&without_e7).is_empty());
    assert_eq!(balance(&with_e7, "ACC-001", 4, 6), aed("415.00"));
    assert_eq!(balance(&without_e7, "ACC-001", 4, 6), aed("465.00"));
}

#[test]
fn criterion_7_is_rejected_three_parts_of_3_334_would_credit_10_002() {
    let ledger = ledger_of(&fixture());
    let parts: Vec<Money> = postings(&ledger, "ACC-002")
        .filter(|posting| posting.event == Some(EventId::new("E10")))
        .map(|posting| posting.amount)
        .collect();
    assert_eq!(parts, [bhd("3.334"), bhd("3.333"), bhd("3.333")]);
    assert_eq!(sum(Currency::Bhd, parts), bhd("10.000"));
    assert_eq!(sum(Currency::Bhd, [bhd("3.334"); 3]), bhd("10.002"));
}

#[test]
fn criterion_8_is_rejected_the_capitalization_is_the_sum_of_the_rounded_accruals() {
    let ledger = ledger_of(&fixture());
    for (account, currency, total) in [
        ("ACC-001", Currency::Aed, aed("0.93")),
        ("ACC-002", Currency::Bhd, bhd("0.008")),
    ] {
        let accrued = sum(
            currency,
            ledger
                .accruals
                .iter()
                .filter(|accrual| accrual.account.as_str() == account)
                .map(|accrual| accrual.amount),
        );
        let capitalized: Vec<Money> = postings(&ledger, account)
            .filter(|posting| posting.kind == PostingKind::InterestCapitalization)
            .map(|posting| posting.amount)
            .collect();
        assert_eq!(accrued, total);
        assert_eq!(capitalized, [total]);
    }
}
