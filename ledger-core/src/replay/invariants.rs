//! What must hold after every event and every close, whatever the policy readings say. A violation
//! means the engine is wrong, so the replay stops rather than report on a broken ledger.

use std::collections::BTreeSet;

use thiserror::Error;

use crate::day::Day;
use crate::ids::{AccountId, AuthId, EventId};
use crate::journal::{AsOf, JournalError, PostingKind};
use crate::money::{Currency, Money};
use crate::scenario::{Event, EventKind};

use super::{Ledger, ReplayError};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvariantViolation {
    #[error("rejected event {event} recorded a posting or a hold")]
    RejectedEventRecordedSomething { event: EventId },
    #[error("a posting for event {event} does not carry its id, account and days")]
    PostingDoesNotMatchEvent { event: EventId },
    #[error("event {event} moved {moved}, it names {named}")]
    WrongAmountMoved {
        event: EventId,
        moved: Money,
        named: Money,
    },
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
}

impl Recorded {
    pub(super) fn of(ledger: &Ledger) -> Self {
        Self {
            postings: ledger.journal.postings().len(),
            holds: ledger.holds.all().len(),
        }
    }
}

/// A rejected event recorded no posting and placed no hold.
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

/// An accepted event posted, on its own account and days, exactly the money it names.
pub(super) fn after_acceptance(
    ledger: &Ledger,
    event: &Event,
    before: Recorded,
) -> Result<(), ReplayError> {
    let posted = ledger
        .journal
        .postings()
        .get(before.postings..)
        .unwrap_or_default();
    let carries_the_event = posted.iter().all(|posting| {
        posting.event.as_ref() == Some(&event.id)
            && posting.account == event.account
            && posting.booked == event.booked
            && posting.value == event.value
    });
    if !carries_the_event {
        return Err(InvariantViolation::PostingDoesNotMatchEvent {
            event: event.id.clone(),
        }
        .into());
    }
    let currency = ledger
        .journal
        .currency(&event.account)
        .ok_or_else(|| JournalError::UnknownAccount(event.account.clone()))?;
    let moved = posted
        .iter()
        .try_fold(Money::zero(currency), |total, posting| {
            total.checked_add(posting.amount)
        })?;
    match &event.kind {
        EventKind::Credit { amount } => moved_exactly(event, moved, *amount),
        EventKind::Debit { amount } => moved_exactly(event, moved, amount.checked_neg()?),
        EventKind::InstalmentCredit { total, .. } => moved_exactly(event, moved, *total),
        EventKind::Authorization { auth, .. } => {
            moved_exactly(event, moved, Money::zero(currency))?;
            available_not_overdrawn(ledger, event, auth)
        }
        EventKind::Settlement { auth, amount } => {
            moved_exactly(event, moved, amount.checked_neg()?)?;
            hold_closed_by(ledger, event, auth, *amount)
        }
        EventKind::Reversal { target } => target_nets_to_zero(ledger, event, target, currency),
    }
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
                settlement.event == event.id && settlement.amount == amount
            });
            let released = hold.released()?;
            settled_by_event && released.is_some_and(|rest| !rest.is_negative())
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
    let net = ledger
        .journal
        .postings_of(&event.account)
        .filter(|posting| posting.event.as_ref() == Some(target) || posting.kind == reversal)
        .try_fold(Money::zero(currency), |total, posting| {
            total.checked_add(posting.amount)
        })?;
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
