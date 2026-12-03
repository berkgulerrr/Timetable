// The records of the timetable and their validation.

mod availability;
mod change;
mod classroom;
mod course;
mod department;
mod equipment;
mod faculty;
pub mod password;
mod program;
mod room_type;
mod schedule_entry;
mod teacher;
mod time;
mod user;

// Re-export so other code can write `use crate::model::Teacher`
// instead of `use crate::model::teacher::Teacher`.
pub use availability::{Availability, AvailabilityKind};
pub use change::{ChangeRecord, ChangeRequest, PendingChange, format_utc, now_unix};
pub use classroom::Classroom;
pub use course::Course;
pub use department::Department;
pub use equipment::Equipment;
pub use faculty::Faculty;
pub use program::Program;
pub use room_type::RoomType;
pub use schedule_entry::ScheduleEntry;
pub use teacher::Teacher;
pub use time::{Time, Weekday, check_time_range};
pub use user::{Permission, Role, User};

use std::fmt::Display;

// Checks every record uses, written once. `T: PartialOrd + Display` means
// "any type that can be compared and printed", so it works for u32 ids and
// for the i32 floor alike.

/// Err when `value` is below `min`.
pub(crate) fn check_at_least<T: PartialOrd + Display>(
    value: T,
    min: T,
    field: &str,
) -> Result<(), String> {
    if value < min {
        return Err(format!("{field} should be at least [{min}]"));
    }
    Ok(())
}

/// Err when `value` is outside `min..=max`.
pub(crate) fn check_range<T: PartialOrd + Display>(
    value: T,
    min: T,
    max: T,
    field: &str,
) -> Result<(), String> {
    if value < min || value > max {
        return Err(format!("{field} should be in range of [{min}] [{max}]"));
    }
    Ok(())
}

/// Trims the text, or returns `message` as the error when nothing is left.
/// There is no null in Rust, so only the blank case needs checking.
pub(crate) fn non_blank(text: &str, message: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(message.to_string());
    }
    Ok(trimmed.to_string())
}
