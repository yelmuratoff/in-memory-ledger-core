//! Times replay and render on a generated stream.
//!
//! `cargo run --release --example scale -- <accounts|history> <factor>`
//!
//! The base stream has 100 accounts with 10 events each over the six days. `accounts` multiplies
//! the number of accounts and `history` multiplies the events per account, so both axes reach the
//! same total number of events. The stream is deterministic and sorted by booked day. Each
//! ten-event cycle has a back-dated debit of AED 1,900.00 and a credit of the same amount, and ends
//! AED 630.00 up before fees, so every authorization fits. A fee is charged at most once per
//! account and day, so on the history axis an account never has more than six fees however long
//! its history.

use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::time::Instant;

use ledger_core::day::Day;
use ledger_core::ids::{AccountId, AuthId, EventId};
use ledger_core::journal::PostingKind;
use ledger_core::money::{Currency, Money};
use ledger_core::replay::replay;
use ledger_core::report::render;
use ledger_core::scenario::{Account, Event, EventKind, Scenario};

const BASE_ACCOUNTS: usize = 100;
const BASE_EVENTS_PER_ACCOUNT: usize = 10;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let usage = "usage: scale <accounts|history> <factor>";
    let axis = args.next().ok_or(usage)?;
    let factor: usize = args.next().ok_or(usage)?.parse()?;
    let (accounts, per_account) = match axis.as_str() {
        "accounts" => (multiply(BASE_ACCOUNTS, factor)?, BASE_EVENTS_PER_ACCOUNT),
        "history" => (BASE_ACCOUNTS, multiply(BASE_EVENTS_PER_ACCOUNT, factor)?),
        _ => return Err(usage.into()),
    };
    let scenario = generate(accounts, per_account)?;

    let started = Instant::now();
    let ledger = replay(&scenario)?;
    let replayed = started.elapsed();
    let started = Instant::now();
    let report = render(&ledger)?;
    let rendered = started.elapsed();

    writeln!(
        io::stdout().lock(),
        "axis={axis} factor={factor} accounts={accounts} events={} postings={} fees={} holds={} rejections={} replay_ms={} render_ms={} report_bytes={}",
        scenario.events.len(),
        ledger.journal.postings().len(),
        ledger
            .journal
            .postings()
            .iter()
            .filter(|posting| posting.kind == PostingKind::OverdraftFee)
            .count(),
        ledger.holds.all().len(),
        ledger.rejections.len(),
        replayed.as_millis(),
        rendered.as_millis(),
        report.len(),
    )?;
    Ok(())
}

fn multiply(base: usize, factor: usize) -> Result<usize, &'static str> {
    base.checked_mul(factor).ok_or("factor too large")
}

fn generate(accounts: usize, per_account: usize) -> Result<Scenario, Box<dyn Error>> {
    let mut scenario = Scenario {
        accounts: Vec::with_capacity(accounts),
        events: Vec::new(),
    };
    for account in 0..accounts {
        let id = AccountId::new(&format!("ACC-{account}"));
        scenario.accounts.push(Account {
            id: id.clone(),
            currency: Currency::Aed,
            opening: aed(50_000),
        });
        for index in 0..per_account {
            scenario
                .events
                .push(event(&id, account, index, per_account)?);
        }
    }
    scenario.events.sort_by_key(|event| event.booked);
    Ok(scenario)
}

/// The `index`-th event of an account, on a day that spreads the account's events evenly over the window.
fn event(
    account_id: &AccountId,
    account: usize,
    index: usize,
    per_account: usize,
) -> Result<Event, Box<dyn Error>> {
    let days = usize::from(Day::LAST.number());
    let offset = index
        .checked_mul(days)
        .and_then(|scaled| scaled.checked_div(per_account))
        .ok_or("bad event index")?;
    let booked = Day::new(u8::try_from(offset)?.checked_add(1).ok_or("bad day")?)
        .ok_or("day outside the window")?;
    let back_dated = booked
        .number()
        .checked_sub(2)
        .and_then(Day::new)
        .unwrap_or(Day::FIRST);
    let id = |at: usize| EventId::new(&format!("E{account}-{at}"));
    let auth = |at: usize| AuthId::new(&format!("AUTH-{account}-{at}"));
    let previous = index.checked_sub(1).ok_or("pattern needs an earlier event");
    let (value, kind) = match index.checked_rem(10).ok_or("bad index")? {
        0 => (
            booked,
            EventKind::Credit {
                amount: aed(100_000),
            },
        ),
        1 => (
            booked,
            EventKind::Debit {
                amount: aed(30_000),
            },
        ),
        2 => (
            booked,
            EventKind::Authorization {
                auth: auth(index),
                amount: aed(5_000),
            },
        ),
        3 => (
            booked,
            EventKind::Settlement {
                auth: auth(previous?),
                amount: aed(4_000),
            },
        ),
        4 => (booked, EventKind::Credit { amount: aed(2_000) }),
        5 => (
            back_dated,
            EventKind::Debit {
                amount: aed(190_000),
            },
        ),
        6 => (booked, EventKind::Debit { amount: aed(1_000) }),
        7 => (
            booked,
            EventKind::Reversal {
                target: id(previous?),
            },
        ),
        8 => (
            booked,
            EventKind::Credit {
                amount: aed(190_000),
            },
        ),
        _ => (booked, EventKind::Debit { amount: aed(5_000) }),
    };
    Ok(Event {
        id: id(index),
        booked,
        value,
        account: account_id.clone(),
        kind,
    })
}

fn aed(minor: i64) -> Money {
    Money::from_minor(Currency::Aed, minor)
}
