// Replaces java.time.DayOfWeek and java.time.LocalTime.
// Written by hand instead of adding the `chrono` crate, so the project has
// no dependencies and you can see how small these types really are.

use std::fmt;

/// Java: DayOfWeek.
/// `derive(PartialOrd, Ord)` orders the variants in the order they are written,
/// so Monday < Tuesday < ... That is what sorting the timetable relies on.
/// `Copy` means it is passed around by value like an int, no `.clone()` needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
    pub const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    /// Java: DayOfWeek.of(n). 1 is Monday and 7 is Sunday, None for anything else.
    pub fn from_number(n: u32) -> Option<Weekday> {
        let index = (n as usize).checked_sub(1)?; // `?` on an Option returns None early
        Self::ALL.get(index).copied()
    }

    /// The same upper case name Java prints, e.g. "MONDAY"
    pub fn name(self) -> &'static str {
        match self {
            Weekday::Monday => "MONDAY",
            Weekday::Tuesday => "TUESDAY",
            Weekday::Wednesday => "WEDNESDAY",
            Weekday::Thursday => "THURSDAY",
            Weekday::Friday => "FRIDAY",
            Weekday::Saturday => "SATURDAY",
            Weekday::Sunday => "SUNDAY",
        }
    }

    /// "MONDAY" (any case) or "1" -> Monday. Used when reading saved files.
    pub fn parse(text: &str) -> Option<Weekday> {
        let clean = text.trim().to_uppercase();
        if let Some(found) = Self::ALL.into_iter().find(|d| d.name() == clean) {
            return Some(found);
        }
        Weekday::from_number(clean.parse().ok()?)
    }
}

// Display is Rust's toString(). `f.pad` (instead of `write!`) makes width
// specifiers like `{:<9}` work, which the timetable listing uses.
impl fmt::Display for Weekday {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

/// Java: LocalTime, hours and minutes only (the program never uses seconds).
/// Stored as minutes since midnight, so comparing two times is comparing two numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    minutes: u16,
}

impl Time {
    /// Java: LocalTime.of(hour, minute). None for things like 24:00 or 10:75.
    pub fn new(hour: u16, minute: u16) -> Option<Time> {
        if hour < 24 && minute < 60 {
            Some(Time {
                minutes: hour * 60 + minute,
            })
        } else {
            None
        }
    }

    pub fn hour(self) -> u16 {
        self.minutes / 60
    }

    pub fn minute(self) -> u16 {
        self.minutes % 60
    }

    /// Java: LocalTime.parse("10:00"). Like Java it wants two digits on each side,
    /// so "9:00" is rejected and "09:00" is accepted.
    pub fn parse(text: &str) -> Option<Time> {
        let (hour, minute) = text.trim().split_once(':')?;
        let two_digits = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
        if !two_digits(hour) || !two_digits(minute) {
            return None;
        }
        Time::new(hour.parse().ok()?, minute.parse().ok()?)
    }

    /// Java: plusMinutes, but None instead of wrapping past midnight
    pub fn add_minutes(self, minutes: u32) -> Option<Time> {
        let total = u32::from(self.minutes) + minutes;
        if total < 24 * 60 {
            Some(Time {
                minutes: total as u16,
            })
        } else {
            None
        }
    }

    /// Java: Duration.between(this, later).toMinutes(). Negative if `later` is earlier.
    pub fn minutes_until(self, later: Time) -> i32 {
        i32::from(later.minutes) - i32::from(self.minutes)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour(), self.minute())
    }
}

/// Rejects a backwards or empty time range.
/// Java had this same check copied into ScheduleService, TeacherRules,
/// ClassroomRules and CourseRules. The day can't be null in Rust, so only
/// the order of the two times is left to check.
pub fn check_time_range(start: Time, end: Time) -> Result<(), String> {
    if end <= start {
        return Err(format!(
            "End time [{end}] must be after start time [{start}]."
        ));
    }
    Ok(())
}
