use super::*;
use crate::parse::parse;

fn run(text: &str) -> Ledger {
    replay(&parse(text).unwrap()).unwrap()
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

/// `(value day, booked day)` of every overdraft fee on `account`, in recording order.
fn fees(ledger: &Ledger, account: &str) -> Vec<(u8, u8)> {
    ledger
        .journal
        .postings()
        .iter()
        .filter(|p| p.kind == PostingKind::OverdraftFee && p.account.as_str() == account)
        .map(|p| (p.value.number(), p.booked.number()))
        .collect()
}

fn rejections(ledger: &Ledger) -> Vec<(&str, RejectReason)> {
    ledger
        .rejections
        .iter()
        .map(|r| (r.event.as_str(), r.reason.clone()))
        .collect()
}

fn capitalization(ledger: &Ledger, account: &str) -> Option<Money> {
    ledger
        .journal
        .postings()
        .iter()
        .find(|p| p.kind == PostingKind::InterestCapitalization && p.account.as_str() == account)
        .map(|p| p.amount)
}

mod postings {
    use super::*;

    #[test]
    fn credits_and_debits_post_signed_amounts() {
        let ledger = run("ACCOUNT A AED 0.00
             EVENT C 1 1 A CREDIT AED 100.00
             EVENT D 1 1 A DEBIT AED 30.00");
        let amounts: Vec<Money> = ledger.journal.postings().iter().map(|p| p.amount).collect();
        // 70.00 earns 0.028 a day, rounded to 0.03, six times.
        assert_eq!(amounts, [aed("100.00"), aed("-30.00"), aed("0.18")]);
        assert_eq!(balance(&ledger, "A", 1, 1), aed("70.00"));
        assert!(ledger.rejections.is_empty());
    }

    #[test]
    fn instalments_split_the_total_with_the_extra_fils_first() {
        let ledger = run("ACCOUNT B BHD 0.000
             EVENT I 1 1 B CREDIT BHD 10.000 INSTALMENTS 3");
        let instalments: Vec<(PostingKind, Money)> = ledger
            .journal
            .postings()
            .iter()
            .filter(|p| p.event == Some(EventId::new("I")))
            .map(|p| (p.kind.clone(), p.amount))
            .collect();
        assert_eq!(
            instalments,
            [
                (PostingKind::Instalment { number: 1, of: 3 }, bhd("3.334")),
                (PostingKind::Instalment { number: 2, of: 3 }, bhd("3.333")),
                (PostingKind::Instalment { number: 3, of: 3 }, bhd("3.333")),
            ]
        );
    }

    #[test]
    fn an_unknown_account_or_a_foreign_currency_moves_no_money() {
        let ledger = run("ACCOUNT A AED 0.00
             EVENT U 1 1 NOPE CREDIT AED 1.00
             EVENT W 1 1 A CREDIT BHD 1.000");
        assert_eq!(
            rejections(&ledger),
            [
                ("U", RejectReason::UnknownAccount),
                (
                    "W",
                    RejectReason::CurrencyMismatch {
                        account: Currency::Aed,
                        event: Currency::Bhd,
                    }
                ),
            ]
        );
        assert!(ledger.journal.postings().is_empty());
    }

    #[test]
    fn a_late_event_keeps_its_booked_day_and_is_charged_at_the_next_close() {
        let ledger = run("ACCOUNT A AED 0.00
             EVENT C 1 1 A CREDIT AED 10.00
             EVENT X 3 3 A CREDIT AED 5.00
             EVENT L 2 2 A DEBIT AED 30.00");
        let late = ledger
            .journal
            .postings()
            .iter()
            .find(|p| p.event == Some(EventId::new("L")))
            .unwrap();
        assert_eq!(late.booked, day(2));
        assert_eq!(balance(&ledger, "A", 2, 2), aed("-20.00"));
        assert_eq!(fees(&ledger, "A"), [(2, 3), (3, 3), (4, 4), (5, 5), (6, 6)]);
    }
}

mod overdraft_fees {
    use super::*;

    #[test]
    fn every_day_that_closes_negative_costs_one_fee() {
        let ledger = run("ACCOUNT A AED 0.00
             EVENT D 1 1 A DEBIT AED 10.00");
        assert_eq!(
            fees(&ledger, "A"),
            [(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6)]
        );
        assert_eq!(balance(&ledger, "A", 6, 6), aed("-160.00"));
        assert_eq!(capitalization(&ledger, "A"), None);
    }

    #[test]
    fn a_day_that_closes_at_zero_costs_nothing() {
        let ledger = run("ACCOUNT A AED 10.00
             EVENT D 1 1 A DEBIT AED 10.00");
        assert_eq!(fees(&ledger, "A"), []);
        assert_eq!(ledger.journal.postings().len(), 1);
    }

    #[test]
    fn a_back_dated_debit_charges_the_past_days_when_it_is_booked() {
        let ledger = run("ACCOUNT A AED 100.00
             EVENT D 3 1 A DEBIT AED 150.00");
        assert_eq!(
            fees(&ledger, "A"),
            [(1, 3), (2, 3), (3, 3), (4, 4), (5, 5), (6, 6)]
        );
        assert_eq!(balance(&ledger, "A", 1, 1), aed("100.00"));
        assert_eq!(balance(&ledger, "A", 1, 6), aed("-75.00"));
    }

    #[test]
    fn a_fee_counts_in_the_balance_of_later_days() {
        // Without the Day 1 fee, Day 2 would close at +10.00 and owe nothing.
        let ledger = run("ACCOUNT A AED 0.00
             EVENT C 2 2 A CREDIT AED 20.00
             EVENT D 3 1 A DEBIT AED 10.00");
        assert_eq!(
            fees(&ledger, "A"),
            [(1, 3), (2, 3), (3, 3), (4, 4), (5, 5), (6, 6)]
        );
        assert_eq!(balance(&ledger, "A", 2, 6), aed("-40.00"));
    }

    #[test]
    fn fees_stay_after_a_reversal_and_are_flagged_for_review() {
        let ledger = run("ACCOUNT A AED 100.00
             ACCOUNT B AED 0.00
             EVENT X 1 1 B DEBIT AED 10.00
             EVENT D 2 2 A DEBIT AED 150.00
             EVENT R 3 2 A REVERSAL D");
        assert_eq!(fees(&ledger, "A"), [(2, 2)]);
        assert_eq!(balance(&ledger, "A", 2, 6), aed("75.00"));
        assert_eq!(fees(&ledger, "B").len(), 6);
        let flagged: Vec<(&str, u8)> = ledger
            .fees_to_review()
            .unwrap()
            .iter()
            .map(|fee| (fee.account.as_str(), fee.value.number()))
            .collect();
        assert_eq!(flagged, [("A", 2)]);
    }

    #[test]
    fn a_fee_is_judged_by_its_day_without_the_fee_itself() {
        // After the reversal Day 2 closes at +10.00 without its fee and at -15.00 with it.
        let ledger = run("ACCOUNT A AED 10.00
             EVENT D 2 2 A DEBIT AED 150.00
             EVENT R 3 2 A REVERSAL D");
        assert_eq!(fees(&ledger, "A"), [(2, 2), (3, 3), (4, 4), (5, 5), (6, 6)]);
        assert_eq!(balance(&ledger, "A", 2, 6), aed("-15.00"));
        let flagged: Vec<u8> = ledger
            .fees_to_review()
            .unwrap()
            .iter()
            .map(|fee| fee.value.number())
            .collect();
        assert_eq!(flagged, [2]);
    }

    #[test]
    fn a_negative_day_in_a_currency_without_a_fee_is_reported_once() {
        let ledger = run("ACCOUNT B BHD 0.000
             EVENT D 1 1 B DEBIT BHD 1.000");
        assert_eq!(fees(&ledger, "B"), []);
        let missing: Vec<(u8, u8)> = ledger
            .missing_fees
            .iter()
            .map(|m| (m.day.number(), m.found_at_close_of.number()))
            .collect();
        assert_eq!(missing, [(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6)]);
        assert!(
            ledger
                .missing_fees
                .iter()
                .all(|m| m.currency == Currency::Bhd)
        );
    }
}

mod authorizations {
    use super::*;

    fn auth_ids(ledger: &Ledger) -> Vec<&str> {
        ledger.holds.all().iter().map(|h| h.auth.as_str()).collect()
    }

    #[test]
    fn a_hold_reduces_the_available_balance_but_not_the_ledger_balance() {
        let ledger = run("ACCOUNT A AED 100.00
             EVENT H1 1 1 A AUTHORIZATION AUTH-1 AED 60.00
             EVENT H2 1 1 A AUTHORIZATION AUTH-2 AED 50.00
             EVENT H3 1 1 A AUTHORIZATION AUTH-3 AED 40.00");
        assert_eq!(auth_ids(&ledger), ["AUTH-1", "AUTH-3"]);
        assert_eq!(
            rejections(&ledger),
            [(
                "H2",
                RejectReason::InsufficientAvailable {
                    available: aed("40.00")
                }
            )]
        );
        assert_eq!(balance(&ledger, "A", 1, 1), aed("100.00"));
    }

    #[test]
    fn an_authorization_id_can_be_used_once() {
        let ledger = run("ACCOUNT A AED 100.00
             EVENT H1 1 1 A AUTHORIZATION AUTH-1 AED 10.00
             EVENT H2 1 1 A AUTHORIZATION AUTH-1 AED 10.00");
        assert_eq!(
            rejections(&ledger),
            [("H2", RejectReason::DuplicateAuthorization)]
        );
        assert_eq!(auth_ids(&ledger), ["AUTH-1"]);
    }

    #[test]
    fn a_settlement_for_less_closes_the_hold_and_releases_the_rest() {
        let ledger = run("ACCOUNT A AED 100.00
             EVENT H1 1 1 A AUTHORIZATION AUTH-1 AED 60.00
             EVENT S 2 2 A SETTLEMENT AUTH-1 AED 45.00
             EVENT H2 2 2 A AUTHORIZATION AUTH-2 AED 55.00");
        assert!(ledger.rejections.is_empty());
        let first = ledger.holds.all().first().unwrap();
        assert!(!first.is_open());
        assert_eq!(first.released(), Ok(Some(aed("15.00"))));
        assert_eq!(balance(&ledger, "A", 2, 2), aed("55.00"));
    }

    #[test]
    fn a_settlement_above_the_hold_is_rejected_and_the_hold_stays() {
        let ledger = run("ACCOUNT A AED 100.00
             EVENT H 1 1 A AUTHORIZATION AUTH-1 AED 60.00
             EVENT S 2 2 A SETTLEMENT AUTH-1 AED 60.01");
        assert_eq!(
            rejections(&ledger),
            [(
                "S",
                RejectReason::SettlementExceedsHold { held: aed("60.00") }
            )]
        );
        assert!(ledger.holds.all().first().unwrap().is_open());
        assert_eq!(balance(&ledger, "A", 2, 2), aed("100.00"));
    }

    #[test]
    fn a_settlement_needs_an_open_authorization_on_the_same_account() {
        let ledger = run("ACCOUNT A AED 100.00
             ACCOUNT B AED 100.00
             EVENT Z 1 1 A SETTLEMENT AUTH-Z AED 10.00
             EVENT H 1 1 A AUTHORIZATION AUTH-1 AED 60.00
             EVENT O 1 1 B SETTLEMENT AUTH-1 AED 60.00
             EVENT S1 2 2 A SETTLEMENT AUTH-1 AED 60.00
             EVENT S2 2 2 A SETTLEMENT AUTH-1 AED 10.00");
        assert_eq!(
            rejections(&ledger),
            [
                ("Z", RejectReason::UnknownAuthorization),
                ("O", RejectReason::WrongAccount),
                ("S2", RejectReason::HoldAlreadyClosed),
            ]
        );
        assert_eq!(balance(&ledger, "A", 2, 2), aed("40.00"));
        assert_eq!(balance(&ledger, "B", 2, 2), aed("100.00"));
    }
}

mod reversals {
    use super::*;

    #[test]
    fn a_reversal_compensates_every_posting_on_its_own_value_day() {
        let ledger = run("ACCOUNT B BHD 0.000
             EVENT I 1 1 B CREDIT BHD 10.000 INSTALMENTS 3
             EVENT R 3 2 B REVERSAL I
             EVENT R2 4 4 B REVERSAL I");
        let reversals: Vec<(Money, u8, u8)> = ledger
            .journal
            .postings()
            .iter()
            .filter(|p| p.event == Some(EventId::new("R")))
            .map(|p| (p.amount, p.value.number(), p.booked.number()))
            .collect();
        assert_eq!(
            reversals,
            [
                (bhd("-3.334"), 2, 3),
                (bhd("-3.333"), 2, 3),
                (bhd("-3.333"), 2, 3),
            ]
        );
        assert_eq!(rejections(&ledger), [("R2", RejectReason::AlreadyReversed)]);
        assert_eq!(balance(&ledger, "B", 1, 6), bhd("10.000"));
        assert_eq!(balance(&ledger, "B", 2, 2), bhd("10.000"));
        assert_eq!(balance(&ledger, "B", 2, 3), bhd("0.000"));
    }

    #[test]
    fn a_reversal_needs_an_earlier_event_that_moved_money() {
        let ledger = run("ACCOUNT A AED 100.00
             EVENT H 1 1 A AUTHORIZATION AUTH-1 AED 10.00
             EVENT R1 1 1 A REVERSAL NOPE
             EVENT R2 1 1 A REVERSAL H
             EVENT R3 1 1 A REVERSAL R2
             EVENT R4 1 1 A REVERSAL C
             EVENT C 1 1 A CREDIT AED 5.00");
        assert_eq!(
            rejections(&ledger),
            [
                ("R1", RejectReason::UnknownReversalTarget),
                ("R2", RejectReason::NothingToReverse),
                ("R3", RejectReason::NothingToReverse),
                ("R4", RejectReason::UnknownReversalTarget),
            ]
        );
    }

    #[test]
    fn a_reversal_must_come_from_the_account_it_reverses() {
        let ledger = run("ACCOUNT A AED 0.00
             ACCOUNT B AED 0.00
             EVENT C 1 1 A CREDIT AED 5.00
             EVENT R 1 1 B REVERSAL C");
        assert_eq!(rejections(&ledger), [("R", RejectReason::WrongAccount)]);
        assert_eq!(balance(&ledger, "A", 1, 1), aed("5.00"));
    }
}

mod interest {
    use super::*;

    #[test]
    fn each_day_rounds_half_even_and_the_capitalization_is_their_sum() {
        // 37.50 earns exactly 0.015 a day and 12.50 earns exactly 0.005.
        let ledger = run("ACCOUNT A AED 37.50
             ACCOUNT Z AED 12.50");
        let a: Vec<Money> = ledger
            .accruals
            .iter()
            .filter(|accrual| accrual.account.as_str() == "A")
            .map(|accrual| accrual.amount)
            .collect();
        assert_eq!(a, [aed("0.02"); 6]);
        assert_eq!(capitalization(&ledger, "A"), Some(aed("0.12")));
        assert_eq!(balance(&ledger, "A", 6, 6), aed("37.62"));
        assert_eq!(capitalization(&ledger, "Z"), None);
    }

    #[test]
    fn accruals_use_each_day_s_final_balance() {
        let ledger = run("ACCOUNT A AED 0.00
             EVENT C 1 1 A CREDIT AED 100.00
             EVENT L 5 2 A CREDIT AED 100.00");
        let day_2 = ledger
            .accruals
            .iter()
            .find(|accrual| accrual.day == day(2))
            .unwrap();
        assert_eq!((day_2.balance, day_2.amount), (aed("200.00"), aed("0.08")));
        assert_eq!(capitalization(&ledger, "A"), Some(aed("0.44")));
    }

    #[test]
    fn the_capitalization_is_one_credit_on_day_6() {
        let ledger = run("ACCOUNT A AED 1000.00");
        let credits: Vec<&Posting> = ledger
            .journal
            .postings()
            .iter()
            .filter(|p| p.kind == PostingKind::InterestCapitalization)
            .collect();
        assert_eq!(credits.len(), 1);
        let credit = credits.first().unwrap();
        assert_eq!((credit.value, credit.booked), (Day::LAST, Day::LAST));
        assert_eq!(credit.amount, aed("2.40"));
    }
}

mod invariant_checks {
    use super::*;

    #[test]
    fn a_close_stops_on_a_ledger_that_already_has_two_fees_for_one_day() {
        let scenario = parse("ACCOUNT A AED 100.00").unwrap();
        let mut engine = Engine::new(&scenario.accounts);
        for _ in 0..2 {
            let fee = Posting {
                event: None,
                account: AccountId::new("A"),
                booked: day(1),
                value: day(1),
                kind: PostingKind::OverdraftFee,
                amount: aed("-25.00"),
            };
            engine.ledger.journal.append(fee).unwrap();
        }

        assert_eq!(
            engine.close(day(1)),
            Err(ReplayError::Invariant(InvariantViolation::DuplicateFee {
                account: AccountId::new("A"),
                day: day(1),
            }))
        );
    }
}
