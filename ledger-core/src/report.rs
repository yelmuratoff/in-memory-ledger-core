//! Renders the replayed ledger as the daily text report.

use std::collections::BTreeMap;
use std::fmt::{self, Write};

use thiserror::Error;

use crate::day::Day;
use crate::holds::Hold;
use crate::ids::AccountId;
use crate::journal::{AsOf, JournalError, Posting, PostingKind};
use crate::money::{Money, MoneyError};
use crate::replay::{Accrual, Ledger, ReplayError};
use crate::scenario::{Account, EventKind};

#[derive(Debug, Error)]
pub enum ReportError {
    #[error(transparent)]
    Replay(#[from] ReplayError),
    #[error(transparent)]
    Journal(#[from] JournalError),
    #[error(transparent)]
    Money(#[from] MoneyError),
    #[error("could not format the report")]
    Format(#[from] fmt::Error),
}

pub fn render(ledger: &Ledger) -> Result<String, ReportError> {
    let mut out = String::new();
    for day in Day::window() {
        writeln!(out, "{day}")?;
        for account in &ledger.accounts {
            render_account_day(&mut out, ledger, account, day)?;
        }
        render_errors(&mut out, ledger, day)?;
        writeln!(out)?;
    }
    render_interest(&mut out, ledger)?;
    render_fees_to_review(&mut out, ledger)?;
    Ok(out)
}

fn render_account_day(
    out: &mut String,
    ledger: &Ledger,
    account: &Account,
    day: Day,
) -> Result<(), ReportError> {
    let journal = &ledger.journal;
    let at_close = journal.balance(&account.id, AsOf::close_of(day))?;
    let at_end = journal.balance(
        &account.id,
        AsOf {
            value_through: day,
            booked_through: Day::LAST,
        },
    )?;
    let held = ledger
        .holds
        .of(&account.id)
        .filter(|hold| hold.is_active_at_close_of(day))
        .try_fold(Money::zero(account.currency), |total, hold| {
            total.checked_add(hold.amount)
        })?;

    writeln!(out, "  {} ({})", account.id, account.currency)?;
    writeln!(out, "    closing ledger balance: {at_close}")?;
    if at_end == at_close {
        writeln!(out, "    as known at end: {at_end}")?;
    } else {
        writeln!(
            out,
            "    as known at end: {at_end} (restated by later entries)"
        )?;
    }
    writeln!(
        out,
        "    available at close: {}",
        at_close.checked_sub(held)?
    )?;

    let booked_today = journal
        .postings_of(&account.id)
        .filter(|posting| posting.booked == day);
    let entries = booked_today
        .clone()
        .filter(|posting| posting.kind != PostingKind::OverdraftFee)
        .map(describe_entry)
        .collect::<Result<Vec<_>, _>>()?;
    write_list(out, "entries booked", &entries)?;

    let fees = booked_today
        .filter(|posting| posting.kind == PostingKind::OverdraftFee)
        .map(|fee| Ok(format!("{} for {}", fee.amount.checked_neg()?, fee.value)))
        .collect::<Result<Vec<_>, MoneyError>>()?;
    write_list(out, "fees assessed", &fees)?;

    let mut authorizations = ledger
        .holds
        .of(&account.id)
        .filter(|hold| hold.placed <= day)
        .map(|hold| describe_hold(hold, day))
        .collect::<Result<Vec<_>, _>>()?;
    authorizations.extend(
        ledger
            .rejections
            .iter()
            .filter(|rejection| rejection.account == account.id && rejection.booked <= day)
            .filter_map(|rejection| match &rejection.kind {
                EventKind::Authorization { auth, amount } => {
                    Some(format!("{auth} {amount} declined on {}", rejection.booked))
                }
                EventKind::Credit { .. }
                | EventKind::Debit { .. }
                | EventKind::Settlement { .. }
                | EventKind::Reversal { .. }
                | EventKind::InstalmentCredit { .. } => None,
            }),
    );
    write_list(out, "authorizations", &authorizations)?;
    Ok(())
}

fn render_errors(out: &mut String, ledger: &Ledger, day: Day) -> Result<(), ReportError> {
    let rejected = ledger
        .rejections
        .iter()
        .filter(|rejection| rejection.booked == day)
        .map(|rejection| format!("{} rejected: {}", rejection.event, rejection.reason));
    let unchargeable = ledger
        .missing_fees
        .iter()
        .filter(|missing| missing.found_at_close_of == day)
        .map(|missing| {
            format!(
                "{}: {} closed negative, no overdraft fee is defined for {}",
                missing.account, missing.day, missing.currency
            )
        });
    let errors: Vec<String> = rejected.chain(unchargeable).collect();
    writeln!(
        out,
        "  errors:{}",
        if errors.is_empty() { " none" } else { "" }
    )?;
    for error in errors {
        writeln!(out, "    {error}")?;
    }
    Ok(())
}

fn render_interest(out: &mut String, ledger: &Ledger) -> Result<(), ReportError> {
    let mut accruals_by_account: BTreeMap<&AccountId, Vec<&Accrual>> = BTreeMap::new();
    for accrual in &ledger.accruals {
        accruals_by_account
            .entry(&accrual.account)
            .or_default()
            .push(accrual);
    }
    writeln!(out, "Interest, 0.04% a day on each day's final balance")?;
    for account in &ledger.accounts {
        writeln!(out, "  {} ({})", account.id, account.currency)?;
        for accrual in accruals_by_account.get(&account.id).into_iter().flatten() {
            writeln!(
                out,
                "    {}: {} on {}",
                accrual.day, accrual.amount, accrual.balance
            )?;
        }
        let capitalized = ledger
            .journal
            .postings_of(&account.id)
            .find(|posting| posting.kind == PostingKind::InterestCapitalization);
        match capitalized {
            Some(posting) => writeln!(
                out,
                "    capitalized on {}: {}",
                posting.value, posting.amount
            )?,
            None => writeln!(out, "    capitalized: nothing")?,
        }
    }
    writeln!(out)?;
    Ok(())
}

fn render_fees_to_review(out: &mut String, ledger: &Ledger) -> Result<(), ReportError> {
    let fees = ledger
        .fees_to_review()?
        .into_iter()
        .map(|fee| {
            Ok(format!(
                "{} fee {} for {}, booked {}",
                fee.account,
                fee.amount.checked_neg()?,
                fee.value,
                fee.booked
            ))
        })
        .collect::<Result<Vec<_>, MoneyError>>()?;
    writeln!(
        out,
        "Fees to review for refund, their day is no longer negative without them:{}",
        if fees.is_empty() { " none" } else { "" }
    )?;
    for fee in fees {
        writeln!(out, "  {fee}")?;
    }
    Ok(())
}

fn write_list(out: &mut String, label: &str, items: &[String]) -> fmt::Result {
    if items.is_empty() {
        return writeln!(out, "    {label}: none");
    }
    writeln!(out, "    {label}:")?;
    for item in items {
        writeln!(out, "      {item}")?;
    }
    Ok(())
}

fn describe_entry(posting: &Posting) -> Result<String, fmt::Error> {
    let mut text = String::new();
    if let Some(event) = &posting.event {
        write!(text, "{event} ")?;
    }
    match &posting.kind {
        PostingKind::Credit => text.push_str("credit"),
        PostingKind::Debit => text.push_str("debit"),
        PostingKind::Settlement => text.push_str("settlement"),
        PostingKind::Instalment { number, of } => write!(text, "instalment {number}/{of}")?,
        PostingKind::Reversal { of } => write!(text, "reversal of {of}")?,
        PostingKind::OverdraftFee => text.push_str("overdraft fee"),
        PostingKind::InterestCapitalization => text.push_str("interest capitalization"),
    }
    write!(text, " {}, value {}", posting.amount, posting.value)?;
    Ok(text)
}

fn describe_hold(hold: &Hold, day: Day) -> Result<String, MoneyError> {
    match &hold.settlement {
        Some(settlement) if settlement.day <= day => {
            let released = hold.amount.checked_sub(settlement.amount)?;
            Ok(format!(
                "{} settled {} on {}, {released} of the {} hold released",
                hold.auth, settlement.amount, settlement.day, hold.amount
            ))
        }
        Some(_) | None => Ok(format!(
            "{} {} held since {}",
            hold.auth, hold.amount, hold.placed
        )),
    }
}

#[cfg(test)]
mod tests;
