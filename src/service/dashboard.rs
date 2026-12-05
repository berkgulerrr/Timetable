// The numbers behind the dashboard page: how far each course is on the
// timetable, how loaded each teacher is, how much the rooms are used, and
// conflicts per faculty.

use std::collections::HashMap;

use super::room_usage::{self, Window};
use super::schedule_service::{self, Conflict};
use crate::repository::DataStore;

/// How many of a course's weekly hours are on the timetable
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CourseProgress {
    pub course_id: u32,
    pub scheduled_minutes: u32,
    pub needed_minutes: u32,
}

impl CourseProgress {
    pub fn is_complete(&self) -> bool {
        self.scheduled_minutes >= self.needed_minutes
    }

    /// Minutes still to place
    pub fn missing_minutes(&self) -> u32 {
        self.needed_minutes.saturating_sub(self.scheduled_minutes)
    }
}

/// How busy a teacher is against their weekly limit
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeacherLoad {
    pub teacher_id: u32,
    pub minutes: u32,
    pub limit_minutes: u32,
}

impl TeacherLoad {
    /// 0.0 to 1.0 (more only for a timetable loaded from a file)
    pub fn share(&self) -> f64 {
        if self.limit_minutes == 0 {
            0.0
        } else {
            f64::from(self.minutes) / f64::from(self.limit_minutes)
        }
    }
}

/// One line of the per-faculty table. `faculty_id` None gathers the
/// departments that are in no faculty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FacultyRow {
    pub faculty_id: Option<u32>,
    pub departments: usize,
    pub courses: usize,
    /// Courses with all their weekly hours on the timetable
    pub complete: usize,
    /// Courses with some but not all
    pub partial: usize,
    /// Courses with none
    pub unscheduled: usize,
    pub lessons: usize,
    /// Conflicts with at least one lesson of the faculty
    pub conflicts: usize,
}

/// Everything the dashboard shows, worked out at once
#[derive(Debug, Clone, PartialEq)]
pub struct Dashboard {
    pub courses: Vec<CourseProgress>,
    pub teachers: Vec<TeacherLoad>,
    pub rooms: Vec<room_usage::RoomUsage>,
    pub rooms_overall: room_usage::Overall,
    pub faculties: Vec<FacultyRow>,
    pub conflicts: usize,
    pub lessons: usize,
}

pub fn dashboard(store: &DataStore) -> Dashboard {
    let conflicts = schedule_service::conflicts(store);
    let courses = course_progress(store);
    let rooms = room_usage::room_usage(store, &Window::default());
    Dashboard {
        teachers: teacher_loads(store),
        rooms_overall: room_usage::overall(&rooms),
        rooms,
        faculties: by_faculty(store, &courses, &conflicts),
        courses,
        conflicts: conflicts.len(),
        lessons: store.schedule().len(),
    }
}

pub fn course_progress(store: &DataStore) -> Vec<CourseProgress> {
    store
        .courses()
        .iter()
        .map(|c| CourseProgress {
            course_id: c.id(),
            scheduled_minutes: store.lessons_of_course(c.id()).map(|e| e.length_in_minutes()).sum(),
            needed_minutes: c.weekly_hours() * 60,
        })
        .collect()
}

pub fn teacher_loads(store: &DataStore) -> Vec<TeacherLoad> {
    store
        .teachers()
        .iter()
        .map(|t| TeacherLoad {
            teacher_id: t.id(),
            minutes: store.lessons_of_teacher(t.id()).map(|e| e.length_in_minutes()).sum(),
            limit_minutes: t.max_weekly_hours() * 60,
        })
        .collect()
}

/// One row per faculty in the faculty list, then one for departments in no
/// faculty if there are any
pub fn by_faculty(store: &DataStore, courses: &[CourseProgress], conflicts: &[Conflict]) -> Vec<FacultyRow> {
    let empty = |faculty_id| FacultyRow {
        faculty_id,
        departments: 0,
        courses: 0,
        complete: 0,
        partial: 0,
        unscheduled: 0,
        lessons: 0,
        conflicts: 0,
    };
    let mut rows: Vec<FacultyRow> = store.faculties().iter().map(|f| empty(Some(f.id()))).collect();
    rows.push(empty(None));
    let place: HashMap<Option<u32>, usize> = rows.iter().enumerate().map(|(i, r)| (r.faculty_id, i)).collect();
    let none = rows.len() - 1;
    let row_of = |department_id: u32| {
        let faculty = store.find_department(department_id).and_then(|d| d.faculty_id());
        place.get(&faculty).copied().unwrap_or(none)
    };

    for d in store.departments() {
        let i = place.get(&d.faculty_id()).copied().unwrap_or(none);
        rows[i].departments += 1;
    }
    for progress in courses {
        let Some(course) = store.find_course(progress.course_id) else {
            continue;
        };
        let row = &mut rows[row_of(course.department_id())];
        row.courses += 1;
        match (progress.scheduled_minutes, progress.is_complete()) {
            (_, true) => row.complete += 1,
            (0, false) => row.unscheduled += 1,
            _ => row.partial += 1,
        }
    }
    for e in store.schedule() {
        rows[row_of(e.department_id())].lessons += 1;
    }
    for conflict in conflicts {
        let mut hit: Vec<usize> = conflict
            .entries
            .iter()
            .filter_map(|&id| store.find_schedule_entry(id))
            .map(|e| row_of(e.department_id()))
            .collect();
        hit.sort_unstable();
        hit.dedup();
        for i in hit {
            rows[i].conflicts += 1;
        }
    }

    // the "no faculty" row only when it holds something
    if rows.last().is_some_and(|r| r.departments == 0 && r.courses == 0 && r.lessons == 0) {
        rows.pop();
    }
    rows
}
