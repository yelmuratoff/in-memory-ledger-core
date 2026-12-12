//! The bank's rules as numbers: the overdraft fee, the daily interest rate, and how an amount is split.

use std::cmp::Ordering;
use std::num::NonZeroU32;

use crate::money::{Currency, Money, MoneyError};

/// 0.04% per day, as the fraction 4 / 10 000.
const DAILY_RATE_NUMERATOR: i128 = 4;
const DAILY_RATE_DENOMINATOR: i128 = 10_000;

/// The fee for a day that closes below zero. It is set in AED only.
pub const fn overdraft_fee(currency: Currency) -> Option<Money> {
    match currency {
        Currency::Aed => Some(Money::from_minor(Currency::Aed, 2_500)),
        Currency::Bhd => None,
    }
}

/// One day's interest on a closing balance, rounded half-even to the currency's minor unit.
/// A balance at or below zero earns nothing.
pub fn daily_accrual(balance: Money) -> Result<Money, MoneyError> {
    if balance.minor() <= 0 {
        return Ok(Money::zero(balance.currency()));
    }
    let exact = i128::from(balance.minor())
        .checked_mul(DAILY_RATE_NUMERATOR)
        .ok_or(MoneyError::Overflow)?;
    let rounded = divide_half_even(exact, DAILY_RATE_DENOMINATOR).ok_or(MoneyError::Overflow)?;
    let minor = i64::try_from(rounded).map_err(|_| MoneyError::Overflow)?;
    Ok(Money::from_minor(balance.currency(), minor))
}

/// Splits `total` into `parts` amounts that sum to `total` and differ by at most one minor unit.
/// The minor units left over after an even split go one each to the first parts.
pub fn allocate(total: Money, parts: NonZeroU32) -> Result<Vec<Money>, MoneyError> {
    let count = i64::from(parts.get());
    let base = total
        .minor()
        .checked_div_euclid(count)
        .ok_or(MoneyError::Overflow)?;
    let extra = total
        .minor()
        .checked_rem_euclid(count)
        .ok_or(MoneyError::Overflow)?;
    (0..count)
        .map(|index| {
            let minor = if index < extra {
                base.checked_add(1).ok_or(MoneyError::Overflow)?
            } else {
                base
            };
            Ok(Money::from_minor(total.currency(), minor))
        })
        .collect()
}

/// `numerator / denominator` rounded to the nearest integer, ties to even. `denominator` must be positive.
fn divide_half_even(numerator: i128, denominator: i128) -> Option<i128> {
    let quotient = numerator.checked_div_euclid(denominator)?;
    let remainder = numerator.checked_rem_euclid(denominator)?;
    let round_up = match remainder.checked_mul(2)?.cmp(&denominator) {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => quotient.checked_rem_euclid(2)? == 1,
    };
    if round_up {
        quotient.checked_add(1)
    } else {
        Some(quotient)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn aed(minor: i64) -> Money {
        Money::from_minor(Currency::Aed, minor)
    }

    fn parts(count: u32) -> NonZeroU32 {
        NonZeroU32::new(count).unwrap()
    }

    #[test]
    fn overdraft_fee_is_set_in_aed_only() {
        assert_eq!(overdraft_fee(Currency::Aed), Some(aed(2_500)));
        assert_eq!(overdraft_fee(Currency::Bhd), None);
    }

    #[test]
    fn accrual_is_four_hundredths_of_a_percent() {
        assert_eq!(daily_accrual(aed(10_000)), Ok(aed(4)));
        assert_eq!(daily_accrual(aed(1_000_000)), Ok(aed(400)));
        assert_eq!(
            daily_accrual(Money::from_minor(Currency::Bhd, 10_000)),
            Ok(Money::from_minor(Currency::Bhd, 4))
        );
    }

    #[test]
    fn accrual_rounds_to_the_nearest_minor_unit() {
        // AED 30.00 earns 1.2 fils, AED 32.49 earns 1.2996, AED 37.51 earns 1.5004.
        assert_eq!(daily_accrual(aed(3_000)), Ok(aed(1)));
        assert_eq!(daily_accrual(aed(3_249)), Ok(aed(1)));
        assert_eq!(daily_accrual(aed(3_751)), Ok(aed(2)));
    }

    #[test]
    fn accrual_rounds_exact_halves_to_even() {
        // AED 12.50, 37.50 and 62.50 earn exactly 0.5, 1.5 and 2.5 fils.
        assert_eq!(daily_accrual(aed(1_250)), Ok(aed(0)));
        assert_eq!(daily_accrual(aed(3_750)), Ok(aed(2)));
        assert_eq!(daily_accrual(aed(6_250)), Ok(aed(2)));
    }

    #[test]
    fn balances_at_or_below_zero_earn_nothing() {
        assert_eq!(daily_accrual(aed(0)), Ok(aed(0)));
        assert_eq!(daily_accrual(aed(-37_000)), Ok(aed(0)));
        assert_eq!(daily_accrual(aed(i64::MIN)), Ok(aed(0)));
    }

    #[test]
    fn accrual_handles_the_largest_balance() {
        assert_eq!(daily_accrual(aed(i64::MAX)), Ok(aed(3_689_348_814_741_910)));
    }

    #[test]
    fn splits_bhd_ten_into_three_with_the_extra_fils_first() {
        let bhd = |minor| Money::from_minor(Currency::Bhd, minor);
        assert_eq!(
            allocate(bhd(10_000), parts(3)),
            Ok(vec![bhd(3_334), bhd(3_333), bhd(3_333)])
        );
    }

    #[test]
    fn splits_evenly_when_there_is_no_remainder() {
        assert_eq!(allocate(aed(900), parts(3)), Ok(vec![aed(300); 3]));
        assert_eq!(allocate(aed(900), parts(1)), Ok(vec![aed(900)]));
    }

    #[test]
    fn splits_an_amount_smaller_than_the_number_of_parts() {
        assert_eq!(allocate(aed(2), parts(3)), Ok(vec![aed(1), aed(1), aed(0)]));
    }

    proptest! {
        #[test]
        fn allocated_parts_always_sum_to_the_total(minor in any::<i64>(), count in 1_u32..=500) {
            let split = allocate(aed(minor), parts(count)).unwrap();
            let sum: i128 = split.iter().map(|part| i128::from(part.minor())).sum();
            prop_assert_eq!(sum, i128::from(minor));
            prop_assert_eq!(split.len(), usize::try_from(count).unwrap());
            let largest = split.iter().map(|part| part.minor()).max().unwrap();
            let smallest = split.iter().map(|part| part.minor()).min().unwrap();
            prop_assert!(largest.abs_diff(smallest) <= 1);
            prop_assert!(split.windows(2).all(|pair| pair[0].minor() >= pair[1].minor()));
            prop_assert!(split.iter().all(|part| part.currency() == Currency::Aed));
        }

        #[test]
        fn accrual_is_within_half_a_minor_unit_of_the_exact_amount(minor in 1_i64..) {
            let accrual = daily_accrual(aed(minor)).unwrap();
            let rounded = i128::from(accrual.minor()).checked_mul(DAILY_RATE_DENOMINATOR).unwrap();
            let exact = i128::from(minor).checked_mul(DAILY_RATE_NUMERATOR).unwrap();
            let twice_the_error = rounded.abs_diff(exact).checked_mul(2).unwrap();
            prop_assert!(twice_the_error <= DAILY_RATE_DENOMINATOR.unsigned_abs());
        }
    }
}
