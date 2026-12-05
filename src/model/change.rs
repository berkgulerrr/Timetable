// The change history and the approval process.
//   ChangeRecord  - one line of the history: who did what, and when
//   ChangeRequest - a timetable change an editor asked for
//   PendingChange - a ChangeRequest waiting for an admin

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Time, Weekday, check_time_range};

#[derive(Debug, Clone, PartialEq)]
pub struct ChangeRecord {
    seq: u32,
    /// Seconds since 1970-01-01 UTC
    timestamp: u64,
    username: String,
    action: String,
}

impl ChangeRecord {
    pub fn new(seq: u32, timestamp: u64, username: &str, action: &str) -> ChangeRecord {
        ChangeRecord {
            seq,
            timestamp,
            username: username.to_string(),
            action: action.to_string(),
        }
    }

    pub fn seq(&self) -> u32 {
        self.seq
    }

    pub fn timestamp(&self) -> u64 {
        self.timestamp
    }

    pub fn username(&self) -> &str {
        &self.username
    }

    pub fn action(&self) -> &str {
        &self.action
    }
}

impl fmt::Display for ChangeRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "#{} {} | {} | {}",
            self.seq,
            format_utc(self.timestamp),
            self.username,
            self.action
        )
    }
}

/// Seconds since 1970 for "now"; 0 if the clock is before 1970
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// 1_700_000_000 -> "2023-11-14 22:13 UTC".
/// No `chrono`, so the calendar is worked out by hand (Howard Hinnant's
/// days-to-civil algorithm, the same one most date libraries use).
pub fn format_utc(timestamp: u64) -> String {
    let days = (timestamp / 86_400) as i64;
    let seconds_today = timestamp % 86_400;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        seconds_today / 3_600,
        seconds_today % 3_600 / 60
    )
}

/// A timetable change that can be applied now or queued for approval
#[derive(Debug, Clone, PartialEq)]
pub enum ChangeRequest {
    AddEntry {
        course_id: u32,
        teacher_id: u32,
        classroom_id: u32,
        day: Weekday,
        start: Time,
        end: Time,
    },
    RemoveEntry {
        entry_id: u32,
    },
    /// The same lesson at another time, or in another room; it keeps its id
    MoveEntry {
        entry_id: u32,
        classroom_id: u32,
        day: Weekday,
        start: Time,
        end: Time,
    },
}

impl ChangeRequest {
    /// Rejects a request that could never be valid, before it is queued
    pub fn check(&self) -> Result<(), String> {
        match self {
            ChangeRequest::AddEntry { start, end, .. } => check_time_range(*start, *end),
            ChangeRequest::RemoveEntry { .. } => Ok(()),
            ChangeRequest::MoveEntry { start, end, .. } => check_time_range(*start, *end),
        }
    }
}

impl fmt::Display for ChangeRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChangeRequest::AddEntry {
                course_id,
                teacher_id,
                classroom_id,
                day,
                start,
                end,
            } => write!(
                f,
                "add lesson: course [{course_id}] teacher [{teacher_id}] classroom [{classroom_id}] {day} {start}-{end}"
            ),
            ChangeRequest::RemoveEntry { entry_id } => {
                write!(f, "remove schedule entry [{entry_id}]")
            }
            ChangeRequest::MoveEntry {
                entry_id,
                classroom_id,
                day,
                start,
                end,
            } => write!(
                f,
                "move schedule entry [{entry_id}] to classroom [{classroom_id}] {day} {start}-{end}"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PendingChange {
    id: u32,
    requested_by: String,
    request: ChangeRequest,
}

impl PendingChange {
    pub fn new(id: u32, requested_by: &str, request: ChangeRequest) -> Result<PendingChange, String> {
        if id == 0 {
            return Err("id should be at least [1]".to_string());
        }
        request.check()?;
        Ok(PendingChange {
            id,
            requested_by: requested_by.to_string(),
            request,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn requested_by(&self) -> &str {
        &self.requested_by
    }

    pub fn request(&self) -> &ChangeRequest {
        &self.request
    }
}

impl fmt::Display for PendingChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (requested by {})",
            self.id, self.request, self.requested_by
        )
    }
}
