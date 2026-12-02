// New after v1.0 (plan section 10.1: "Ogretim elemani uygunluk tercihleri ve
// zorunlu/uygun olmayan saatler").
// A block of time in a teacher's week that is either off-limits or preferred.

use std::fmt;

use super::{Time, Weekday, check_at_least, check_time_range};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvailabilityKind {
    /// Hard rule: no lesson may be put here
    Unavailable,
    /// Soft wish: the automatic scheduler tries these hours first
    Preferred,
}

impl AvailabilityKind {
    pub fn label(self) -> &'static str {
        match self {
            AvailabilityKind::Unavailable => "Uygun degil",
            AvailabilityKind::Preferred => "Tercih edilen",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            AvailabilityKind::Unavailable => "UNAVAILABLE",
            AvailabilityKind::Preferred => "PREFERRED",
        }
    }

    /// "1" / "UNAVAILABLE" or "2" / "PREFERRED"
    pub fn parse(text: &str) -> Option<AvailabilityKind> {
        match text.trim().to_uppercase().as_str() {
            "1" | "UNAVAILABLE" => Some(AvailabilityKind::Unavailable),
            "2" | "PREFERRED" => Some(AvailabilityKind::Preferred),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Availability {
    id: u32,
    teacher_id: u32,
    kind: AvailabilityKind,
    day: Weekday,
    start_time: Time,
    end_time: Time,
}

impl Availability {
    pub const MIN_ID: u32 = 1;

    pub fn new(
        id: u32,
        teacher_id: u32,
        kind: AvailabilityKind,
        day: Weekday,
        start_time: Time,
        end_time: Time,
    ) -> Result<Availability, String> {
        check_at_least(id, Self::MIN_ID, "id")?;
        check_at_least(teacher_id, Self::MIN_ID, "teacherId")?;
        check_time_range(start_time, end_time)?;
        Ok(Availability {
            id,
            teacher_id,
            kind,
            day,
            start_time,
            end_time,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn teacher_id(&self) -> u32 {
        self.teacher_id
    }

    pub fn kind(&self) -> AvailabilityKind {
        self.kind
    }

    pub fn day(&self) -> Weekday {
        self.day
    }

    pub fn start_time(&self) -> Time {
        self.start_time
    }

    pub fn end_time(&self) -> Time {
        self.end_time
    }

    /// Same rule as ScheduleEntry::clashes_with: touching is not overlapping
    pub fn overlaps(&self, day: Weekday, start: Time, end: Time) -> bool {
        self.day == day && self.start_time < end && start < self.end_time
    }

    /// How many minutes of `start..end` on `day` fall inside this block
    pub fn overlap_minutes(&self, day: Weekday, start: Time, end: Time) -> u32 {
        if !self.overlaps(day, start, end) {
            return 0;
        }
        let from = self.start_time.max(start);
        let to = self.end_time.min(end);
        from.minutes_until(to) as u32 // positive, they overlap
    }
}

impl fmt::Display for Availability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] Ogretim elemani: {} | {} {}-{} | {}",
            self.id,
            self.teacher_id,
            self.day,
            self.start_time,
            self.end_time,
            self.kind.label()
        )
    }
}
