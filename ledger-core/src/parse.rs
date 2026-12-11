use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::str::SplitWhitespace;

use thiserror::Error;

use crate::day::Day;
use crate::ids::{AccountId, AuthId, EventId};
use crate::money::{Currency, Money, MoneyError};
use crate::scenario::{Account, Event, EventKind, Scenario};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("line {line}: {kind}")]
pub struct ParseError {
    pub line: usize,
    pub kind: ParseErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseErrorKind {
    #[error("unknown record type {0:?}")]
    UnknownRecord(String),
    #[error("unknown event kind {0:?}")]
    UnknownEventKind(String),
    #[error("missing {0}")]
    Missing(&'static str),
    #[error("unexpected field {0:?}")]
    Unexpected(String),
    #[error("unknown currency {0:?}")]
    UnknownCurrency(String),
    #[error("{0:?} is not a day from Day 1 to Day 6")]
    BadDay(String),
    #[error("{0:?} is not a positive instalment count")]
    BadInstalments(String),
    #[error("event amount must be positive, got {0}")]
    NonPositiveAmount(Money),
    #[error(transparent)]
    Money(#[from] MoneyError),
    #[error("account {0} is listed twice")]
    DuplicateAccount(AccountId),
    #[error("event {0} is listed twice")]
    DuplicateEvent(EventId),
}

/// Parses the scenario format documented at the top of `fixtures/scenario.txt`.
pub fn parse(text: &str) -> Result<Scenario, ParseError> {
    let mut accounts = Vec::new();
    let mut events = Vec::new();
    let mut account_ids = BTreeSet::new();
    let mut event_ids = BTreeSet::new();

    for (line, raw) in (1..).zip(text.lines()) {
        let content = raw.split_once('#').map_or(raw, |(before, _)| before);
        let mut fields = Fields(content.split_whitespace());
        let Some(record) = fields.0.next() else {
            continue;
        };
        let at_line = |kind| ParseError { line, kind };
        match record {
            "ACCOUNT" => {
                let account = parse_account(fields).map_err(at_line)?;
                if !account_ids.insert(account.id.clone()) {
                    return Err(at_line(ParseErrorKind::DuplicateAccount(account.id)));
                }
                accounts.push(account);
            }
            "EVENT" => {
                let event = parse_event(fields).map_err(at_line)?;
                if !event_ids.insert(event.id.clone()) {
                    return Err(at_line(ParseErrorKind::DuplicateEvent(event.id)));
                }
                events.push(event);
            }
            other => return Err(at_line(ParseErrorKind::UnknownRecord(other.to_owned()))),
        }
    }

    Ok(Scenario { accounts, events })
}

fn parse_account(mut fields: Fields<'_>) -> Result<Account, ParseErrorKind> {
    let id = AccountId::new(fields.next("account id")?);
    let currency = parse_currency(fields.next("currency")?)?;
    let opening = Money::parse(currency, fields.next("opening balance")?)?;
    fields.finish()?;
    Ok(Account {
        id,
        currency,
        opening,
    })
}

fn parse_event(mut fields: Fields<'_>) -> Result<Event, ParseErrorKind> {
    let id = EventId::new(fields.next("event id")?);
    let booked = parse_day(fields.next("booked day")?)?;
    let value = parse_day(fields.next("value day")?)?;
    let account = AccountId::new(fields.next("account id")?);
    let kind = match fields.next("event kind")? {
        "CREDIT" => {
            let amount = parse_amount(&mut fields)?;
            match fields.optional() {
                None => EventKind::Credit { amount },
                Some("INSTALMENTS") => EventKind::InstalmentCredit {
                    total: amount,
                    instalments: parse_instalments(fields.next("instalment count")?)?,
                },
                Some(other) => return Err(ParseErrorKind::Unexpected(other.to_owned())),
            }
        }
        "DEBIT" => EventKind::Debit {
            amount: parse_amount(&mut fields)?,
        },
        "AUTHORIZATION" => EventKind::Authorization {
            auth: AuthId::new(fields.next("authorization id")?),
            amount: parse_amount(&mut fields)?,
        },
        "SETTLEMENT" => EventKind::Settlement {
            auth: AuthId::new(fields.next("authorization id")?),
            amount: parse_amount(&mut fields)?,
        },
        "REVERSAL" => EventKind::Reversal {
            target: EventId::new(fields.next("reversed event id")?),
        },
        other => return Err(ParseErrorKind::UnknownEventKind(other.to_owned())),
    };
    fields.finish()?;
    Ok(Event {
        id,
        booked,
        value,
        account,
        kind,
    })
}

fn parse_amount(fields: &mut Fields<'_>) -> Result<Money, ParseErrorKind> {
    let currency = parse_currency(fields.next("currency")?)?;
    let amount = Money::parse(currency, fields.next("amount")?)?;
    if amount.minor() > 0 {
        Ok(amount)
    } else {
        Err(ParseErrorKind::NonPositiveAmount(amount))
    }
}

fn parse_currency(code: &str) -> Result<Currency, ParseErrorKind> {
    Currency::from_code(code).ok_or_else(|| ParseErrorKind::UnknownCurrency(code.to_owned()))
}

fn parse_day(text: &str) -> Result<Day, ParseErrorKind> {
    text.parse::<u8>()
        .ok()
        .and_then(Day::new)
        .ok_or_else(|| ParseErrorKind::BadDay(text.to_owned()))
}

fn parse_instalments(text: &str) -> Result<NonZeroU32, ParseErrorKind> {
    text.parse::<NonZeroU32>()
        .map_err(|_| ParseErrorKind::BadInstalments(text.to_owned()))
}

struct Fields<'a>(SplitWhitespace<'a>);

impl<'a> Fields<'a> {
    fn next(&mut self, what: &'static str) -> Result<&'a str, ParseErrorKind> {
        self.0.next().ok_or(ParseErrorKind::Missing(what))
    }

    fn optional(&mut self) -> Option<&'a str> {
        self.0.next()
    }

    fn finish(mut self) -> Result<(), ParseErrorKind> {
        match self.0.next() {
            Some(extra) => Err(ParseErrorKind::Unexpected(extra.to_owned())),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: &str = "ACCOUNT ACC-001 AED 0.00\n";

    fn error_of(text: &str) -> ParseError {
        parse(text).unwrap_err()
    }

    #[test]
    fn skips_blank_lines_and_comments() {
        let scenario =
            parse("# header\n\n   \nACCOUNT ACC-001 AED 0.00 # trailing note\n").unwrap();
        assert_eq!(scenario.accounts.len(), 1);
        assert!(scenario.events.is_empty());
    }

    #[test]
    fn keeps_events_in_file_order_not_booked_order() {
        let scenario = parse(
            "EVENT E2 6 6 ACC-001 DEBIT AED 1.00\n\
             EVENT E1 1 1 ACC-001 CREDIT AED 1.00\n",
        )
        .unwrap();
        let ids: Vec<&str> = scenario.events.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["E2", "E1"]);
    }

    #[test]
    fn reports_the_line_of_the_bad_record() {
        let error = error_of(&format!(
            "{ACCOUNT}\nEVENT E1 1 1 ACC-001 REFUND AED 1.00\n"
        ));
        assert_eq!(
            error,
            ParseError {
                line: 3,
                kind: ParseErrorKind::UnknownEventKind("REFUND".to_owned()),
            }
        );
    }

    #[test]
    fn rejects_malformed_records() {
        let cases = [
            (
                "TRANSFER X",
                ParseErrorKind::UnknownRecord("TRANSFER".to_owned()),
            ),
            (
                "ACCOUNT ACC-001 AED",
                ParseErrorKind::Missing("opening balance"),
            ),
            (
                "ACCOUNT ACC-001 USD 0.00",
                ParseErrorKind::UnknownCurrency("USD".to_owned()),
            ),
            (
                "ACCOUNT ACC-001 AED 0.00 extra",
                ParseErrorKind::Unexpected("extra".to_owned()),
            ),
            (
                "EVENT E1 0 1 ACC-001 CREDIT AED 1.00",
                ParseErrorKind::BadDay("0".to_owned()),
            ),
            (
                "EVENT E1 1 7 ACC-001 CREDIT AED 1.00",
                ParseErrorKind::BadDay("7".to_owned()),
            ),
            (
                "EVENT E1 x 1 ACC-001 CREDIT AED 1.00",
                ParseErrorKind::BadDay("x".to_owned()),
            ),
            (
                "EVENT E1 1 1 ACC-001 DEBIT AED",
                ParseErrorKind::Missing("amount"),
            ),
            (
                "EVENT E1 1 1 ACC-001 REVERSAL",
                ParseErrorKind::Missing("reversed event id"),
            ),
            (
                "EVENT E1 1 1 ACC-001 DEBIT AED 1.00 2.00",
                ParseErrorKind::Unexpected("2.00".to_owned()),
            ),
            (
                "EVENT E1 1 1 ACC-001 CREDIT AED 1.00 SPLIT 3",
                ParseErrorKind::Unexpected("SPLIT".to_owned()),
            ),
            (
                "EVENT E1 1 1 ACC-001 CREDIT AED 1.00 INSTALMENTS",
                ParseErrorKind::Missing("instalment count"),
            ),
            (
                "EVENT E1 1 1 ACC-001 CREDIT AED 1.00 INSTALMENTS 0",
                ParseErrorKind::BadInstalments("0".to_owned()),
            ),
            (
                "EVENT E1 1 1 ACC-001 CREDIT AED 1.00 INSTALMENTS 3 4",
                ParseErrorKind::Unexpected("4".to_owned()),
            ),
            (
                "EVENT E1 1 1 ACC-001 CREDIT AED 0.00",
                ParseErrorKind::NonPositiveAmount(Money::zero(Currency::Aed)),
            ),
            (
                "EVENT E1 1 1 ACC-001 DEBIT AED -5.00",
                ParseErrorKind::NonPositiveAmount(Money::from_minor(Currency::Aed, -500)),
            ),
            (
                "EVENT E1 1 1 ACC-001 DEBIT BHD 1.00",
                ParseErrorKind::Money(MoneyError::WrongPrecision {
                    text: "1.00".to_owned(),
                    currency: Currency::Bhd,
                }),
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(
                error_of(line),
                ParseError {
                    line: 1,
                    kind: expected
                },
                "{line}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_ids() {
        assert_eq!(
            error_of(&format!("{ACCOUNT}{ACCOUNT}")).kind,
            ParseErrorKind::DuplicateAccount(AccountId::new("ACC-001"))
        );
        let twice = "EVENT E1 1 1 ACC-001 CREDIT AED 1.00\n";
        assert_eq!(
            error_of(&format!("{twice}{twice}")),
            ParseError {
                line: 2,
                kind: ParseErrorKind::DuplicateEvent(EventId::new("E1")),
            }
        );
    }
}
