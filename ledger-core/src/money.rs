use std::fmt;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Currency {
    Aed,
    Bhd,
}

impl Currency {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "AED" => Some(Self::Aed),
            "BHD" => Some(Self::Bhd),
            _ => None,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Aed => "AED",
            Self::Bhd => "BHD",
        }
    }

    /// Minor-unit digits per ISO 4217.
    pub const fn minor_digits(self) -> usize {
        match self {
            Self::Aed => 2,
            Self::Bhd => 3,
        }
    }

    pub const fn minor_per_major(self) -> i64 {
        match self {
            Self::Aed => 100,
            Self::Bhd => 1_000,
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MoneyError {
    #[error("cannot combine {left} with {right}")]
    CurrencyMismatch { left: Currency, right: Currency },
    #[error("amount overflows the minor-unit range")]
    Overflow,
    #[error("{text:?} is not a decimal amount")]
    Malformed { text: String },
    #[error("{text:?} does not have exactly {} decimal places for {currency}", currency.minor_digits())]
    WrongPrecision { text: String, currency: Currency },
}

/// An amount held as a signed count of the currency's minor units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Money {
    currency: Currency,
    minor: i64,
}

impl Money {
    pub const fn zero(currency: Currency) -> Self {
        Self { currency, minor: 0 }
    }

    pub const fn from_minor(currency: Currency, minor: i64) -> Self {
        Self { currency, minor }
    }

    /// Parses `[-]digits.digits` with exactly the currency's number of decimal places.
    pub fn parse(currency: Currency, text: &str) -> Result<Self, MoneyError> {
        let malformed = || MoneyError::Malformed {
            text: text.to_owned(),
        };
        let (negative, unsigned) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (whole, fraction) = unsigned.split_once('.').ok_or_else(malformed)?;
        if whole.is_empty() || fraction.is_empty() {
            return Err(malformed());
        }
        if fraction.len() != currency.minor_digits() {
            return Err(MoneyError::WrongPrecision {
                text: text.to_owned(),
                currency,
            });
        }
        let mut magnitude: i64 = 0;
        for ch in whole.chars().chain(fraction.chars()) {
            let digit = ch.to_digit(10).ok_or_else(malformed)?;
            magnitude = magnitude
                .checked_mul(10)
                .and_then(|m| m.checked_add(i64::from(digit)))
                .ok_or(MoneyError::Overflow)?;
        }
        let minor = if negative {
            magnitude.checked_neg().ok_or(MoneyError::Overflow)?
        } else {
            magnitude
        };
        Ok(Self { currency, minor })
    }

    pub const fn currency(self) -> Currency {
        self.currency
    }

    pub const fn minor(self) -> i64 {
        self.minor
    }

    pub const fn is_negative(self) -> bool {
        self.minor < 0
    }

    pub fn checked_add(self, other: Self) -> Result<Self, MoneyError> {
        let currency = self.same_currency(other)?;
        let minor = self
            .minor
            .checked_add(other.minor)
            .ok_or(MoneyError::Overflow)?;
        Ok(Self { currency, minor })
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyError> {
        let currency = self.same_currency(other)?;
        let minor = self
            .minor
            .checked_sub(other.minor)
            .ok_or(MoneyError::Overflow)?;
        Ok(Self { currency, minor })
    }

    pub fn checked_neg(self) -> Result<Self, MoneyError> {
        let minor = self.minor.checked_neg().ok_or(MoneyError::Overflow)?;
        Ok(Self {
            currency: self.currency,
            minor,
        })
    }

    fn same_currency(self, other: Self) -> Result<Currency, MoneyError> {
        if self.currency == other.currency {
            Ok(self.currency)
        } else {
            Err(MoneyError::CurrencyMismatch {
                left: self.currency,
                right: other.currency,
            })
        }
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let per_major = self.currency.minor_per_major().unsigned_abs();
        let magnitude = self.minor.unsigned_abs();
        let whole = magnitude.checked_div(per_major).ok_or(fmt::Error)?;
        let fraction = magnitude.checked_rem(per_major).ok_or(fmt::Error)?;
        let sign = if self.is_negative() { "-" } else { "" };
        let width = self.currency.minor_digits();
        write!(f, "{} {sign}{whole}.{fraction:0width$}", self.currency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aed(text: &str) -> Money {
        Money::parse(Currency::Aed, text).unwrap()
    }

    #[test]
    fn parses_amounts_into_minor_units() {
        assert_eq!(aed("1200.00").minor(), 120_000);
        assert_eq!(aed("-370.00").minor(), -37_000);
        assert_eq!(aed("0.05").minor(), 5);
        assert_eq!(
            Money::parse(Currency::Bhd, "10.000").unwrap().minor(),
            10_000
        );
    }

    #[test]
    fn rejects_amounts_with_the_wrong_number_of_decimals() {
        for text in ["1200", "1200.0", "1200.000"] {
            assert!(
                matches!(
                    Money::parse(Currency::Aed, text),
                    Err(MoneyError::WrongPrecision { .. } | MoneyError::Malformed { .. })
                ),
                "{text}"
            );
        }
        assert!(matches!(
            Money::parse(Currency::Bhd, "3.33"),
            Err(MoneyError::WrongPrecision { .. })
        ));
    }

    #[test]
    fn rejects_text_that_is_not_a_decimal() {
        for text in [
            "", "-", ".00", "12.", "1,200.00", "1.2.3", "+1.00", "--1.00", "1e3.00",
        ] {
            assert!(
                matches!(
                    Money::parse(Currency::Aed, text),
                    Err(MoneyError::Malformed { .. } | MoneyError::WrongPrecision { .. })
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn rejects_amounts_beyond_i64() {
        assert_eq!(
            Money::parse(Currency::Aed, "92233720368547758.08"),
            Err(MoneyError::Overflow)
        );
        assert_eq!(
            Money::parse(Currency::Aed, "92233720368547758.07")
                .unwrap()
                .minor(),
            i64::MAX
        );
    }

    #[test]
    fn arithmetic_refuses_to_mix_currencies() {
        let bhd = Money::parse(Currency::Bhd, "1.000").unwrap();
        assert_eq!(
            aed("1.00").checked_add(bhd),
            Err(MoneyError::CurrencyMismatch {
                left: Currency::Aed,
                right: Currency::Bhd,
            })
        );
        assert!(matches!(
            aed("1.00").checked_sub(bhd),
            Err(MoneyError::CurrencyMismatch { .. })
        ));
    }

    #[test]
    fn arithmetic_reports_overflow_instead_of_wrapping() {
        let max = Money::from_minor(Currency::Aed, i64::MAX);
        let min = Money::from_minor(Currency::Aed, i64::MIN);
        assert_eq!(max.checked_add(aed("0.01")), Err(MoneyError::Overflow));
        assert_eq!(min.checked_sub(aed("0.01")), Err(MoneyError::Overflow));
        assert_eq!(min.checked_neg(), Err(MoneyError::Overflow));
    }

    #[test]
    fn adds_and_subtracts_within_one_currency() {
        assert_eq!(aed("1200.00").checked_sub(aed("950.00")), Ok(aed("250.00")));
        assert_eq!(aed("-370.00").checked_add(aed("400.00")), Ok(aed("30.00")));
        assert_eq!(aed("25.00").checked_neg(), Ok(aed("-25.00")));
    }

    #[test]
    fn displays_with_the_currency_precision() {
        assert_eq!(aed("-370.00").to_string(), "AED -370.00");
        assert_eq!(aed("-0.05").to_string(), "AED -0.05");
        assert_eq!(Money::zero(Currency::Aed).to_string(), "AED 0.00");
        assert_eq!(
            Money::from_minor(Currency::Bhd, 3_334).to_string(),
            "BHD 3.334"
        );
        assert_eq!(Money::from_minor(Currency::Bhd, 1).to_string(), "BHD 0.001");
        assert_eq!(
            Money::from_minor(Currency::Aed, i64::MIN).to_string(),
            "AED -92233720368547758.08"
        );
    }
}
