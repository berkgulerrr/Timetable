// The automatic timetable (backtracking).
//
// The user says which teacher gives which course. The scheduler then finds a
// day, a time and a room for every hour the course still needs, using
// backtracking:
//
//   1. Cut each course's missing hours into blocks (at most 2 hours by default).
//   2. Take the hardest block first (fewest rooms that could ever fit it).
//   3. Try its possible (day, start, room) places, best ones first:
//      the teacher's preferred hours, then days the course isn't on yet,
//      then the days the students have the fewest lessons.
//   4. Place it with schedule_service::add_entry, so every rule applies
//      exactly as when a person adds the lesson by hand. Then go to the next block.
//   5. If a later block can't be placed anywhere, undo the last choice and try
//      the next place for it ("backtrack").
//
// All of this happens on a copy of the DataStore. The real one only changes
// when every block found a place, so a failed run leaves nothing half done.

use super::{availability_rules, classroom_rules, course_rules, schedule_service, teacher_rules};
use crate::model::{Time, Weekday};
use crate::repository::DataStore;

/// "Teacher `teacher_id` gives course `course_id`"
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    pub course_id: u32,
    pub teacher_id: u32,
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Days lessons may go on, Monday to Friday by default
    pub days: Vec<Weekday>,
    /// First possible start, 09:00 by default
    pub day_start: Time,
    /// Every lesson ends by then, 17:00 by default
    pub day_end: Time,
    /// Distance between possible start times, 60 by default (09:00, 10:00, ...)
    pub step_minutes: u32,
    /// Longest single lesson, 120 by default. A 3 hour course becomes 2h + 1h.
    pub max_block_minutes: u32,
    /// Safety limit so an impossible timetable can't run for ever
    pub max_attempts: u64,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            days: Weekday::ALL[..5].to_vec(),
            day_start: Time::new(9, 0).expect("valid time"),
            day_end: Time::new(17, 0).expect("valid time"),
            step_minutes: 60,
            max_block_minutes: 120,
            max_attempts: 200_000,
        }
    }
}

/// What a successful run did
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// Ids of the new schedule entries, in the order they were placed
    pub added: Vec<u32>,
    /// How many placements were tried, a rough measure of how hard it was
    pub attempts: u64,
}

/// One lesson the scheduler still has to place
#[derive(Debug, Clone)]
struct Block {
    course_id: u32,
    teacher_id: u32,
    minutes: u32,
    /// Ids of rooms that pass capacity, type, projector and equipment checks
    rooms: Vec<u32>,
}

/// Minutes of the course that are not on the timetable yet
pub fn remaining_minutes(store: &DataStore, course_id: u32) -> u32 {
    match store.find_course(course_id) {
        Some(course) => (course.weekly_hours() * 60)
            .saturating_sub(course_rules::assigned_minutes(store.lessons_of_course(course_id), course_id)),
        None => 0,
    }
}

/// Fills the missing hours of the requested courses.
/// Ok with what was added, or Err with the reason; on Err `store` is unchanged.
pub fn auto_schedule(
    store: &mut DataStore,
    requests: &[Request],
    options: &Options,
) -> Result<Outcome, String> {
    check_options(options)?;
    let blocks = build_blocks(store, requests, options)?;

    let mut work = store.clone();
    let mut search = Search {
        options,
        attempts: 0,
        added: Vec::new(),
        deepest: 0,
    };
    if search.place(&mut work, &blocks, 0)? {
        let outcome = Outcome {
            added: search.added,
            attempts: search.attempts,
        };
        *store = work; // keep the copy only now that everything fitted
        return Ok(outcome);
    }

    let stuck = &blocks[search.deepest];
    let code = store
        .find_course(stuck.course_id)
        .map_or("?".to_string(), |c| c.code().to_string());
    Err(format!(
        "No complete timetable exists with these settings: a {} minute lesson of {code} with teacher [{}] could not be placed. Try more days, longer days or another teacher.",
        stuck.minutes, stuck.teacher_id
    ))
}

fn check_options(options: &Options) -> Result<(), String> {
    if options.days.is_empty() {
        return Err("At least one day is needed.".to_string());
    }
    if options.day_end <= options.day_start {
        return Err("The day must end after it starts.".to_string());
    }
    if options.step_minutes == 0 || options.max_block_minutes == 0 {
        return Err("Step and block length must be positive.".to_string());
    }
    Ok(())
}

/// Checks the requests and cuts them into blocks, hardest first
fn build_blocks(
    store: &DataStore,
    requests: &[Request],
    options: &Options,
) -> Result<Vec<Block>, String> {
    let mut blocks = Vec::new();
    // minutes each teacher would get, to catch an impossible weekly limit early
    let mut new_load: Vec<(u32, u32)> = Vec::new();

    for (i, request) in requests.iter().enumerate() {
        let course = store
            .find_course(request.course_id)
            .ok_or_else(|| format!("Course with the id [{}] was not found.", request.course_id))?;
        store
            .find_teacher(request.teacher_id)
            .ok_or_else(|| format!("Teacher with the id [{}] was not found.", request.teacher_id))?;
        if requests[..i].iter().any(|r| r.course_id == request.course_id) {
            return Err(format!(
                "Course {} is requested twice; give each course one teacher.",
                course.code()
            ));
        }

        let mut left = remaining_minutes(store, course.id());
        if left == 0 {
            continue; // already fully on the timetable
        }

        let rooms = suitable_rooms(store, course.id());
        if rooms.is_empty() {
            return Err(format!(
                "No classroom fits course {} (capacity, room type, projector or equipment).",
                course.code()
            ));
        }

        match new_load.iter_mut().find(|(t, _)| *t == request.teacher_id) {
            Some((_, minutes)) => *minutes += left,
            None => new_load.push((request.teacher_id, left)),
        }

        let longest = options
            .max_block_minutes
            .min(options.day_start.minutes_until(options.day_end) as u32);
        while left > 0 {
            let minutes = left.min(longest);
            blocks.push(Block {
                course_id: course.id(),
                teacher_id: request.teacher_id,
                minutes,
                rooms: rooms.clone(),
            });
            left -= minutes;
        }
    }

    for (teacher_id, minutes) in new_load {
        let teacher = store.find_teacher(teacher_id).expect("checked above");
        let total = teacher_rules::assigned_minutes(store.lessons_of_teacher(teacher_id), teacher_id) + minutes;
        if total > teacher.max_weekly_hours() * 60 {
            return Err(format!(
                "Weekly hour limit: {} would need {}h {}m but the limit is {} hours.",
                teacher.full_name(),
                total / 60,
                total % 60,
                teacher.max_weekly_hours()
            ));
        }
    }

    // Fewest possible rooms first, then the longest lessons: the blocks most
    // likely to get stuck are placed while the timetable is still empty.
    blocks.sort_by_key(|b| (b.rooms.len(), std::cmp::Reverse(b.minutes), b.course_id));
    Ok(blocks)
}

/// Rooms that could ever hold the course, smallest first so big rooms stay free
fn suitable_rooms(store: &DataStore, course_id: u32) -> Vec<u32> {
    let course = store.find_course(course_id).expect("caller checked");
    let mut rooms: Vec<_> = store
        .classrooms()
        .iter()
        .filter(|room| classroom_rules::is_suitable(room, course))
        .collect();
    rooms.sort_by_key(|room| (room.capacity(), room.id()));
    rooms.iter().map(|room| room.id()).collect()
}

/// State of one backtracking run
struct Search<'a> {
    options: &'a Options,
    attempts: u64,
    added: Vec<u32>,
    /// Furthest block reached, used to say which one got stuck
    deepest: usize,
}

impl Search<'_> {
    /// Places blocks[index..]. Ok(true) when all fit, Ok(false) when this
    /// branch is a dead end, Err when the attempt limit was hit.
    fn place(&mut self, work: &mut DataStore, blocks: &[Block], index: usize) -> Result<bool, String> {
        if index == blocks.len() {
            return Ok(true);
        }
        self.deepest = self.deepest.max(index);
        let block = &blocks[index];

        for (day, start, end) in self.candidate_times(work, block) {
            for &room in &block.rooms {
                if classroom_rules::check_classroom_free(work.lessons_in_room_on(room, day), room, day, start, end).is_err() {
                    continue;
                }
                self.attempts += 1;
                if self.attempts > self.options.max_attempts {
                    return Err(format!(
                        "Gave up after {} attempts. Try fewer courses at once or more days.",
                        self.options.max_attempts
                    ));
                }

                let id = work.next_schedule_entry_id();
                let placed = schedule_service::add_entry(
                    work,
                    block.course_id,
                    block.teacher_id,
                    room,
                    day,
                    start,
                    end,
                );
                if placed.is_err() {
                    continue;
                }
                self.added.push(id);
                if self.place(work, blocks, index + 1)? {
                    return Ok(true);
                }
                // dead end further down: undo this choice and try the next one
                self.added.pop();
                schedule_service::remove_entry(work, id).expect("entry was just added");
            }
        }
        Ok(false)
    }

    /// Every (day, start, end) where the teacher and the student group are
    /// free and the teacher is available, best first
    fn candidate_times(&self, work: &DataStore, block: &Block) -> Vec<(Weekday, Time, Time)> {
        let course = work.find_course(block.course_id).expect("checked");
        let blocks = work.availability_of(block.teacher_id);
        let mut found = Vec::new();

        for &day in &self.options.days {
            // only the lessons that can clash: the teacher's and the
            // students' lessons that day, straight from the store's index
            let teacher_lessons = work.lessons_of_teacher_on(block.teacher_id, day);
            let group_lessons =
                work.lessons_of_group_on(course.department_id(), course.class_year(), course.program_id(), day);
            // how busy the students already are that day, to spread the week
            let group_minutes: u32 = group_lessons.clone().map(|e| e.length_in_minutes()).sum();
            let course_already_that_day = work.lessons_of_course(block.course_id).any(|e| e.day() == day);
            let mut start = self.options.day_start;
            while let Some(end) = start.add_minutes(block.minutes) {
                if end > self.options.day_end {
                    break;
                }
                let free = teacher_rules::check_teacher_free(teacher_lessons.clone(), block.teacher_id, day, start, end).is_ok()
                    && course_rules::check_student_group_free(group_lessons.clone(), course, day, start, end).is_ok()
                    && availability_rules::check_teacher_available(blocks.iter().copied(), block.teacher_id, day, start, end).is_ok();
                if free {
                    let preferred = availability_rules::preferred_minutes(
                        blocks.iter().copied(),
                        block.teacher_id,
                        day,
                        start,
                        end,
                    );
                    found.push((preferred, course_already_that_day, group_minutes, day, start, end));
                }
                match start.add_minutes(self.options.step_minutes) {
                    Some(next) => start = next,
                    None => break,
                }
            }
        }

        // preferred hours first, then a day the course isn't on yet, then the
        // day the students are least busy, then earlier in the week and day
        found.sort_by_key(|&(preferred, same_day, group_minutes, day, start, _)| {
            (std::cmp::Reverse(preferred), same_day, group_minutes, day, start)
        });
        found
            .into_iter()
            .map(|(_, _, _, day, start, end)| (day, start, end))
            .collect()
    }
}
