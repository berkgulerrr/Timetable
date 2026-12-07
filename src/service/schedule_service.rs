// The engine of the program. It puts a lesson on the timetable only when the
// teacher, the classroom and the student group checks all pass.

use std::collections::{BTreeSet, HashMap};

use super::{availability_rules, classroom_rules, course_rules, teacher_rules};
use crate::model::{ScheduleEntry, Time, Weekday, check_time_range};
use crate::repository::DataStore;

/// Adds one lesson to the timetable.
/// Ok(()) when it was added, or Err with the first problem found.
/// The new lesson gets `store.next_schedule_entry_id()` as its id.
/// The department and the class year are taken from the course, so they can
/// never disagree with it.
///
/// Each check only looks at the lessons that can matter (the teacher's, the
/// room's and the students' lessons that day), which the store's index hands
/// over directly, so this stays fast with tens of thousands of lessons.
pub fn add_entry(
    store: &mut DataStore,
    course_id: u32,
    teacher_id: u32,
    classroom_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    let lesson = Lesson { course_id, teacher_id, classroom_id, day, start, end };
    let entry = check(store, None, &lesson, store.next_schedule_entry_id())?;
    store.add_schedule_entry(entry);
    Ok(())
}

/// A lesson that is about to go on the timetable
struct Lesson {
    course_id: u32,
    teacher_id: u32,
    classroom_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
}

/// Every rule for `lesson`, as if lesson `ignore` were not on the timetable
/// (it is the one being moved). Ok with the entry to add, under `id`.
fn check(store: &DataStore, ignore: Option<u32>, lesson: &Lesson, id: u32) -> Result<ScheduleEntry, String> {
    let Lesson { course_id, teacher_id, classroom_id, day, start, end } = *lesson;
    check_time_range(start, end)?;
    let others = |e: &&ScheduleEntry| Some(e.id()) != ignore;

    let course = store
        .find_course(course_id)
        .ok_or_else(|| format!("Course with the id [{course_id}] was not found."))?;

    // the teacher
    let teacher = store
        .find_teacher(teacher_id)
        .ok_or_else(|| format!("Teacher with the id [{teacher_id}] was not found."))?;
    teacher_rules::check_teacher_free(
        store.lessons_of_teacher_on(teacher_id, day).filter(others),
        teacher_id,
        day,
        start,
        end,
    )?;
    teacher_rules::check_max_weekly_hours(teacher, store.lessons_of_teacher(teacher_id).filter(others), start, end)?;
    availability_rules::check_teacher_available(store.availability_of(teacher_id), teacher_id, day, start, end)?;

    // the classroom
    let classroom = store
        .find_classroom(classroom_id)
        .ok_or_else(|| format!("Classroom with the id [{classroom_id}] was not found."))?;
    classroom_rules::check_classroom_free(
        store.lessons_in_room_on(classroom_id, day).filter(others),
        classroom_id,
        day,
        start,
        end,
    )?;
    classroom_rules::check_capacity(classroom, course)?;
    classroom_rules::check_room_type(classroom, course)?;
    classroom_rules::check_projector(classroom, course)?;
    classroom_rules::check_equipment(classroom, course)?;

    // the students and the course's weekly hours
    let group = store
        .lessons_of_group_on(course.department_id(), course.class_year(), course.program_id(), day)
        .filter(others);
    course_rules::check_student_group_free(group, course, day, start, end)?;
    course_rules::check_weekly_hours(course, store.lessons_of_course(course_id).filter(others), start, end)?;

    // The department and the class year are copied from the course, so they
    // can never disagree with it.
    Ok(ScheduleEntry::new(
        id,
        course_id,
        teacher_id,
        classroom_id,
        course.department_id(),
        course.class_year(),
        day,
        start,
        end,
    )?
    .for_program(course.program_id()))
}

/// Ok when lesson `entry_id` could move to this room, day and time; the
/// same checks as `move_entry`, without changing anything. The week grid
/// asks this for every slot while a lesson is dragged.
pub fn check_move(
    store: &DataStore,
    entry_id: u32,
    classroom_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    let entry = store
        .find_schedule_entry(entry_id)
        .ok_or_else(|| format!("Schedule entry with the id [{entry_id}] was not found."))?;
    refuse_locked(entry)?;
    let lesson = Lesson {
        course_id: entry.course_id(),
        teacher_id: entry.teacher_id(),
        classroom_id,
        day,
        start,
        end,
    };
    check(store, Some(entry_id), &lesson, entry_id).map(|_| ())
}

/// Moves a lesson to another room, day or time. It keeps its id, course and
/// teacher. Every rule is checked as for a new lesson, with the lesson's old
/// place counted as free; when one fails nothing changes.
pub fn move_entry(
    store: &mut DataStore,
    entry_id: u32,
    classroom_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    let entry = store
        .find_schedule_entry(entry_id)
        .ok_or_else(|| format!("Schedule entry with the id [{entry_id}] was not found."))?;
    refuse_locked(entry)?;
    let lesson = Lesson {
        course_id: entry.course_id(),
        teacher_id: entry.teacher_id(),
        classroom_id,
        day,
        start,
        end,
    };
    let moved = check(store, Some(entry_id), &lesson, entry_id)?;
    store.remove_schedule_entry(entry_id);
    store.add_schedule_entry(moved);
    Ok(())
}

/// Removes one lesson from the timetable; a locked one must be unlocked first
pub fn remove_entry(store: &mut DataStore, entry_id: u32) -> Result<(), String> {
    if let Some(entry) = store.find_schedule_entry(entry_id) {
        refuse_locked(entry)?;
    }
    if store.remove_schedule_entry(entry_id) {
        Ok(())
    } else {
        Err(format!(
            "Schedule entry with the id [{entry_id}] was not found."
        ))
    }
}

/// Locks a lesson so it stays where it is (it can't be moved or deleted and
/// the automatic timetable works around it), or unlocks it
pub fn set_locked(store: &mut DataStore, entry_id: u32, locked: bool) -> Result<(), String> {
    if store.set_schedule_entry_locked(entry_id, locked) {
        Ok(())
    } else {
        Err(format!("Schedule entry with the id [{entry_id}] was not found."))
    }
}

fn refuse_locked(entry: &ScheduleEntry) -> Result<(), String> {
    if entry.is_locked() {
        return Err(format!("Lesson [{}] is locked; unlock it first.", entry.id()));
    }
    Ok(())
}

/// The whole timetable sorted by day, then start time, then id.
/// Tuples compare field by field, so a (day, start, id) key is enough.
pub fn list_sorted(store: &DataStore) -> Vec<&ScheduleEntry> {
    let mut sorted: Vec<&ScheduleEntry> = store.schedule().iter().collect();
    sorted.sort_by_key(|e| (e.day(), e.start_time(), e.id()));
    sorted
}

/// The sorted timetable, keeping only the lessons that match the filters.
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
    // `map_or(default, f)`: default when None, f(value) when Some
    let course_text = store
        .find_course(e.course_id())
        .map_or("?".to_string(), |c| format!("{} {}", c.code(), c.name()));
    let teacher_text = store
        .find_teacher(e.teacher_id())
        .map_or("?", |t| t.full_name());
    let classroom_text = store
        .find_classroom(e.classroom_id())
        .map_or("?", |c| c.code());

    // {:<28}: left-aligned, padded to 28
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
    conflicts(store).into_iter().map(|c| c.text).collect()
}

/// One problem of the conflict report and the lessons it is about
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub entries: Vec<u32>,
    pub text: String,
}

/// `find_conflicts` with the lessons of each problem, so the week grid can
/// mark them
pub fn conflicts(store: &DataStore) -> Vec<Conflict> {
    let mut problems = Vec::new();
    let entries = list_sorted(store);

    // A lesson inside the teacher's unavailable hours
    // (possible only through a loaded file, add_entry refuses it)
    for e in &entries {
        if let Err(problem) = availability_rules::check_teacher_available(
            store.availability_of(e.teacher_id()),
            e.teacher_id(),
            e.day(),
            e.start_time(),
            e.end_time(),
        ) {
            problems.push(Conflict { entries: vec![e.id()], text: format!("Entry [{}]: {problem}", e.id()) });
        }
    }

    // Only lessons with the same teacher, room or students on the same day
    // can clash, so instead of comparing every lesson with every other one,
    // the lessons are put in those groups and compared inside each group.
    // A pair is (place of a, place of b) in the sorted list, so the report
    // keeps the order of the sorted timetable.
    let mut groups: HashMap<(u8, u32, u32, Weekday), Vec<usize>> = HashMap::new();
    for (place, e) in entries.iter().enumerate() {
        groups.entry((0, e.teacher_id(), 0, e.day())).or_default().push(place);
        groups.entry((1, e.classroom_id(), 0, e.day())).or_default().push(place);
        groups
            .entry((2, e.department_id(), e.class_year(), e.day()))
            .or_default()
            .push(place);
    }
    let mut pairs = BTreeSet::new();
    for places in groups.values() {
        for (k, &i) in places.iter().enumerate() {
            for &j in &places[k + 1..] {
                let (a, b) = (entries[i], entries[j]);
                if b.clashes_with(a.day(), a.start_time(), a.end_time()) {
                    pairs.insert((i.min(j), i.max(j)));
                }
            }
        }
    }

    for (i, j) in pairs {
        let (a, b) = (entries[i], entries[j]);
        let mut push = |text: String| problems.push(Conflict { entries: vec![a.id(), b.id()], text });
        {
            if a.teacher_id() == b.teacher_id() {
                push(format!(
                    "Teacher conflict between entries [{}] and [{}].",
                    a.id(),
                    b.id()
                ));
            }
            if a.classroom_id() == b.classroom_id() {
                push(format!(
                    "Classroom conflict between entries [{}] and [{}].",
                    a.id(),
                    b.id()
                ));
            }
            if a.shares_students_with(b.department_id(), b.class_year(), b.program_id()) {
                push(format!(
                    "Student group conflict between entries [{}] and [{}].",
                    a.id(),
                    b.id()
                ));
            }
        }
    }
    problems
}
