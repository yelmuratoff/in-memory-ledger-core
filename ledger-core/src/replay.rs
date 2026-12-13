//! Replays the event stream into a journal, closing each day with its overdraft fees and
//! ending the window with interest capitalization.

use std::collections::BTreeMap;

use thiserror::Error;

use crate::day::Day;
use crate::holds::{Hold, HoldSettlement, Holds, HoldsError};
use crate::ids::{AccountId, AuthId, EventId};
use crate::journal::{AsOf, Journal, JournalError, Posting, PostingKind};
use crate::money::{Currency, Money, MoneyError};
use crate::policy::{allocate, daily_accrual, overdraft_fee};
use crate::scenario::{Account, Event, EventKind, Scenario};

mod invariants;

pub use invariants::InvariantViolation;
use invariants::Recorded;

/// Why an event moved no money.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RejectReason {
    #[error("unknown account")]
    UnknownAccount,
    #[error("amount is in {event}, the account holds {account}")]
    CurrencyMismatch { account: Currency, event: Currency },
    #[error("authorization id already used")]
    DuplicateAuthorization,
    #[error("available balance {available} does not cover the hold")]
    InsufficientAvailable { available: Money },
    #[error("unknown authorization")]
    UnknownAuthorization,
    #[error("the referenced item belongs to another account")]
    WrongAccount,
    #[error("authorization already settled")]
    HoldAlreadyClosed,
    #[error("settlement exceeds the {held} held")]
    SettlementExceedsHold { held: Money },
    #[error("unknown event to reverse")]
    UnknownReversalTarget,
    #[error("the reversed event moved no money")]
    NothingToReverse,
    #[error("event already reversed")]
    AlreadyReversed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub event: EventId,
    pub booked: Day,
    pub value: Day,
    pub account: AccountId,
    pub kind: EventKind,
    pub reason: RejectReason,
}

/// A day that closed below zero on an account whose currency has no overdraft fee.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFee {
    pub account: AccountId,
    pub currency: Currency,
    pub day: Day,
    pub found_at_close_of: Day,
}

/// One day's interest, computed at the end of the window from that day's final balance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accrual {
    pub account: AccountId,
    pub day: Day,
    pub balance: Money,
    pub amount: Money,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReplayError {
    #[error(transparent)]
    Journal(#[from] JournalError),
    #[error(transparent)]
    Money(#[from] MoneyError),
    #[error(transparent)]
    Holds(#[from] HoldsError),
    #[error(transparent)]
    Invariant(#[from] InvariantViolation),
}

/// The state of the ledger after the whole window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ledger {
    pub accounts: Vec<Account>,
    pub journal: Journal,
    pub holds: Holds,
    pub rejections: Vec<Rejection>,
    pub missing_fees: Vec<MissingFee>,
    pub accruals: Vec<Accrual>,
}

impl Ledger {
    /// Fees whose day, on the journal as it stands now and without the fee itself, is no longer negative.
    pub fn fees_to_review(&self) -> Result<Vec<&Posting>, ReplayError> {
        let mut flagged = Vec::new();
        for fee in self.journal.postings() {
            if fee.kind != PostingKind::OverdraftFee {
                continue;
            }
            let as_known_now = AsOf {
                value_through: fee.value,
                booked_through: Day::LAST,
            };
            let with_fee = self.journal.balance(&fee.account, as_known_now)?;
            if !with_fee.checked_sub(fee.amount)?.is_negative() {
                flagged.push(fee);
            }
        }
        Ok(flagged)
    }
}

/// Replays `scenario.events` in the order given. Each day closes when the stream first reaches a
/// later booked day; days the stream skips still close. Day 6 closes after the last event, then
/// the day accruals are computed and capitalized.
pub fn replay(scenario: &Scenario) -> Result<Ledger, ReplayError> {
    let mut engine = Engine::new(&scenario.accounts);
    let mut closes = Day::window().peekable();
    for event in &scenario.events {
        while let Some(&day) = closes.peek()
            && day < event.booked
        {
            engine.close(day)?;
            closes.next();
        }
        engine.apply(event)?;
    }
    for day in closes {
        engine.close(day)?;
    }
    engine.capitalize()?;
    Ok(engine.ledger)
}

enum Refusal {
    Reject(RejectReason),
    Fail(ReplayError),
}

impl From<RejectReason> for Refusal {
    fn from(reason: RejectReason) -> Self {
        Self::Reject(reason)
    }
}

impl From<JournalError> for Refusal {
    fn from(error: JournalError) -> Self {
        Self::Fail(error.into())
    }
}

impl From<MoneyError> for Refusal {
    fn from(error: MoneyError) -> Self {
        Self::Fail(error.into())
    }
}

impl From<HoldsError> for Refusal {
    fn from(error: HoldsError) -> Self {
        Self::Fail(error.into())
    }
}

struct Engine {
    ledger: Ledger,
    seen: BTreeMap<EventId, AccountId>,
}

impl Engine {
    fn new(accounts: &[Account]) -> Self {
        Self {
            ledger: Ledger {
                accounts: accounts.to_vec(),
                journal: Journal::new(accounts),
                holds: Holds::default(),
                rejections: Vec::new(),
                missing_fees: Vec::new(),
                accruals: Vec::new(),
            },
            seen: BTreeMap::new(),
        }
    }

    fn apply(&mut self, event: &Event) -> Result<(), ReplayError> {
        let before = Recorded::of(&self.ledger);
        let outcome = self.try_apply(event);
        self.seen.insert(event.id.clone(), event.account.clone());
        match outcome {
            Ok(()) => invariants::after_acceptance(&self.ledger, event, before),
            Err(Refusal::Reject(reason)) => {
                invariants::after_rejection(&self.ledger, event, before)?;
                self.ledger.rejections.push(Rejection {
                    event: event.id.clone(),
                    booked: event.booked,
                    value: event.value,
                    account: event.account.clone(),
                    kind: event.kind.clone(),
                    reason,
                });
                Ok(())
            }
            Err(Refusal::Fail(error)) => Err(error),
        }
    }

    fn try_apply(&mut self, event: &Event) -> Result<(), Refusal> {
        let currency = self
            .ledger
            .journal
            .currency(&event.account)
            .ok_or(RejectReason::UnknownAccount)?;
        match &event.kind {
            EventKind::Credit { amount } => {
                same_currency(currency, *amount)?;
                self.post(event, PostingKind::Credit, *amount)
            }
            EventKind::Debit { amount } => {
                same_currency(currency, *amount)?;
                self.post(event, PostingKind::Debit, amount.checked_neg()?)
            }
            EventKind::InstalmentCredit { total, instalments } => {
                same_currency(currency, *total)?;
                let parts = allocate(*total, *instalments)?;
                for (number, amount) in (1..).zip(parts) {
                    let kind = PostingKind::Instalment {
                        number,
                        of: instalments.get(),
                    };
                    self.post(event, kind, amount)?;
                }
                Ok(())
            }
            EventKind::Authorization { auth, amount } => {
                same_currency(currency, *amount)?;
                self.authorize(event, auth, *amount)
            }
            EventKind::Settlement { auth, amount } => {
                same_currency(currency, *amount)?;
                self.settle(event, auth, *amount)
            }
            EventKind::Reversal { target } => self.reverse(event, target),
        }
    }

    fn post(&mut self, event: &Event, kind: PostingKind, amount: Money) -> Result<(), Refusal> {
        self.ledger.journal.append(Posting {
            event: Some(event.id.clone()),
            account: event.account.clone(),
            booked: event.booked,
            value: event.value,
            kind,
            amount,
        })?;
        Ok(())
    }

    fn authorize(&mut self, event: &Event, auth: &AuthId, amount: Money) -> Result<(), Refusal> {
        if self.ledger.holds.get(auth).is_some() {
            return Err(RejectReason::DuplicateAuthorization.into());
        }
        let ledger_balance = self
            .ledger
            .journal
            .balance(&event.account, AsOf::close_of(event.booked))?;
        let held = self
            .ledger
            .holds
            .of(&event.account)
            .filter(|hold| hold.is_open())
            .try_fold(Money::zero(amount.currency()), |total, hold| {
                total.checked_add(hold.amount)
            })?;
        let available = ledger_balance.checked_sub(held)?;
        if available.checked_sub(amount)?.is_negative() {
            return Err(RejectReason::InsufficientAvailable { available }.into());
        }
        self.ledger.holds.place(Hold {
            auth: auth.clone(),
            event: event.id.clone(),
            account: event.account.clone(),
            amount,
            placed: event.booked,
            settlement: None,
        })?;
        Ok(())
    }

    fn settle(&mut self, event: &Event, auth: &AuthId, amount: Money) -> Result<(), Refusal> {
        let hold = self
            .ledger
            .holds
            .get(auth)
            .ok_or(RejectReason::UnknownAuthorization)?;
        if hold.account != event.account {
            return Err(RejectReason::WrongAccount.into());
        }
        if !hold.is_open() {
            return Err(RejectReason::HoldAlreadyClosed.into());
        }
        if hold.amount.checked_sub(amount)?.is_negative() {
            return Err(RejectReason::SettlementExceedsHold { held: hold.amount }.into());
        }
        self.ledger.journal.append(Posting {
            event: Some(event.id.clone()),
            account: event.account.clone(),
            booked: event.booked,
            value: event.value,
            kind: PostingKind::Settlement,
            amount: amount.checked_neg()?,
        })?;
        let settlement = HoldSettlement {
            event: event.id.clone(),
            day: event.booked,
            amount,
        };
        self.ledger.holds.settle(auth, settlement)?;
        Ok(())
    }

    fn reverse(&mut self, event: &Event, target: &EventId) -> Result<(), Refusal> {
        let target_account = self
            .seen
            .get(target)
            .ok_or(RejectReason::UnknownReversalTarget)?;
        let journal = &self.ledger.journal;
        if journal
            .postings_of(target_account)
            .any(|posting| posting.kind == PostingKind::Reversal { of: target.clone() })
        {
            return Err(RejectReason::AlreadyReversed.into());
        }
        let originals: Vec<Posting> = journal
            .postings_of(target_account)
            .filter(|posting| posting.event.as_ref() == Some(target))
            .cloned()
            .collect();
        if originals.is_empty() {
            return Err(RejectReason::NothingToReverse.into());
        }
        if target_account != &event.account {
            return Err(RejectReason::WrongAccount.into());
        }
        for original in originals {
            let kind = PostingKind::Reversal { of: target.clone() };
            self.post(event, kind, original.amount.checked_neg()?)?;
        }
        Ok(())
    }

    /// Closes `today`: every day up to it, oldest first, that is now negative and has no fee yet
    /// gets one. A fee counts in the days after it, so one fee can make a later day negative.
    fn close(&mut self, today: Day) -> Result<(), ReplayError> {
        for account in &self.ledger.accounts {
            for day in Day::window().take_while(|day| *day <= today) {
                let as_known_today = AsOf {
                    value_through: day,
                    booked_through: today,
                };
                let balance = self.ledger.journal.balance(&account.id, as_known_today)?;
                if !balance.is_negative() || fee_handled(&self.ledger, &account.id, day) {
                    continue;
                }
                match overdraft_fee(account.currency) {
                    Some(fee) => self.ledger.journal.append(Posting {
                        event: None,
                        account: account.id.clone(),
                        booked: today,
                        value: day,
                        kind: PostingKind::OverdraftFee,
                        amount: fee.checked_neg()?,
                    })?,
                    None => self.ledger.missing_fees.push(MissingFee {
                        account: account.id.clone(),
                        currency: account.currency,
                        day,
                        found_at_close_of: today,
                    }),
                }
            }
        }
        invariants::after_close(&self.ledger)
    }

    /// Computes each day's accrual from its final balance and posts their sum as one credit on Day 6.
    fn capitalize(&mut self) -> Result<(), ReplayError> {
        for account in &self.ledger.accounts {
            let mut total = Money::zero(account.currency);
            for day in Day::window() {
                let as_known_now = AsOf {
                    value_through: day,
                    booked_through: Day::LAST,
                };
                let balance = self.ledger.journal.balance(&account.id, as_known_now)?;
                let amount = daily_accrual(balance)?;
                total = total.checked_add(amount)?;
                self.ledger.accruals.push(Accrual {
                    account: account.id.clone(),
                    day,
                    balance,
                    amount,
                });
            }
            if total.minor() > 0 {
                self.ledger.journal.append(Posting {
                    event: None,
                    account: account.id.clone(),
                    booked: Day::LAST,
                    value: Day::LAST,
                    kind: PostingKind::InterestCapitalization,
                    amount: total,
                })?;
            }
        }
        Ok(())
    }
}

fn same_currency(account: Currency, amount: Money) -> Result<(), RejectReason> {
    if account == amount.currency() {
        Ok(())
    } else {
        Err(RejectReason::CurrencyMismatch {
            account,
            event: amount.currency(),
        })
    }
}

fn fee_handled(ledger: &Ledger, account: &AccountId, day: Day) -> bool {
    let charged = ledger
        .journal
        .postings_of(account)
        .any(|posting| posting.kind == PostingKind::OverdraftFee && posting.value == day);
    let refused = ledger
        .missing_fees
        .iter()
        .any(|missing| &missing.account == account && missing.day == day);
    charged || refused
}

#[cfg(test)]
mod tests;
