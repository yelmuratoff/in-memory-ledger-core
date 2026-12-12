//! Authorization holds: money set aside on an account until a settlement closes it.

use std::collections::BTreeMap;

use thiserror::Error;

use crate::day::Day;
use crate::ids::{AccountId, AuthId, EventId};
use crate::money::{Money, MoneyError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub auth: AuthId,
    pub event: EventId,
    pub account: AccountId,
    pub amount: Money,
    pub placed: Day,
    pub settlement: Option<HoldSettlement>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldSettlement {
    pub event: EventId,
    pub day: Day,
    pub amount: Money,
}

impl Hold {
    pub const fn is_open(&self) -> bool {
        self.settlement.is_none()
    }

    /// Whether the hold still reduced the available balance when `day` closed.
    pub fn is_active_at_close_of(&self, day: Day) -> bool {
        self.placed <= day
            && self
                .settlement
                .as_ref()
                .is_none_or(|settlement| settlement.day > day)
    }

    /// The part of the hold given back because it settled for less than it held.
    pub fn released(&self) -> Result<Option<Money>, MoneyError> {
        self.settlement
            .as_ref()
            .map(|settlement| self.amount.checked_sub(settlement.amount))
            .transpose()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HoldsError {
    #[error("authorization {0} already holds money")]
    DuplicateAuthorization(AuthId),
    #[error("no hold for authorization {0}")]
    UnknownAuthorization(AuthId),
    #[error("the hold for authorization {0} is already settled")]
    AlreadySettled(AuthId),
}

/// Every hold placed, in the order placed, found by authorization id or by account.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Holds {
    holds: Vec<Hold>,
    by_auth: BTreeMap<AuthId, usize>,
    by_account: BTreeMap<AccountId, Vec<usize>>,
    settled: usize,
}

impl Holds {
    /// Every hold in the order it was placed.
    pub fn all(&self) -> &[Hold] {
        &self.holds
    }

    /// How many holds a settlement has closed.
    pub const fn settled(&self) -> usize {
        self.settled
    }

    pub fn get(&self, auth: &AuthId) -> Option<&Hold> {
        self.by_auth
            .get(auth)
            .and_then(|&position| self.holds.get(position))
    }

    /// The holds on `account` in the order they were placed; none for an account without holds.
    pub fn of(&self, account: &AccountId) -> impl Iterator<Item = &Hold> + Clone {
        self.by_account
            .get(account)
            .into_iter()
            .flatten()
            .filter_map(|&position| self.holds.get(position))
    }

    pub fn place(&mut self, hold: Hold) -> Result<(), HoldsError> {
        if self.by_auth.contains_key(&hold.auth) {
            return Err(HoldsError::DuplicateAuthorization(hold.auth));
        }
        let position = self.holds.len();
        self.by_auth.insert(hold.auth.clone(), position);
        self.by_account
            .entry(hold.account.clone())
            .or_default()
            .push(position);
        self.holds.push(hold);
        Ok(())
    }

    /// Closes the open hold for `auth`. Nothing else about the hold changes.
    pub fn settle(&mut self, auth: &AuthId, settlement: HoldSettlement) -> Result<(), HoldsError> {
        let hold = self
            .by_auth
            .get(auth)
            .and_then(|&position| self.holds.get_mut(position))
            .ok_or_else(|| HoldsError::UnknownAuthorization(auth.clone()))?;
        if !hold.is_open() {
            return Err(HoldsError::AlreadySettled(auth.clone()));
        }
        hold.settlement = Some(settlement);
        self.settled = self.settled.saturating_add(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Currency;

    fn day(number: u8) -> Day {
        Day::new(number).unwrap()
    }

    fn aed(minor: i64) -> Money {
        Money::from_minor(Currency::Aed, minor)
    }

    fn hold(placed: u8, settled: Option<(u8, i64)>) -> Hold {
        Hold {
            auth: AuthId::new("H"),
            event: EventId::new("A"),
            account: AccountId::new("ACC"),
            amount: aed(20_000),
            placed: day(placed),
            settlement: settled.map(|(on, minor)| HoldSettlement {
                event: EventId::new("S"),
                day: day(on),
                amount: aed(minor),
            }),
        }
    }

    #[test]
    fn an_unsettled_hold_is_active_from_the_day_it_is_placed() {
        let open = hold(2, None);
        assert!(open.is_open());
        assert!(!open.is_active_at_close_of(day(1)));
        assert!(open.is_active_at_close_of(day(2)));
        assert!(open.is_active_at_close_of(day(6)));
        assert_eq!(open.released(), Ok(None));
    }

    #[test]
    fn a_settled_hold_stops_being_active_on_the_settlement_day() {
        let settled = hold(2, Some((4, 18_500)));
        assert!(!settled.is_open());
        assert!(settled.is_active_at_close_of(day(3)));
        assert!(!settled.is_active_at_close_of(day(4)));
        assert!(!settled.is_active_at_close_of(day(5)));
    }

    #[test]
    fn a_settlement_for_less_releases_the_rest() {
        assert_eq!(hold(2, Some((4, 18_500))).released(), Ok(Some(aed(1_500))));
        assert_eq!(hold(2, Some((4, 20_000))).released(), Ok(Some(aed(0))));
    }

    fn open_hold(auth: &str, account: &str) -> Hold {
        Hold {
            auth: AuthId::new(auth),
            account: AccountId::new(account),
            ..hold(1, None)
        }
    }

    fn settlement() -> HoldSettlement {
        HoldSettlement {
            event: EventId::new("S"),
            day: day(3),
            amount: aed(15_000),
        }
    }

    #[test]
    fn holds_are_found_by_authorization_and_listed_per_account_in_placing_order() {
        let mut holds = Holds::default();
        holds.place(open_hold("H1", "A")).unwrap();
        holds.place(open_hold("H2", "B")).unwrap();
        holds.place(open_hold("H3", "A")).unwrap();

        let auths = |account: &str| -> Vec<String> {
            holds
                .of(&AccountId::new(account))
                .map(|hold| hold.auth.to_string())
                .collect()
        };
        assert_eq!(auths("A"), ["H1", "H3"]);
        assert_eq!(auths("B"), ["H2"]);
        assert!(auths("C").is_empty());
        assert_eq!(holds.get(&AuthId::new("H2")), Some(&open_hold("H2", "B")));
        assert_eq!(holds.get(&AuthId::new("H4")), None);
        let all: Vec<String> = holds.all().iter().map(|h| h.auth.to_string()).collect();
        assert_eq!(all, ["H1", "H2", "H3"]);
    }

    #[test]
    fn a_second_hold_with_the_same_authorization_is_refused_and_changes_nothing() {
        let mut holds = Holds::default();
        holds.place(open_hold("H1", "A")).unwrap();
        let before = holds.clone();

        let refused = holds.place(open_hold("H1", "B"));

        assert_eq!(
            refused,
            Err(HoldsError::DuplicateAuthorization(AuthId::new("H1")))
        );
        assert_eq!(holds, before);
    }

    #[test]
    fn settling_closes_the_hold_once_and_only_for_a_known_authorization() {
        let mut holds = Holds::default();
        holds.place(open_hold("H1", "A")).unwrap();
        holds.place(open_hold("H2", "A")).unwrap();
        assert_eq!(holds.settled(), 0);

        holds.settle(&AuthId::new("H1"), settlement()).unwrap();

        let settled = holds.get(&AuthId::new("H1")).unwrap();
        assert_eq!(settled.settlement, Some(settlement()));
        assert_eq!(holds.settled(), 1);
        assert_eq!(
            holds.settle(&AuthId::new("H1"), settlement()),
            Err(HoldsError::AlreadySettled(AuthId::new("H1")))
        );
        assert_eq!(
            holds.settle(&AuthId::new("H9"), settlement()),
            Err(HoldsError::UnknownAuthorization(AuthId::new("H9")))
        );
        assert_eq!(holds.settled(), 1);
    }
}
