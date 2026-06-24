//! Pure time value objects.
//!
//! The domain reasons about a day as **minutes from local midnight** in the
//! range `[0, 1440)`. Mapping wall-clock instants (with timezone/DST) to a
//! local minute-of-day is the responsibility of the application layer's
//! `Clock` port; `core` only deals with the resulting integers.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::error::{DomainError, DomainResult};

/// Number of minutes in a day.
pub const MINUTES_PER_DAY: i32 = 1440;

/// A time-of-day expressed as minutes since local midnight, in `[0, 1440)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct TimeOfDay(i32);

impl TimeOfDay {
    /// Construct from minutes since midnight, validating the range.
    pub fn from_minutes(minutes: i32) -> DomainResult<Self> {
        if (0..MINUTES_PER_DAY).contains(&minutes) {
            Ok(Self(minutes))
        } else {
            Err(DomainError::MinuteOutOfRange(minutes))
        }
    }

    /// Construct from `(hour, minute)`.
    pub fn from_hm(hour: i32, minute: i32) -> DomainResult<Self> {
        Self::from_minutes(hour * 60 + minute)
    }

    /// Minutes since midnight.
    pub fn minutes(self) -> i32 {
        self.0
    }

    /// The hour component `[0, 23]`.
    pub fn hour(self) -> i32 {
        self.0 / 60
    }

    /// The minute component `[0, 59]`.
    pub fn minute(self) -> i32 {
        self.0 % 60
    }

    /// `"HH:MM"` 24-hour rendering.
    pub fn to_hhmm(self) -> String {
        format!("{:02}:{:02}", self.hour(), self.minute())
    }
}

/// Day of week. `Monday` is the first day (bit 0 in a weekday mask).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// Zero-based index where Monday = 0 .. Sunday = 6.
    pub fn index(self) -> u32 {
        match self {
            Weekday::Monday => 0,
            Weekday::Tuesday => 1,
            Weekday::Wednesday => 2,
            Weekday::Thursday => 3,
            Weekday::Friday => 4,
            Weekday::Saturday => 5,
            Weekday::Sunday => 6,
        }
    }

    /// The single-bit mask for this weekday (`bit0=Mon .. bit6=Sun`).
    pub fn bit(self) -> u8 {
        1u8 << self.index()
    }

    /// Build from a zero-based Monday index, wrapping is rejected.
    pub fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(Weekday::Monday),
            1 => Some(Weekday::Tuesday),
            2 => Some(Weekday::Wednesday),
            3 => Some(Weekday::Thursday),
            4 => Some(Weekday::Friday),
            5 => Some(Weekday::Saturday),
            6 => Some(Weekday::Sunday),
            _ => None,
        }
    }

    /// Whether this weekday is present in a `weekday_mask` (bit0=Mon..bit6=Sun).
    pub fn in_mask(self, mask: i64) -> bool {
        mask & (self.bit() as i64) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_of_day_roundtrips() {
        let t = TimeOfDay::from_hm(9, 30).unwrap();
        assert_eq!(t.minutes(), 570);
        assert_eq!(t.hour(), 9);
        assert_eq!(t.minute(), 30);
        assert_eq!(t.to_hhmm(), "09:30");
    }

    #[test]
    fn time_of_day_rejects_out_of_range() {
        assert!(TimeOfDay::from_minutes(-1).is_err());
        assert!(TimeOfDay::from_minutes(1440).is_err());
        assert!(TimeOfDay::from_minutes(1439).is_ok());
        assert!(TimeOfDay::from_minutes(0).is_ok());
    }

    #[test]
    fn weekday_mask_roundtrip() {
        assert_eq!(Weekday::Monday.bit(), 0b0000001);
        assert_eq!(Weekday::Sunday.bit(), 0b1000000);
        let weekdays_mask: i64 = 0b0011111; // Mon..Fri
        assert!(Weekday::Monday.in_mask(weekdays_mask));
        assert!(Weekday::Friday.in_mask(weekdays_mask));
        assert!(!Weekday::Saturday.in_mask(weekdays_mask));
        assert!(!Weekday::Sunday.in_mask(weekdays_mask));
    }

    #[test]
    fn weekday_index_roundtrip() {
        for i in 0..7 {
            assert_eq!(Weekday::from_index(i).unwrap().index(), i);
        }
        assert_eq!(Weekday::from_index(7), None);
    }
}
