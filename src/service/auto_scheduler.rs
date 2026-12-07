// The automatic timetable.
//
// The user says which teacher gives which course. The scheduler then finds a
// day, a time and a room for every hour the course still needs:
//
//   1. Cut each course's missing hours into blocks. By default a course's
//      hours stay together as one back-to-back block on one day (a 4 hour
//      course becomes Monday 09:00-13:00); otherwise blocks of at most
//      2 hours.
//   2. Take the hardest block first (fewest rooms that could ever fit it).
//   3. Try its possible (day, start, room) places, best ones first: right
//      after or before the course's own lessons when keeping them together,
//      the teacher's preferred hours, a day the course isn't on yet when
//      spreading it, then the days the students have the fewest lessons.
//   4. Place it with schedule_service::add_entry, so every rule applies
//      exactly as when a person adds the lesson by hand. Then go to the next
//      block. If a later block can't be placed anywhere, undo the last choice
//      and try the next place for it ("backtrack").
//
// When no complete timetable is found that way:
//   - a course that didn't fit as one block is split into shorter lessons,
//   - whatever still fits is placed and the rest is reported with the reason
//     (unless `all_or_nothing` is set; then nothing changes).
//
// Lessons already on the timetable stay where they are. With
// `replace_unlocked` the requested courses' unlocked lessons are taken off
// and placed again; locked lessons always stay and the rest is built around
// them.
//
// All of this happens on a copy of the DataStore; the real one only changes
// at the end.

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
    /// Longest single lesson when a course's hours are split, 120 by
    /// default: a 3 hour course becomes 2h + 1h
    pub max_block_minutes: u32,
    /// Keep each course's missing hours together, back to back on one day,
    /// when they fit (true by default). A course that can't be placed that
    /// way is split into lessons of at most `max_block_minutes`.
    pub keep_together: bool,
    /// Keep the result only when every lesson found a place (false by
    /// default: whatever fits is placed and the rest is reported)
    pub all_or_nothing: bool,
    /// Also take the requested courses' lessons that are not locked off the
    /// timetable and place them again (false by default). A rebuild is
    /// always all or nothing, so a course never loses lessons it had.
    pub replace_unlocked: bool,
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
            keep_together: true,
            all_or_nothing: false,
            replace_unlocked: false,
            max_attempts: 200_000,
        }
    }
}

/// What a run did
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// Ids of the new schedule entries
    pub added: Vec<u32>,
    /// Ids of the lessons taken off to be placed again (`replace_unlocked`);
    /// the new lessons may reuse them
    pub removed: Vec<u32>,
    /// What could not be placed, and why. Empty when everything fitted.
    pub failed: Vec<Failure>,
    /// Courses whose hours could not stay together and were split over
    /// several lessons, although `keep_together` was on
    pub split: Vec<u32>,
    /// How many placements were tried, a rough measure of how hard it was
    pub attempts: u64,
}

/// Minutes of a course that found no place
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub course_id: u32,
    pub teacher_id: u32,
    pub minutes: u32,
    pub reason: String,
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

/// Minutes of the course's lessons that are not locked: what a rebuild
/// (`replace_unlocked`) would place again
pub fn unlocked_minutes(store: &DataStore, course_id: u32) -> u32 {
    store
        .lessons_of_course(course_id)
        .filter(|e| !e.is_locked())
        .map(|e| e.length_in_minutes())
        .sum()
}

/// Places the missing hours of the requested courses.
/// Err for a request that can't be right (unknown or repeated course), or,
/// with `all_or_nothing` or `replace_unlocked`, when not everything fits;
/// on Err `store` is unchanged.
pub fn auto_schedule(store: &mut DataStore, requests: &[Request], options: &Options) -> Result<Outcome, String> {
    check_options(options)?;
    let all_or_nothing = options.all_or_nothing || options.replace_unlocked;

    let mut base = store.clone();
    let mut removed = Vec::new();
    if options.replace_unlocked {
        removed = base
            .schedule()
            .iter()
            .filter(|e| !e.is_locked() && requests.iter().any(|r| r.course_id == e.course_id()))
            .map(|e| e.id())
            .collect();
        for id in &removed {
            base.remove_schedule_entry(*id);
        }
    }

    let mut attempts = 0;
    let (blocks, impossible, complete_possible) =
        build_blocks(&base, requests, options, options.keep_together, all_or_nothing)?;

    // 1. everything at once, kept together when asked
    let first = if complete_possible {
        backtrack(&base, &blocks, options, &mut attempts)
    } else {
        Search { found: None, blocks: blocks.clone(), deepest: 0, gave_up: false }
    };
    if let Search { found: Some((work, added)), .. } = first {
        return Ok(finish(store, work, requests, options, added, removed, impossible, attempts));
    }

    // 2. one block after the other; a block that doesn't fit whole is split
    let (work, added, mut failed) = greedy(&base, &blocks, options, &mut attempts);
    if failed.is_empty() && impossible.is_empty() {
        return Ok(finish(store, work, requests, options, added, removed, Vec::new(), attempts));
    }

    // 3. when keeping courses together left something out, everything in
    //    short lessons may still fit
    let mut last = first;
    if options.keep_together && complete_possible {
        let (split_blocks, _, _) = build_blocks(&base, requests, options, false, all_or_nothing)?;
        let second = backtrack(&base, &split_blocks, options, &mut attempts);
        if let Search { found: Some((work, added)), .. } = second {
            return Ok(finish(store, work, requests, options, added, removed, impossible, attempts));
        }
        last = Search { blocks: split_blocks, ..second };
    }

    if all_or_nothing {
        return Err(last.explain(&base, options));
    }
    failed.extend(impossible);
    Ok(finish(store, work, requests, options, added, removed, failed, attempts))
}

/// Keeps the result and says what was done
#[allow(clippy::too_many_arguments)]
fn finish(
    store: &mut DataStore,
    work: DataStore,
    requests: &[Request],
    options: &Options,
    added: Vec<u32>,
    removed: Vec<u32>,
    failed: Vec<Failure>,
    attempts: u64,
) -> Outcome {
    let day_length = options.day_start.minutes_until(options.day_end) as u32;
    let split = if options.keep_together {
        requests
            .iter()
            .map(|r| r.course_id)
            .filter(|course| {
                let new: Vec<_> = work.lessons_of_course(*course).filter(|e| added.contains(&e.id())).collect();
                let minutes: u32 = new.iter().map(|e| e.length_in_minutes()).sum();
                new.len() > 1 && minutes <= day_length
            })
            .collect()
    } else {
        Vec::new()
    };
    *store = work;
    Outcome { added, removed, failed: merge(failed), split, attempts }
}

/// One line per course and reason
fn merge(failed: Vec<Failure>) -> Vec<Failure> {
    let mut merged: Vec<Failure> = Vec::new();
    for f in failed {
        match merged.iter_mut().find(|m| m.course_id == f.course_id && m.reason == f.reason) {
            Some(m) => m.minutes += f.minutes,
            None => merged.push(f),
        }
    }
    merged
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

/// Checks the requests and cuts them into blocks, hardest first. Courses
/// that can never fit (no suitable room) come back as failures, or as Err
/// when the result must be all or nothing.
/// The bool is false when no complete timetable can exist (a teacher would go
/// over the weekly limit), so searching for one can be skipped.
fn build_blocks(
    store: &DataStore,
    requests: &[Request],
    options: &Options,
    together: bool,
    all_or_nothing: bool,
) -> Result<(Vec<Block>, Vec<Failure>, bool), String> {
    let mut blocks = Vec::new();
    let mut impossible = Vec::new();
    // minutes each teacher would get, to catch an impossible weekly limit early
    let mut new_load: Vec<(u32, u32)> = Vec::new();
    let day_length = options.day_start.minutes_until(options.day_end) as u32;
    let longest = if together { day_length } else { options.max_block_minutes.min(day_length) };

    for (i, request) in requests.iter().enumerate() {
        let course = store
            .find_course(request.course_id)
            .ok_or_else(|| format!("Course with the id [{}] was not found.", request.course_id))?;
        store
            .find_teacher(request.teacher_id)
            .ok_or_else(|| format!("Teacher with the id [{}] was not found.", request.teacher_id))?;
        if requests[..i].iter().any(|r| r.course_id == request.course_id) {
            return Err(format!("Course {} is requested twice; give each course one teacher.", course.code()));
        }

        let mut left = remaining_minutes(store, course.id());
        if left == 0 {
            continue; // already fully on the timetable
        }

        let rooms = suitable_rooms(store, course.id());
        if rooms.is_empty() {
            let reason = format!(
                "No classroom fits course {} (capacity, room type, projector or equipment).",
                course.code()
            );
            if all_or_nothing {
                return Err(reason);
            }
            impossible.push(Failure { course_id: course.id(), teacher_id: request.teacher_id, minutes: left, reason });
            continue;
        }

        match new_load.iter_mut().find(|(t, _)| *t == request.teacher_id) {
            Some((_, minutes)) => *minutes += left,
            None => new_load.push((request.teacher_id, left)),
        }

        while left > 0 {
            let minutes = left.min(longest);
            blocks.push(Block { course_id: course.id(), teacher_id: request.teacher_id, minutes, rooms: rooms.clone() });
            left -= minutes;
        }
    }

    // Over the limit no complete timetable exists; when part of one is
    // welcome, the teacher's lessons are placed until the limit is reached.
    let mut complete_possible = true;
    for (teacher_id, minutes) in new_load {
        let teacher = store.find_teacher(teacher_id).expect("checked above");
        let total = teacher_rules::assigned_minutes(store.lessons_of_teacher(teacher_id), teacher_id) + minutes;
        if total > teacher.max_weekly_hours() * 60 {
            complete_possible = false;
            if all_or_nothing {
                return Err(format!(
                    "Weekly hour limit: {} would need {}h {}m but the limit is {} hours.",
                    teacher.full_name(),
                    total / 60,
                    total % 60,
                    teacher.max_weekly_hours()
                ));
            }
        }
    }

    // Fewest possible rooms first, then the longest lessons: the blocks most
    // likely to get stuck are placed while the timetable is still empty.
    blocks.sort_by_key(|b| (b.rooms.len(), std::cmp::Reverse(b.minutes), b.course_id));
    Ok((blocks, impossible, complete_possible))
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

/// The result of one backtracking run
struct Search {
    /// The finished copy and the new lesson ids, when every block fitted
    found: Option<(DataStore, Vec<u32>)>,
    blocks: Vec<Block>,
    /// Furthest block reached, used to say which one got stuck
    deepest: usize,
    /// The attempt limit was hit
    gave_up: bool,
}

impl Search {
    /// Why no complete timetable was found
    fn explain(&self, store: &DataStore, options: &Options) -> String {
        if self.gave_up {
            return format!("Gave up after {} attempts. Try fewer courses at once or more days.", options.max_attempts);
        }
        let Some(stuck) = self.blocks.get(self.deepest) else {
            return "No complete timetable exists with these settings.".to_string();
        };
        let code = store.find_course(stuck.course_id).map_or("?".to_string(), |c| c.code().to_string());
        format!(
            "No complete timetable exists with these settings: a {} minute lesson of {code} with teacher [{}] could not be placed. Try more days, longer days or another teacher.",
            stuck.minutes, stuck.teacher_id
        )
    }
}

/// Tries to place every block, backtracking out of dead ends
fn backtrack(base: &DataStore, blocks: &[Block], options: &Options, attempts: &mut u64) -> Search {
    let mut work = base.clone();
    let mut run = Backtrack { options, attempts: 0, added: Vec::new(), deepest: 0 };
    let result = run.place(&mut work, blocks, 0);
    *attempts += run.attempts;
    Search {
        found: matches!(result, Ok(true)).then(|| (work, run.added)),
        blocks: blocks.to_vec(),
        deepest: run.deepest,
        gave_up: result.is_err(),
    }
}

/// State of one backtracking run
struct Backtrack<'a> {
    options: &'a Options,
    attempts: u64,
    added: Vec<u32>,
    deepest: usize,
}

/// The attempt limit was hit
struct GaveUp;

impl Backtrack<'_> {
    /// Places blocks[index..]. Ok(true) when all fit, Ok(false) when this
    /// branch is a dead end.
    fn place(&mut self, work: &mut DataStore, blocks: &[Block], index: usize) -> Result<bool, GaveUp> {
        if index == blocks.len() {
            return Ok(true);
        }
        self.deepest = self.deepest.max(index);
        let block = &blocks[index];

        for (day, start, end) in candidate_times(work, block, self.options) {
            for &room in &block.rooms {
                if classroom_rules::check_classroom_free(work.lessons_in_room_on(room, day), room, day, start, end).is_err() {
                    continue;
                }
                self.attempts += 1;
                if self.attempts > self.options.max_attempts {
                    return Err(GaveUp);
                }
                let id = work.next_schedule_entry_id();
                if schedule_service::add_entry(work, block.course_id, block.teacher_id, room, day, start, end).is_err() {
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
}

/// Places the blocks one after the other at their best free place, without
/// going back. A block that doesn't fit whole is split into lessons of at
/// most `max_block_minutes`; what still doesn't fit is reported.
fn greedy(base: &DataStore, blocks: &[Block], options: &Options, attempts: &mut u64) -> (DataStore, Vec<u32>, Vec<Failure>) {
    let mut work = base.clone();
    let mut added = Vec::new();
    let mut failed = Vec::new();
    for block in blocks {
        if let Some(id) = place_one(&mut work, block, options, attempts) {
            added.push(id);
            continue;
        }
        let pieces = if block.minutes > options.max_block_minutes {
            split(block, options.max_block_minutes)
        } else {
            vec![block.clone()]
        };
        for piece in pieces {
            match place_one(&mut work, &piece, options, attempts) {
                Some(id) => added.push(id),
                None => failed.push(Failure {
                    course_id: piece.course_id,
                    teacher_id: piece.teacher_id,
                    minutes: piece.minutes,
                    reason: why_not(&work, &piece, options),
                }),
            }
        }
    }
    (work, added, failed)
}

/// The first place where the block fits, best first; the new lesson's id
fn place_one(work: &mut DataStore, block: &Block, options: &Options, attempts: &mut u64) -> Option<u32> {
    for (day, start, end) in candidate_times(work, block, options) {
        for &room in &block.rooms {
            if classroom_rules::check_classroom_free(work.lessons_in_room_on(room, day), room, day, start, end).is_err() {
                continue;
            }
            *attempts += 1;
            let id = work.next_schedule_entry_id();
            if schedule_service::add_entry(work, block.course_id, block.teacher_id, room, day, start, end).is_ok() {
                return Some(id);
            }
        }
    }
    None
}

/// A block cut into lessons of at most `longest` minutes
fn split(block: &Block, longest: u32) -> Vec<Block> {
    let mut pieces = Vec::new();
    let mut left = block.minutes;
    while left > 0 {
        let minutes = left.min(longest);
        pieces.push(Block { minutes, ..block.clone() });
        left -= minutes;
    }
    pieces
}

/// Why a block found no place, in the order a person would check
fn why_not(work: &DataStore, block: &Block, options: &Options) -> String {
    if let Some(teacher) = work.find_teacher(block.teacher_id) {
        let used = teacher_rules::assigned_minutes(work.lessons_of_teacher(block.teacher_id), block.teacher_id);
        if used + block.minutes > teacher.max_weekly_hours() * 60 {
            return format!(
                "{} would go over the weekly limit of {} hours.",
                teacher.full_name(),
                teacher.max_weekly_hours()
            );
        }
    }
    let length = hours(block.minutes);
    if candidate_times(work, block, options).is_empty() {
        format!(
            "The teacher and the students have no common free {length} on the chosen days and hours (busy, unavailable, or the day is too short)."
        )
    } else {
        format!("Every suitable classroom is taken whenever the teacher and the students are both free for {length}.")
    }
}

/// "2h" or "1h 30m"
pub fn hours(minutes: u32) -> String {
    match minutes % 60 {
        0 => format!("{}h", minutes / 60),
        m => format!("{}h {m}m", minutes / 60),
    }
}

/// Every (day, start, end) where the teacher and the student group are free
/// and the teacher is available, best first
fn candidate_times(work: &DataStore, block: &Block, options: &Options) -> Vec<(Weekday, Time, Time)> {
    let course = work.find_course(block.course_id).expect("checked");
    let availability = work.availability_of(block.teacher_id);
    let mut found = Vec::new();

    for &day in &options.days {
        // only the lessons that can clash: the teacher's and the students'
        // lessons that day, straight from the store's index
        let teacher_lessons = work.lessons_of_teacher_on(block.teacher_id, day);
        let group_lessons = work.lessons_of_group_on(course.department_id(), course.class_year(), course.program_id(), day);
        // how busy the students already are that day, to spread the week
        let group_minutes: u32 = group_lessons.clone().map(|e| e.length_in_minutes()).sum();
        let own: Vec<(Time, Time)> = work
            .lessons_of_course(block.course_id)
            .filter(|e| e.day() == day)
            .map(|e| (e.start_time(), e.end_time()))
            .collect();
        let mut start = options.day_start;
        while let Some(end) = start.add_minutes(block.minutes) {
            if end > options.day_end {
                break;
            }
            let free = teacher_rules::check_teacher_free(teacher_lessons.clone(), block.teacher_id, day, start, end).is_ok()
                && course_rules::check_student_group_free(group_lessons.clone(), course, day, start, end).is_ok()
                && availability_rules::check_teacher_available(availability.iter().copied(), block.teacher_id, day, start, end).is_ok();
            if free {
                let preferred = availability_rules::preferred_minutes(availability.iter().copied(), block.teacher_id, day, start, end);
                let unwanted = u32::MAX - preferred;
                // 0 is best: back to back with the course's own lesson when
                // keeping it together, a day the course isn't on when spreading
                let fit = if options.keep_together {
                    if own.iter().any(|&(s, e)| e == start || s == end) {
                        0
                    } else if own.is_empty() {
                        1
                    } else {
                        2
                    }
                } else {
                    u32::from(!own.is_empty())
                };
                let rank = if options.keep_together { (fit, unwanted) } else { (unwanted, fit) };
                found.push((rank, group_minutes, day, start, end));
            }
            match start.add_minutes(options.step_minutes) {
                Some(next) => start = next,
                None => break,
            }
        }
    }

    // then the day the students are least busy, then earlier in the week and day
    found.sort_by_key(|&(rank, group_minutes, day, start, _)| (rank, group_minutes, day, start));
    found.into_iter().map(|(_, _, day, start, end)| (day, start, end)).collect()
}
