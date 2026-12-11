use std::num::NonZeroU32;

use crate::day::Day;
use crate::ids::{AccountId, AuthId, EventId};
use crate::money::{Currency, Money};
use crate::parse::{ParseError, parse};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub currency: Currency,
    pub opening: Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: EventId,
    pub booked: Day,
    pub value: Day,
    pub account: AccountId,
    pub kind: EventKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    Credit {
        amount: Money,
    },
    Debit {
        amount: Money,
    },
    Authorization {
        auth: AuthId,
        amount: Money,
    },
    Settlement {
        auth: AuthId,
        amount: Money,
    },
    Reversal {
        target: EventId,
    },
    InstalmentCredit {
        total: Money,
        instalments: NonZeroU32,
    },
}

/// Accounts and events exactly as the fixture lists them, events in stream order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    pub accounts: Vec<Account>,
    pub events: Vec<Event>,
}

impl Scenario {
    /// The scenario in `fixtures/scenario.txt`, compiled into the library.
    pub fn fixture() -> Result<Self, ParseError> {
        parse(include_str!("../fixtures/scenario.txt"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str, booked: u8, value: u8, account: &str, kind: EventKind) -> Event {
        Event {
            id: EventId::new(id),
            booked: Day::new(booked).unwrap(),
            value: Day::new(value).unwrap(),
            account: AccountId::new(account),
            kind,
        }
    }

    fn aed(minor: i64) -> Money {
        Money::from_minor(Currency::Aed, minor)
    }

    #[test]
    fn fixture_matches_the_spec() {
        let scenario = Scenario::fixture().unwrap();

        assert_eq!(
            scenario.accounts,
            [
                Account {
                    id: AccountId::new("ACC-001"),
                    currency: Currency::Aed,
                    opening: Money::zero(Currency::Aed),
                },
                Account {
                    id: AccountId::new("ACC-002"),
                    currency: Currency::Bhd,
                    opening: Money::zero(Currency::Bhd),
                },
            ]
        );

        let acc1 = "ACC-001";
        assert_eq!(
            scenario.events,
            [
                event(
                    "E1",
                    1,
                    1,
                    acc1,
                    EventKind::Credit {
                        amount: aed(120_000)
                    }
                ),
                event(
                    "E2",
                    1,
                    1,
                    acc1,
                    EventKind::Debit {
                        amount: aed(95_000)
                    }
                ),
                event(
                    "E3",
                    2,
                    2,
                    acc1,
                    EventKind::Authorization {
                        auth: AuthId::new("Auth-A"),
                        amount: aed(20_000),
                    },
                ),
                event(
                    "E4",
                    3,
                    3,
                    acc1,
                    EventKind::Credit {
                        amount: aed(40_000)
                    }
                ),
                event(
                    "E5",
                    4,
                    4,
                    acc1,
                    EventKind::Settlement {
                        auth: AuthId::new("Auth-A"),
                        amount: aed(18_500),
                    },
                ),
                event(
                    "E6",
                    4,
                    4,
                    acc1,
                    EventKind::Settlement {
                        auth: AuthId::new("Auth-Z"),
                        amount: aed(18_000),
                    },
                ),
                event(
                    "E7",
                    5,
                    2,
                    acc1,
                    EventKind::Debit {
                        amount: aed(62_000)
                    }
                ),
                event(
                    "E8",
                    5,
                    5,
                    acc1,
                    EventKind::Authorization {
                        auth: AuthId::new("Auth-B"),
                        amount: aed(9_000),
                    },
                ),
                event(
                    "E9",
                    6,
                    2,
                    acc1,
                    EventKind::Reversal {
                        target: EventId::new("E7"),
                    },
                ),
                event(
                    "E10",
                    5,
                    5,
                    "ACC-002",
                    EventKind::InstalmentCredit {
                        total: Money::from_minor(Currency::Bhd, 10_000),
                        instalments: NonZeroU32::new(3).unwrap(),
                    },
                ),
            ]
        );
    }
}
