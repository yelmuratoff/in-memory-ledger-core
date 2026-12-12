//! The append-only record of money movements, with balances on two time axes.

use std::collections::BTreeMap;

use thiserror::Error;

use crate::day::Day;
use crate::ids::{AccountId, EventId};
use crate::money::{Currency, Money, MoneyError};
use crate::scenario::Account;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostingKind {
    Credit,
    Debit,
    Settlement,
    Instalment { number: u32, of: u32 },
    Reversal { of: EventId },
    OverdraftFee,
    InterestCapitalization,
}

/// One movement on one account. A positive amount adds to the balance, a negative one takes from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posting {
    /// The event that caused the posting; `None` for fees and interest the ledger raised itself.
    pub event: Option<EventId>,
    pub account: AccountId,
    pub booked: Day,
    pub value: Day,
    pub kind: PostingKind,
    pub amount: Money,
}

/// Which postings a balance counts: value date on or before `value_through`,
/// booked on or before `booked_through`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsOf {
    pub value_through: Day,
    pub booked_through: Day,
}

impl AsOf {
    /// The balance of `day` as it stood when `day` closed.
    pub const fn close_of(day: Day) -> Self {
        Self {
            value_through: day,
            booked_through: day,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum JournalError {
    #[error("unknown account {0}")]
    UnknownAccount(AccountId),
    #[error("account {account} holds {expected}, not {found}")]
    WrongCurrency {
        account: AccountId,
        expected: Currency,
        found: Currency,
    },
    #[error(transparent)]
    Money(#[from] MoneyError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Journal {
    accounts: BTreeMap<AccountId, AccountEntries>,
    postings: Vec<Posting>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AccountEntries {
    opening: Money,
    /// Positions in `Journal::postings`, in the order recorded.
    positions: Vec<usize>,
}

impl Journal {
    pub fn new(accounts: &[Account]) -> Self {
        let accounts = accounts
            .iter()
            .map(|account| {
                let entries = AccountEntries {
                    opening: account.opening,
                    positions: Vec::new(),
                };
                (account.id.clone(), entries)
            })
            .collect();
        Self {
            accounts,
            postings: Vec::new(),
        }
    }

    pub fn currency(&self, account: &AccountId) -> Option<Currency> {
        self.accounts
            .get(account)
            .map(|entries| entries.opening.currency())
    }

    /// Records a posting. Nothing already recorded changes.
    pub fn append(&mut self, posting: Posting) -> Result<(), JournalError> {
        let entries = self
            .accounts
            .get_mut(&posting.account)
            .ok_or_else(|| JournalError::UnknownAccount(posting.account.clone()))?;
        let expected = entries.opening.currency();
        let found = posting.amount.currency();
        if expected != found {
            return Err(JournalError::WrongCurrency {
                account: posting.account,
                expected,
                found,
            });
        }
        entries.positions.push(self.postings.len());
        self.postings.push(posting);
        Ok(())
    }

    /// Every posting in the order it was recorded.
    pub fn postings(&self) -> &[Posting] {
        &self.postings
    }

    /// The postings on `account` in the order they were recorded; none for an unknown account.
    pub fn postings_of(&self, account: &AccountId) -> impl Iterator<Item = &Posting> + Clone {
        self.accounts
            .get(account)
            .into_iter()
            .flat_map(|entries| &entries.positions)
            .filter_map(|&position| self.postings.get(position))
    }

    /// The opening balance plus every posting on `account` that `as_of` counts.
    pub fn balance(&self, account: &AccountId, as_of: AsOf) -> Result<Money, JournalError> {
        let opening = self
            .accounts
            .get(account)
            .ok_or_else(|| JournalError::UnknownAccount(account.clone()))?
            .opening;
        self.postings_of(account)
            .filter(|posting| {
                posting.value <= as_of.value_through && posting.booked <= as_of.booked_through
            })
            .try_fold(opening, |total, posting| total.checked_add(posting.amount))
            .map_err(JournalError::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(number: u8) -> Day {
        Day::new(number).unwrap()
    }

    fn aed(minor: i64) -> Money {
        Money::from_minor(Currency::Aed, minor)
    }

    fn account(id: &str, opening: Money) -> Account {
        Account {
            id: AccountId::new(id),
            currency: opening.currency(),
            opening,
        }
    }

    fn posting(account: &str, booked: u8, value: u8, amount: Money) -> Posting {
        Posting {
            event: None,
            account: AccountId::new(account),
            booked: day(booked),
            value: day(value),
            kind: PostingKind::Credit,
            amount,
        }
    }

    fn journal() -> Journal {
        Journal::new(&[
            account("A", aed(1_000)),
            account("B", Money::zero(Currency::Bhd)),
        ])
    }

    #[test]
    fn balance_starts_from_the_opening_balance() {
        let journal = journal();
        let a = AccountId::new("A");
        assert_eq!(journal.balance(&a, AsOf::close_of(day(1))), Ok(aed(1_000)));
    }

    #[test]
    fn balance_counts_postings_by_value_date() {
        let mut journal = journal();
        journal.append(posting("A", 1, 1, aed(500))).unwrap();
        journal.append(posting("A", 3, 3, aed(-200))).unwrap();
        let a = AccountId::new("A");
        assert_eq!(journal.balance(&a, AsOf::close_of(day(2))), Ok(aed(1_500)));
        assert_eq!(journal.balance(&a, AsOf::close_of(day(3))), Ok(aed(1_300)));
    }

    #[test]
    fn a_back_dated_posting_changes_the_past_only_once_it_is_booked() {
        let mut journal = journal();
        journal.append(posting("A", 1, 1, aed(500))).unwrap();
        journal.append(posting("A", 5, 2, aed(-2_000))).unwrap();
        let a = AccountId::new("A");
        assert_eq!(journal.balance(&a, AsOf::close_of(day(2))), Ok(aed(1_500)));
        let day_2_as_known_on_day_4 = AsOf {
            value_through: day(2),
            booked_through: day(4),
        };
        assert_eq!(journal.balance(&a, day_2_as_known_on_day_4), Ok(aed(1_500)));
        let day_2_as_known_on_day_5 = AsOf {
            value_through: day(2),
            booked_through: day(5),
        };
        assert_eq!(journal.balance(&a, day_2_as_known_on_day_5), Ok(aed(-500)));
        let day_1_as_known_on_day_6 = AsOf {
            value_through: day(1),
            booked_through: day(6),
        };
        assert_eq!(journal.balance(&a, day_1_as_known_on_day_6), Ok(aed(1_500)));
    }

    #[test]
    fn balance_ignores_other_accounts() {
        let mut journal = journal();
        journal
            .append(posting("B", 1, 1, Money::from_minor(Currency::Bhd, 10_000)))
            .unwrap();
        let a = AccountId::new("A");
        assert_eq!(journal.balance(&a, AsOf::close_of(day(6))), Ok(aed(1_000)));
    }

    #[test]
    fn append_keeps_recording_order() {
        let mut journal = journal();
        let late = posting("A", 5, 2, aed(-2_000));
        let early = posting("A", 1, 1, aed(500));
        journal.append(late.clone()).unwrap();
        journal.append(early.clone()).unwrap();
        assert_eq!(journal.postings(), [late, early]);
    }

    #[test]
    fn postings_of_lists_one_account_in_recording_order() {
        let mut journal = journal();
        let first = posting("A", 3, 3, aed(500));
        let other = posting("B", 1, 1, Money::from_minor(Currency::Bhd, 10_000));
        let second = posting("A", 1, 1, aed(-200));
        journal.append(first.clone()).unwrap();
        journal.append(other.clone()).unwrap();
        journal
            .append(posting("A", 1, 1, Money::zero(Currency::Bhd)))
            .unwrap_err();
        journal.append(second.clone()).unwrap();
        let a: Vec<&Posting> = journal.postings_of(&AccountId::new("A")).collect();
        assert_eq!(a, [&first, &second]);
        let b: Vec<&Posting> = journal.postings_of(&AccountId::new("B")).collect();
        assert_eq!(b, [&other]);
        assert_eq!(journal.postings_of(&AccountId::new("C")).count(), 0);
    }

    #[test]
    fn append_refuses_an_unknown_account() {
        let mut journal = journal();
        assert_eq!(
            journal.append(posting("C", 1, 1, aed(500))),
            Err(JournalError::UnknownAccount(AccountId::new("C")))
        );
        assert!(journal.postings().is_empty());
        assert_eq!(
            journal.balance(&AccountId::new("C"), AsOf::close_of(day(1))),
            Err(JournalError::UnknownAccount(AccountId::new("C")))
        );
    }

    #[test]
    fn append_refuses_a_posting_in_another_currency() {
        let mut journal = journal();
        assert_eq!(
            journal.append(posting("B", 1, 1, aed(500))),
            Err(JournalError::WrongCurrency {
                account: AccountId::new("B"),
                expected: Currency::Bhd,
                found: Currency::Aed,
            })
        );
        assert!(journal.postings().is_empty());
    }

    #[test]
    fn balance_reports_overflow() {
        let mut journal = journal();
        journal.append(posting("A", 1, 1, aed(i64::MAX))).unwrap();
        assert_eq!(
            journal.balance(&AccountId::new("A"), AsOf::close_of(day(1))),
            Err(JournalError::Money(MoneyError::Overflow))
        );
    }
}
