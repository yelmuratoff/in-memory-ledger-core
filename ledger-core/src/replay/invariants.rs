//! What must hold after every event and every close, whatever the policy readings say. A violation
//! means the engine is wrong, so the replay stops rather than report on a broken ledger.

use std::collections::BTreeSet;

use thiserror::Error;

use crate::day::Day;
use crate::ids::{AccountId, AuthId, EventId};
use crate::journal::{AsOf, JournalError, Posting, PostingKind};
use crate::money::{Currency, Money};
use crate::scenario::{Event, EventKind};

use super::{Ledger, ReplayError};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvariantViolation {
    #[error("rejected event {event} recorded a posting or placed or settled a hold")]
    RejectedEventRecordedSomething { event: EventId },
    #[error("the journal lost postings while event {event} was applied")]
    JournalShrank { event: EventId },
    #[error("event {event} made {posted} postings, it should make {expected}")]
    WrongPostingCount {
        event: EventId,
        posted: usize,
        expected: usize,
    },
    #[error("a posting for event {event} does not carry its id, account, days and kind")]
    PostingDoesNotMatchEvent { event: EventId },
    #[error("event {event} moved {moved}, it names {named}")]
    WrongAmountMoved {
        event: EventId,
        moved: Money,
        named: Money,
    },
    #[error("event {event} placed or settled a hold it does not name")]
    WrongHoldChange { event: EventId },
    #[error("authorization {event} did not place its hold {auth}")]
    AuthorizationDidNotPlaceHold { event: EventId, auth: AuthId },
    #[error("authorization {auth} left {account} with available balance {available}")]
    AuthorizationOverdrewAvailable {
        auth: AuthId,
        account: AccountId,
        available: Money,
    },
    #[error("settlement {event} did not close authorization {auth} within its hold")]
    SettlementDidNotCloseHold { event: EventId, auth: AuthId },
    #[error("event {target} still nets {net} after its reversal")]
    ReversalLeftResidue { target: EventId, net: Money },
    #[error("{account} has more than one overdraft fee for {day}")]
    DuplicateFee { account: AccountId, day: Day },
}

/// How much the ledger had recorded before an event, to tell what the event added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Recorded {
    postings: usize,
    holds: usize,
    settled: usize,
}

impl Recorded {
    pub(super) fn of(ledger: &Ledger) -> Self {
        Self {
            postings: ledger.journal.postings().len(),
            holds: ledger.holds.all().len(),
            settled: ledger.holds.settled(),
        }
    }
}

struct Expected {
    postings: usize,
    moved: Money,
    placed: usize,
    settled: usize,
}

impl Expected {
    const fn postings(postings: usize, moved: Money) -> Self {
        Self {
            postings,
            moved,
            placed: 0,
            settled: 0,
        }
    }
}

/// A rejected event recorded no posting, placed no hold and settled none.
pub(super) fn after_rejection(
    ledger: &Ledger,
    event: &Event,
    before: Recorded,
) -> Result<(), ReplayError> {
    if Recorded::of(ledger) == before {
        return Ok(());
    }
    Err(InvariantViolation::RejectedEventRecordedSomething {
        event: event.id.clone(),
    }
    .into())
}

/// An accepted event posted, on its own account and days and under its own kind, exactly the
/// postings and money it names, and changed only the hold it names.
pub(super) fn after_acceptance(
    ledger: &Ledger,
    event: &Event,
    before: Recorded,
) -> Result<(), ReplayError> {
    let posted = ledger
        .journal
        .postings()
        .get(before.postings..)
        .ok_or_else(|| InvariantViolation::JournalShrank {
            event: event.id.clone(),
        })?;
    let currency = ledger
        .journal
        .currency(&event.account)
        .ok_or_else(|| JournalError::UnknownAccount(event.account.clone()))?;
    let expected = expectation(ledger, event, currency)?;
    if posted.len() != expected.postings {
        return Err(InvariantViolation::WrongPostingCount {
            event: event.id.clone(),
            posted: posted.len(),
            expected: expected.postings,
        }
        .into());
    }
    if !posted
        .iter()
        .zip(1..)
        .all(|(posting, number)| carries(event, posting, number))
    {
        return Err(InvariantViolation::PostingDoesNotMatchEvent {
            event: event.id.clone(),
        }
        .into());
    }
    moved_exactly(event, sum(posted, currency)?, expected.moved)?;
    match &event.kind {
        EventKind::Authorization { auth, amount } => {
            hold_placed_by(ledger, event, auth, *amount)?;
            available_not_overdrawn(ledger, event, auth)?;
        }
        EventKind::Settlement { auth, amount } => hold_closed_by(ledger, event, auth, *amount)?,
        EventKind::Reversal { target } => target_nets_to_zero(ledger, event, target, currency)?,
        EventKind::Credit { .. } | EventKind::Debit { .. } | EventKind::InstalmentCredit { .. } => {
        }
    }
    holds_changed_as_expected(ledger, event, before, &expected)
}

/// No account carries two overdraft fees for the same value day.
pub(super) fn after_close(ledger: &Ledger) -> Result<(), ReplayError> {
    for account in &ledger.accounts {
        let mut charged = BTreeSet::new();
        for fee in ledger
            .journal
            .postings_of(&account.id)
            .filter(|posting| posting.kind == PostingKind::OverdraftFee)
        {
            if !charged.insert(fee.value) {
                return Err(InvariantViolation::DuplicateFee {
                    account: account.id.clone(),
                    day: fee.value,
                }
                .into());
            }
        }
    }
    Ok(())
}

fn expectation(
    ledger: &Ledger,
    event: &Event,
    currency: Currency,
) -> Result<Expected, ReplayError> {
    Ok(match &event.kind {
        EventKind::Credit { amount } => Expected::postings(1, *amount),
        EventKind::Debit { amount } => Expected::postings(1, amount.checked_neg()?),
        EventKind::InstalmentCredit { total, instalments } => {
            Expected::postings((1..=instalments.get()).count(), *total)
        }
        EventKind::Authorization { .. } => Expected {
            placed: 1,
            ..Expected::postings(0, Money::zero(currency))
        },
        EventKind::Settlement { amount, .. } => Expected {
            settled: 1,
            ..Expected::postings(1, amount.checked_neg()?)
        },
        EventKind::Reversal { target } => {
            let reversal = PostingKind::Reversal { of: target.clone() };
            let originals: Vec<&Posting> = ledger
                .journal
                .postings_of(&event.account)
                .filter(|posting| {
                    posting.event.as_ref() == Some(target) && posting.kind != reversal
                })
                .collect();
            let net = sum(originals.iter().copied(), currency)?;
            Expected::postings(originals.len(), net.checked_neg()?)
        }
    })
}

fn carries(event: &Event, posting: &Posting, number: u32) -> bool {
    let kind = match &event.kind {
        EventKind::Credit { .. } => PostingKind::Credit,
        EventKind::Debit { .. } => PostingKind::Debit,
        EventKind::Settlement { .. } => PostingKind::Settlement,
        EventKind::InstalmentCredit { instalments, .. } => PostingKind::Instalment {
            number,
            of: instalments.get(),
        },
        EventKind::Reversal { target } => PostingKind::Reversal { of: target.clone() },
        EventKind::Authorization { .. } => return false,
    };
    posting.event.as_ref() == Some(&event.id)
        && posting.account == event.account
        && posting.booked == event.booked
        && posting.value == event.value
        && posting.kind == kind
}

fn sum<'a>(
    postings: impl IntoIterator<Item = &'a Posting>,
    currency: Currency,
) -> Result<Money, ReplayError> {
    Ok(postings
        .into_iter()
        .try_fold(Money::zero(currency), |total, posting| {
            total.checked_add(posting.amount)
        })?)
}

fn moved_exactly(event: &Event, moved: Money, named: Money) -> Result<(), ReplayError> {
    if moved == named {
        return Ok(());
    }
    Err(InvariantViolation::WrongAmountMoved {
        event: event.id.clone(),
        moved,
        named,
    }
    .into())
}

fn holds_changed_as_expected(
    ledger: &Ledger,
    event: &Event,
    before: Recorded,
    expected: &Expected,
) -> Result<(), ReplayError> {
    let now = Recorded::of(ledger);
    if before.holds.checked_add(expected.placed) == Some(now.holds)
        && before.settled.checked_add(expected.settled) == Some(now.settled)
    {
        return Ok(());
    }
    Err(InvariantViolation::WrongHoldChange {
        event: event.id.clone(),
    }
    .into())
}

fn hold_placed_by(
    ledger: &Ledger,
    event: &Event,
    auth: &AuthId,
    amount: Money,
) -> Result<(), ReplayError> {
    let placed_here = ledger.holds.get(auth).is_some_and(|hold| {
        hold.event == event.id
            && hold.account == event.account
            && hold.amount == amount
            && hold.placed == event.booked
            && hold.is_open()
    });
    if placed_here {
        return Ok(());
    }
    Err(InvariantViolation::AuthorizationDidNotPlaceHold {
        event: event.id.clone(),
        auth: auth.clone(),
    }
    .into())
}

fn available_not_overdrawn(
    ledger: &Ledger,
    event: &Event,
    auth: &AuthId,
) -> Result<(), ReplayError> {
    let balance = ledger
        .journal
        .balance(&event.account, AsOf::close_of(event.booked))?;
    let held = ledger
        .holds
        .of(&event.account)
        .filter(|hold| hold.is_open())
        .try_fold(Money::zero(balance.currency()), |total, hold| {
            total.checked_add(hold.amount)
        })?;
    let available = balance.checked_sub(held)?;
    if !available.is_negative() {
        return Ok(());
    }
    Err(InvariantViolation::AuthorizationOverdrewAvailable {
        auth: auth.clone(),
        account: event.account.clone(),
        available,
    }
    .into())
}

fn hold_closed_by(
    ledger: &Ledger,
    event: &Event,
    auth: &AuthId,
    amount: Money,
) -> Result<(), ReplayError> {
    let closed_here = match ledger.holds.get(auth) {
        Some(hold) => {
            let settled_by_event = hold.settlement.as_ref().is_some_and(|settlement| {
                settlement.event == event.id
                    && settlement.amount == amount
                    && settlement.day == event.booked
            });
            let released = hold.released()?;
            hold.account == event.account
                && settled_by_event
                && released.is_some_and(|rest| !rest.is_negative())
        }
        None => false,
    };
    if closed_here {
        return Ok(());
    }
    Err(InvariantViolation::SettlementDidNotCloseHold {
        event: event.id.clone(),
        auth: auth.clone(),
    }
    .into())
}

fn target_nets_to_zero(
    ledger: &Ledger,
    event: &Event,
    target: &EventId,
    currency: Currency,
) -> Result<(), ReplayError> {
    let reversal = PostingKind::Reversal { of: target.clone() };
    let net = sum(
        ledger
            .journal
            .postings_of(&event.account)
            .filter(|posting| posting.event.as_ref() == Some(target) || posting.kind == reversal),
        currency,
    )?;
    if net.minor() == 0 {
        return Ok(());
    }
    Err(InvariantViolation::ReversalLeftResidue {
        target: target.clone(),
        net,
    }
    .into())
}

#[cfg(test)]
mod tests;
