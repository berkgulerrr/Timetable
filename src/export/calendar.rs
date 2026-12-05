// The timetable as an iCalendar (.ics) file, which Google Calendar, Outlook
// and phone calendars import, or subscribe to when the file is on a web
// address.
//
// A timetable is one week that repeats, so every lesson becomes one weekly
// event: it starts on the first date of the term that falls on its day and
// repeats for the number of weeks in the term (RRULE:FREQ=WEEKLY;COUNT=n).
// Times are Turkish time; Turkey has kept UTC+3 all year since 2016, so the
// time zone needs no summer-time rules.

use std::fmt;

use crate::lang::Lang;
use crate::model::{ScheduleEntry, Time, Weekday, now_unix};
use crate::repository::DataStore;

use super::Row;

/// The time zone the lesson times are in
pub const TIME_ZONE: &str = "Europe/Istanbul";

/// A calendar date. Written by hand like the rest of the time code (no
/// `chrono`): days are counted from 1970-01-01 with Howard Hinnant's
/// civil-from-days algorithms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u32,
    day: u32,
}

impl Date {
    /// None for a date that does not exist, e.g. 2027-02-29
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        let date = Date { year, month, day };
        (month >= 1 && day >= 1 && Date::from_days(date.days()) == date).then_some(date)
    }

    /// "2027-02-15"; also "15.02.2027" as dates are written in Turkey
    pub fn parse(text: &str) -> Option<Date> {
        let text = text.trim();
        let parts: Vec<&str> = text.split(['-', '.', '/']).collect();
        let [a, b, c] = parts[..] else {
            return None;
        };
        let numbers = (a.parse().ok()?, b.parse().ok()?, c.parse().ok()?);
        if a.len() == 4 {
            Date::new(numbers.0 as i32, numbers.1, numbers.2)
        } else if c.len() == 4 {
            Date::new(numbers.2 as i32, numbers.1, numbers.0)
        } else {
            None
        }
    }

    /// Today in Turkey
    pub fn today() -> Date {
        Date::from_days(((now_unix() + 3 * 3_600) / 86_400) as i64)
    }

    /// Days since 1970-01-01
    fn days(self) -> i64 {
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let month = i64::from(self.month);
        let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    fn from_days(days: i64) -> Date {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let day_of_era = z - era * 146_097;
        let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let mp = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (year_of_era + era * 400 + i64::from(month <= 2)) as i32;
        Date { year, month, day }
    }

    pub fn weekday(self) -> Weekday {
        // 1970-01-01 was a Thursday, index 3 from Monday
        Weekday::ALL[(self.days() + 3).rem_euclid(7) as usize]
    }

    pub fn add_days(self, days: i64) -> Date {
        Date::from_days(self.days() + days)
    }

    /// The first date on or after this one that falls on `day`
    pub fn next(self, day: Weekday) -> Date {
        let ahead = (day as i64 - self.weekday() as i64).rem_euclid(7);
        self.add_days(ahead)
    }

    /// "20270215", as iCalendar writes dates
    fn compact(self) -> String {
        format!("{:04}{:02}{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// The weeks the timetable is taught in
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Term {
    pub first_day: Date,
    pub weeks: u32,
}

impl Term {
    /// The last day of the term
    pub fn last_day(self) -> Date {
        self.first_day.add_days(i64::from(self.weeks) * 7 - 1)
    }
}

/// The lessons as a calendar named `name`, one weekly event per lesson
pub fn schedule_ics(store: &DataStore, entries: &[&ScheduleEntry], name: &str, term: Term, lang: Lang) -> String {
    let stamp = {
        let now = now_unix();
        let date = Date::from_days((now / 86_400) as i64);
        let seconds = now % 86_400;
        format!("{}T{:02}{:02}{:02}Z", date.compact(), seconds / 3_600, seconds % 3_600 / 60, seconds % 60)
    };
    let mut out = String::new();
    let mut put = |line: String| fold(&mut out, &line);
    put("BEGIN:VCALENDAR".into());
    put("VERSION:2.0".into());
    put("PRODID:-//Timetable Planner//Timetable//TR".into());
    put("CALSCALE:GREGORIAN".into());
    put("METHOD:PUBLISH".into());
    put(format!("X-WR-CALNAME:{}", escape(name)));
    put(format!("X-WR-TIMEZONE:{TIME_ZONE}"));
    for line in [
        "BEGIN:VTIMEZONE",
        &format!("TZID:{TIME_ZONE}"),
        "BEGIN:STANDARD",
        "DTSTART:19700101T000000",
        "TZOFFSETFROM:+0300",
        "TZOFFSETTO:+0300",
        "TZNAME:+03",
        "END:STANDARD",
        "END:VTIMEZONE",
    ] {
        put(line.to_string());
    }

    let mut sorted: Vec<&&ScheduleEntry> = entries.iter().collect();
    sorted.sort_by_key(|e| (e.day(), e.start_time(), e.id()));
    for e in sorted {
        let row = Row::of(store, e);
        let first = term.first_day.next(e.day());
        let at = |time: Time| format!("{}T{:02}{:02}00", first.compact(), time.hour(), time.minute());
        put("BEGIN:VEVENT".into());
        // the same lesson in the same term keeps its id, so importing the
        // file again updates the events instead of adding them twice
        put(format!("UID:lesson-{}-{}@timetable-planner", e.id(), term.first_day.compact()));
        put(format!("DTSTAMP:{stamp}"));
        put(format!("DTSTART;TZID={TIME_ZONE}:{}", at(e.start_time())));
        put(format!("DTEND;TZID={TIME_ZONE}:{}", at(e.end_time())));
        put(format!("RRULE:FREQ=WEEKLY;COUNT={}", term.weeks.max(1)));
        put(format!("SUMMARY:{}", escape(&format!("{} {}", row.course_code, row.course_name))));
        put(format!("LOCATION:{}", escape(&format!("{}, {}", row.room, row.building))));
        let description = match lang {
            Lang::Tr => format!(
                "Öğretim elemanı: {}\nBölüm: {}\nSınıf: {}",
                row.teacher,
                row.department,
                e.class_year()
            ),
            Lang::En => format!("Teacher: {}\nDepartment: {}\nYear: {}", row.teacher, row.department, e.class_year()),
        };
        put(format!("DESCRIPTION:{}", escape(&description)));
        put("END:VEVENT".into());
    }
    put("END:VCALENDAR".into());
    out
}

/// Text in a value: backslash, ';' ',' and line breaks are escaped
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Adds one content line, folded so no line is longer than 75 bytes (the
/// next part starts with a space), and ended with CRLF as the standard asks
fn fold(out: &mut String, line: &str) {
    let mut length = 0;
    for c in line.chars() {
        if length + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            length = 1;
        }
        out.push(c);
        length += c.len_utf8();
    }
    out.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_go_round_and_know_their_weekday() {
        for days in [-1_000_000, -1, 0, 1, 10_957, 20_000, 2_932_896] {
            assert_eq!(Date::from_days(days).days(), days);
        }
        assert_eq!(Date::new(1970, 1, 1).unwrap().weekday(), Weekday::Thursday);
        assert_eq!(Date::new(2027, 2, 15).unwrap().weekday(), Weekday::Monday);
        assert_eq!(Date::new(2024, 2, 29).unwrap().weekday(), Weekday::Thursday);
        assert!(Date::new(2027, 2, 29).is_none());
        assert!(Date::new(2027, 13, 1).is_none());
        assert_eq!(Date::parse("15.02.2027"), Date::new(2027, 2, 15));
        assert_eq!(Date::parse("2027-02-15"), Date::new(2027, 2, 15));
        assert_eq!(Date::parse("15-02-27"), None);
        assert_eq!(Date::new(2027, 2, 17).unwrap().next(Weekday::Monday), Date::new(2027, 2, 22).unwrap());
        assert_eq!(Date::new(2027, 2, 15).unwrap().next(Weekday::Monday), Date::new(2027, 2, 15).unwrap());
    }

    #[test]
    fn long_lines_are_folded_at_75_bytes() {
        let mut out = String::new();
        fold(&mut out, &format!("SUMMARY:{}", "ş".repeat(60)));
        for line in out.split("\r\n").filter(|l| !l.is_empty()) {
            assert!(line.len() <= 75, "{} bytes", line.len());
        }
        let unfolded = out.replace("\r\n ", "");
        assert_eq!(unfolded, format!("SUMMARY:{}\r\n", "ş".repeat(60)));
    }
}
