// Teacher availability.
//   Unavailable blocks are a hard rule: add_entry refuses a lesson there.
//   Preferred blocks are a wish: only the automatic scheduler looks at them.

use crate::model::{Availability, AvailabilityKind, Time, Weekday, check_time_range};

/// Err if the lesson touches any unavailable block of the teacher
pub fn check_teacher_available<'a>(
    availability: impl IntoIterator<Item = &'a Availability>,
    teacher_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    check_time_range(start, end)?;
    let blocked = availability.into_iter().find(|a| {
        a.teacher_id() == teacher_id
            && a.kind() == AvailabilityKind::Unavailable
            && a.overlaps(day, start, end)
    });
    match blocked {
        Some(a) => Err(format!(
            "Availability problem: teacher [{teacher_id}] is not available on {day} between {} and {} (availability [{}]).",
            a.start_time(),
            a.end_time(),
            a.id()
        )),
        None => Ok(()),
    }
}

/// How many minutes of the lesson fall inside the teacher's preferred hours.
/// 0 when the teacher has no preference there. Higher is better.
pub fn preferred_minutes<'a>(
    availability: impl IntoIterator<Item = &'a Availability>,
    teacher_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> u32 {
    availability
        .into_iter()
        .filter(|a| a.teacher_id() == teacher_id && a.kind() == AvailabilityKind::Preferred)
        .map(|a| a.overlap_minutes(day, start, end))
        .sum()
}
