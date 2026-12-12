//! Authorization holds: money set aside on an account until a settlement closes it.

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
}
