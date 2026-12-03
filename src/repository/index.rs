// Lookups that don't walk the whole list.
//
// With a few hundred records a linear search is instant, but a university has
// thousands of teachers and tens of thousands of lessons, and the scheduler
// asks "is this teacher free then?" millions of times. So the DataStore keeps
// these maps next to its lists and updates them on every change:
//   - each record's position in its Vec, by id, and the ids in order (so the
//     smallest free id is a binary search instead of a scan)
//   - the lessons of each teacher, classroom and student group per day, and
//     the lessons of each course
// The maps hold ids, not references, so they stay valid when a Vec grows.

use std::collections::HashMap;

use crate::model::{ScheduleEntry, Weekday};

/// Where each record of one kind sits in its Vec
#[derive(Debug, Default, Clone)]
pub(super) struct Ids {
    position: HashMap<u32, usize>,
    /// Every id in increasing order (ids start at 1)
    sorted: Vec<u32>,
}

impl Ids {
    /// From the records in their Vec order
    pub fn of(ids: impl Iterator<Item = u32>) -> Ids {
        let mut index = Ids::default();
        for (position, id) in ids.enumerate() {
            index.position.insert(id, position);
            if id > 0 {
                index.sorted.push(id);
            }
        }
        index.sorted.sort_unstable();
        index.sorted.dedup();
        index
    }

    pub fn position(&self, id: u32) -> Option<usize> {
        self.position.get(&id).copied()
    }

    /// A record with this id was pushed to the end of the Vec
    pub fn pushed(&mut self, id: u32, position: usize) {
        self.position.insert(id, position);
        if id > 0
            && let Err(at) = self.sorted.binary_search(&id)
        {
            self.sorted.insert(at, id);
        }
    }

    /// The last record of the Vec, with this id, was taken off
    pub fn popped(&mut self, id: u32) {
        self.position.remove(&id);
        if let Ok(at) = self.sorted.binary_search(&id) {
            self.sorted.remove(at);
        }
    }

    /// The smallest id from 1 up that no record uses.
    /// The ids are unique and start at 1, so sorted[i] >= i + 1 and the first
    /// gap is the first i where sorted[i] > i + 1: a binary search finds it.
    pub fn smallest_free(&self) -> u32 {
        let (mut low, mut high) = (0, self.sorted.len());
        while low < high {
            let middle = (low + high) / 2;
            if self.sorted[middle] as usize == middle + 1 {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low as u32 + 1
    }
}

/// The lessons of the timetable grouped the ways the rules ask for them.
/// Each list holds lesson ids in the order the lessons were added.
#[derive(Debug, Default, Clone)]
pub(super) struct ScheduleIndex {
    pub ids: Ids,
    by_teacher: HashMap<(u32, Weekday), Vec<u32>>,
    by_room: HashMap<(u32, Weekday), Vec<u32>>,
    /// department, class year, day: every program of the year together
    by_group: HashMap<(u32, u32, Weekday), Vec<u32>>,
    by_course: HashMap<u32, Vec<u32>>,
}

impl ScheduleIndex {
    /// `entry` was pushed to the end of the timetable at `position`
    pub fn add(&mut self, entry: &ScheduleEntry, position: usize) {
        let id = entry.id();
        self.ids.pushed(id, position);
        let day = entry.day();
        self.by_teacher.entry((entry.teacher_id(), day)).or_default().push(id);
        self.by_room.entry((entry.classroom_id(), day)).or_default().push(id);
        self.by_group
            .entry((entry.department_id(), entry.class_year(), day))
            .or_default()
            .push(id);
        self.by_course.entry(entry.course_id()).or_default().push(id);
    }

    /// Forgets `entry` in the groups. The caller fixes the positions.
    pub fn remove(&mut self, entry: &ScheduleEntry) {
        let id = entry.id();
        let day = entry.day();
        forget(&mut self.by_teacher, (entry.teacher_id(), day), id);
        forget(&mut self.by_room, (entry.classroom_id(), day), id);
        forget(&mut self.by_group, (entry.department_id(), entry.class_year(), day), id);
        forget(&mut self.by_course, entry.course_id(), id);
    }

    pub fn of_teacher(&self, teacher_id: u32, day: Weekday) -> &[u32] {
        ids_at(&self.by_teacher, &(teacher_id, day))
    }

    pub fn in_room(&self, classroom_id: u32, day: Weekday) -> &[u32] {
        ids_at(&self.by_room, &(classroom_id, day))
    }

    pub fn of_year(&self, department_id: u32, class_year: u32, day: Weekday) -> &[u32] {
        ids_at(&self.by_group, &(department_id, class_year, day))
    }

    pub fn of_course(&self, course_id: u32) -> &[u32] {
        ids_at(&self.by_course, &course_id)
    }
}

fn ids_at<'a, K: std::hash::Hash + Eq>(map: &'a HashMap<K, Vec<u32>>, key: &K) -> &'a [u32] {
    map.get(key).map_or(&[], Vec::as_slice)
}

fn forget<K: std::hash::Hash + Eq>(map: &mut HashMap<K, Vec<u32>>, key: K, id: u32) {
    if let Some(list) = map.get_mut(&key) {
        list.retain(|&other| other != id);
        if list.is_empty() {
            map.remove(&key);
        }
    }
}

/// The availability blocks of each teacher, by block id
#[derive(Debug, Default, Clone)]
pub(super) struct AvailabilityIndex {
    pub ids: Ids,
    by_teacher: HashMap<u32, Vec<u32>>,
}

impl AvailabilityIndex {
    pub fn of(blocks: impl Iterator<Item = (u32, u32)>) -> AvailabilityIndex {
        let mut index = AvailabilityIndex::default();
        let mut ids = Vec::new();
        for (id, teacher_id) in blocks {
            ids.push(id);
            index.by_teacher.entry(teacher_id).or_default().push(id);
        }
        index.ids = Ids::of(ids.into_iter());
        index
    }

    pub fn add(&mut self, id: u32, teacher_id: u32, position: usize) {
        self.ids.pushed(id, position);
        self.by_teacher.entry(teacher_id).or_default().push(id);
    }

    pub fn of_teacher(&self, teacher_id: u32) -> &[u32] {
        ids_at(&self.by_teacher, &teacher_id)
    }
}
