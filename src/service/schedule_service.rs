// Ported from ScheduleService.java (owner: Muhammet Ali)
// The engine of the program. It puts a lesson on the timetable only when the
// teacher, the classroom and the student group checks all pass.

use super::{availability_rules, classroom_rules, course_rules, teacher_rules};
use crate::model::{ScheduleEntry, Time, Weekday, check_time_range};
use crate::repository::DataStore;

/// Adds one lesson to the timetable.
/// Ok(()) when it was added, or Err with the first problem found.
/// The new lesson gets `store.next_schedule_entry_id()` as its id.
/// The department and the class year are taken from the course, so they can
/// never disagree with it.
pub fn add_entry(
    store: &mut DataStore,
    course_id: u32,
    teacher_id: u32,
    classroom_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    check_time_range(start, end)?;

    let course = store
        .find_course(course_id)
        .ok_or_else(|| format!("Course with the id [{course_id}] was not found."))?;

    teacher_rules::validate_teacher_for_assignment(
        store.teachers(),
        store.schedule(),
        teacher_id,
        day,
        start,
        end,
    )?;
    availability_rules::check_teacher_available(store.availability(), teacher_id, day, start, end)?;
    classroom_rules::validate_classroom_for_assignment(
        store.classrooms(),
        store.schedule(),
        classroom_id,
        course,
        day,
        start,
        end,
    )?;
    course_rules::validate_course_for_assignment(
        store.courses(),
        store.schedule(),
        course_id,
        day,
        start,
        end,
    )?;

    // BORROW CHECKER NOTE:
    // `course` is a borrow *into* `store`. While it is alive, `store` can't be
    // changed (otherwise the Vec could reallocate and `course` would point at
    // freed memory, the classic C bug). So: copy out the two numbers we need,
    // stop using `course`, and only then call the `&mut` methods on `store`.
    let department_id = course.department_id();
    let class_year = course.class_year();

    let entry = ScheduleEntry::new(
        store.next_schedule_entry_id(),
        course_id,
        teacher_id,
        classroom_id,
        department_id,
        class_year,
        day,
        start,
        end,
    )?;
    store.add_schedule_entry(entry);
    Ok(())
}

/// Removes one lesson from the timetable
pub fn remove_entry(store: &mut DataStore, entry_id: u32) -> Result<(), String> {
    if store.remove_schedule_entry(entry_id) {
        Ok(())
    } else {
        Err(format!(
            "Schedule entry with the id [{entry_id}] was not found."
        ))
    }
}

/// The whole timetable sorted by day, then start time, then id.
/// Java needed a 10-line comparator. Tuples compare field by field, so a
/// (day, start, id) key does the same thing.
pub fn list_sorted(store: &DataStore) -> Vec<&ScheduleEntry> {
    let mut sorted: Vec<&ScheduleEntry> = store.schedule().iter().collect();
    sorted.sort_by_key(|e| (e.day(), e.start_time(), e.id()));
    sorted
}

/// The sorted timetable, keeping only the lessons that match the filters.
/// Java used 0 / null for "don't filter by this". Option says that directly:
/// None means "every value is fine".
pub fn filter(
    store: &DataStore,
    department_id: Option<u32>,
    teacher_id: Option<u32>,
    classroom_id: Option<u32>,
    day: Option<Weekday>,
) -> Vec<&ScheduleEntry> {
    list_sorted(store)
        .into_iter()
        .filter(|e| {
            department_id.is_none_or(|id| e.department_id() == id)
                && teacher_id.is_none_or(|id| e.teacher_id() == id)
                && classroom_id.is_none_or(|id| e.classroom_id() == id)
                && day.is_none_or(|d| e.day() == d)
        })
        .collect()
}

/// One entry as a readable line, with names instead of only ids
pub fn describe(store: &DataStore, e: &ScheduleEntry) -> String {
    // `map_or(default, f)`: default when None, f(value) when Some. Java's `x == null ? "?" : ...`
    let course_text = store
        .find_course(e.course_id())
        .map_or("?".to_string(), |c| format!("{} {}", c.code(), c.name()));
    let teacher_text = store
        .find_teacher(e.teacher_id())
        .map_or("?", |t| t.full_name());
    let classroom_text = store
        .find_classroom(e.classroom_id())
        .map_or("?", |c| c.code());

    // {:<28} = Java's %-28s (left-aligned, padded to 28)
    format!(
        "[{}] {:<9} {}-{} | {:<28} | {:<18} | {:<6} | {}. sinif",
        e.id(),
        e.day(),
        e.start_time(),
        e.end_time(),
        course_text,
        teacher_text,
        classroom_text,
        e.class_year()
    )
}

/// Checks the whole timetable again and reports anything that clashes.
/// Adding a lesson already prevents this, so a healthy program returns an
/// empty Vec. It is a safety net for sample data and for the demo.
pub fn find_conflicts(store: &DataStore) -> Vec<String> {
    let mut problems = Vec::new();
    let entries = list_sorted(store);

    // New after v1.0: a lesson inside the teacher's unavailable hours
    // (possible only through a loaded file, add_entry refuses it)
    for e in &entries {
        if let Err(problem) = availability_rules::check_teacher_available(
            store.availability(),
            e.teacher_id(),
            e.day(),
            e.start_time(),
            e.end_time(),
        ) {
            problems.push(format!("Entry [{}]: {problem}", e.id()));
        }
    }

    for (i, a) in entries.iter().enumerate() {
        for b in &entries[i + 1..] {
            if !b.clashes_with(a.day(), a.start_time(), a.end_time()) {
                continue;
            }
            if a.teacher_id() == b.teacher_id() {
                problems.push(format!(
                    "Teacher conflict between entries [{}] and [{}].",
                    a.id(),
                    b.id()
                ));
            }
            if a.classroom_id() == b.classroom_id() {
                problems.push(format!(
                    "Classroom conflict between entries [{}] and [{}].",
                    a.id(),
                    b.id()
                ));
            }
            if a.department_id() == b.department_id() && a.class_year() == b.class_year() {
                problems.push(format!(
                    "Student group conflict between entries [{}] and [{}].",
                    a.id(),
                    b.id()
                ));
            }
        }
    }
    problems
}
