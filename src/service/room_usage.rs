// How much each classroom is used: the share of the teaching week it holds
// lessons, and how full it is while it does. The numbers behind the
// room-utilization report (export.rs).

use crate::model::{Time, Weekday};
use crate::repository::DataStore;
use crate::service::auto_scheduler;

/// The teaching week a room could be used in
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub days: Vec<Weekday>,
    pub start: Time,
    pub end: Time,
}

impl Default for Window {
    /// The same week the automatic scheduler fills: Monday to Friday,
    /// 09:00 to 17:00, so 40 hours
    fn default() -> Window {
        let options = auto_scheduler::Options::default();
        Window {
            days: options.days,
            start: options.day_start,
            end: options.day_end,
        }
    }
}

impl Window {
    /// Minutes in the whole week
    pub fn minutes(&self) -> u32 {
        let per_day = self.start.minutes_until(self.end).max(0) as u32;
        per_day * self.days.len() as u32
    }
}

/// The use of one classroom
#[derive(Debug, Clone, PartialEq)]
pub struct RoomUsage {
    pub classroom_id: u32,
    pub lessons: usize,
    /// Minutes of lessons in the window
    pub minutes: u32,
    /// Minutes of lessons outside it (evenings, weekends)
    pub minutes_outside: u32,
    /// Minutes in the window
    pub available: u32,
    /// Sum over the lessons of students * minutes, and of seats * minutes
    student_minutes: u64,
    seat_minutes: u64,
}

impl RoomUsage {
    /// Share of the window the room holds lessons, 0.0 to 1.0
    pub fn time_share(&self) -> f64 {
        if self.available == 0 {
            0.0
        } else {
            f64::from(self.minutes) / f64::from(self.available)
        }
    }

    /// How full the room is while lessons are on: students / seats,
    /// weighted by lesson length. 0.0 for an unused room.
    pub fn seat_share(&self) -> f64 {
        if self.seat_minutes == 0 {
            0.0
        } else {
            self.student_minutes as f64 / self.seat_minutes as f64
        }
    }
}

/// One line per classroom, in the order of the classroom list
pub fn room_usage(store: &DataStore, window: &Window) -> Vec<RoomUsage> {
    let available = window.minutes();
    store
        .classrooms()
        .iter()
        .map(|room| {
            let mut usage = RoomUsage {
                classroom_id: room.id(),
                lessons: 0,
                minutes: 0,
                minutes_outside: 0,
                available,
                student_minutes: 0,
                seat_minutes: 0,
            };
            for day in Weekday::ALL {
                for lesson in store.lessons_in_room_on(room.id(), day) {
                    let length = lesson.length_in_minutes();
                    let inside = if window.days.contains(&day) {
                        let from = lesson.start_time().max(window.start);
                        let to = lesson.end_time().min(window.end);
                        from.minutes_until(to).max(0) as u32
                    } else {
                        0
                    };
                    let students = store.find_course(lesson.course_id()).map_or(0, |c| c.student_count());
                    usage.lessons += 1;
                    usage.minutes += inside;
                    usage.minutes_outside += length - inside;
                    usage.student_minutes += u64::from(students) * u64::from(length);
                    usage.seat_minutes += u64::from(room.capacity()) * u64::from(length);
                }
            }
            usage
        })
        .collect()
}

/// The whole campus at once
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Overall {
    pub rooms: usize,
    pub unused: usize,
    /// Minutes of lessons / minutes all rooms could hold them
    pub time_share: f64,
    pub seat_share: f64,
}

pub fn overall(usage: &[RoomUsage]) -> Overall {
    let minutes: u64 = usage.iter().map(|u| u64::from(u.minutes)).sum();
    let available: u64 = usage.iter().map(|u| u64::from(u.available)).sum();
    let students: u64 = usage.iter().map(|u| u.student_minutes).sum();
    let seats: u64 = usage.iter().map(|u| u.seat_minutes).sum();
    let share = |a: u64, b: u64| if b == 0 { 0.0 } else { a as f64 / b as f64 };
    Overall {
        rooms: usage.len(),
        unused: usage.iter().filter(|u| u.lessons == 0).count(),
        time_share: share(minutes, available),
        seat_share: share(students, seats),
    }
}
