//! Clock adapters: the real system clock and a manual clock for tests.

use std::sync::Mutex;

use chrono::{Datelike, Local, Timelike, Utc};

use crate::application::ports::{Clock, LocalNow};
use crate::core::time::Weekday;

/// Map a chrono weekday to the domain [`Weekday`].
fn map_weekday(wd: chrono::Weekday) -> Weekday {
    Weekday::from_index(wd.num_days_from_monday()).unwrap_or(Weekday::Monday)
}

/// The real, wall-clock-backed clock using the OS local timezone.
pub struct SystemClock;

impl Clock for SystemClock {
    fn local_now(&self) -> LocalNow {
        let local = Local::now();
        LocalNow {
            now_utc: Utc::now(),
            minute_of_day: (local.hour() * 60 + local.minute()) as i32,
            weekday: map_weekday(local.weekday()),
            local_date: local.date_naive(),
        }
    }
}

/// A manually-controllable clock for deterministic tests (PRD §11 injectable Clock).
pub struct ManualClock {
    inner: Mutex<LocalNow>,
}

impl ManualClock {
    /// Create a manual clock at a fixed instant.
    pub fn new(now: LocalNow) -> Self {
        Self {
            inner: Mutex::new(now),
        }
    }

    /// Advance the minute-of-day by `minutes`, wrapping the UTC clock too.
    pub fn advance_minutes(&self, minutes: i32) {
        let mut g = self.inner.lock().expect("manual clock poisoned");
        g.minute_of_day = (g.minute_of_day + minutes).rem_euclid(1440);
        g.now_utc += chrono::Duration::minutes(minutes as i64);
    }

    /// Replace the current instant wholesale.
    pub fn set(&self, now: LocalNow) {
        *self.inner.lock().expect("manual clock poisoned") = now;
    }
}

impl Clock for ManualClock {
    fn local_now(&self) -> LocalNow {
        *self.inner.lock().expect("manual clock poisoned")
    }
}
