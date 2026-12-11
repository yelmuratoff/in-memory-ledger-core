use std::fmt;

/// A day inside the replay window, Day 1 through Day 6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(u8);

impl Day {
    pub const FIRST: Self = Self(1);
    pub const LAST: Self = Self(6);

    pub const fn new(number: u8) -> Option<Self> {
        if number >= Self::FIRST.0 && number <= Self::LAST.0 {
            Some(Self(number))
        } else {
            None
        }
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    /// Every day of the window in order.
    pub fn window() -> impl Iterator<Item = Self> {
        (Self::FIRST.0..=Self::LAST.0).map(Self)
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Day {}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_days_inside_the_window() {
        assert_eq!(Day::new(0), None);
        assert_eq!(Day::new(1), Some(Day::FIRST));
        assert_eq!(Day::new(6), Some(Day::LAST));
        assert_eq!(Day::new(7), None);
    }

    #[test]
    fn window_lists_six_days_in_order() {
        let numbers: Vec<u8> = Day::window().map(Day::number).collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5, 6]);
    }
}
