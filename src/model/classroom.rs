// Ported from Classroom.java (owner: Baris)
// A room a lesson can be given in.

use std::fmt;

use super::equipment::normalize;
use super::{Equipment, RoomType, check_at_least, check_range, non_blank};

#[derive(Debug, Clone, PartialEq)]
pub struct Classroom {
    id: u32,
    code: String,
    building_name: String,
    floor: i32, // i32 because basements are negative floors
    capacity: u32,
    room_type: RoomType, // can't be null, so Java's "room type is required" check is gone
    has_projector: bool,
    /// New after v1.0: everything besides the projector. Sorted, no repeats.
    equipment: Vec<Equipment>,
}

impl Classroom {
    pub const MIN_ID: u32 = 1;
    pub const MIN_CAPACITY: u32 = 1;
    pub const MAX_CAPACITY: u32 = 500;
    pub const MIN_FLOOR: i32 = -2;
    pub const MAX_FLOOR: i32 = 20;

    /// Creates a classroom, rejects blank fields and invalid numbers
    pub fn new(
        id: u32,
        code: &str,
        building_name: &str,
        floor: i32,
        capacity: u32,
        room_type: RoomType,
        has_projector: bool,
    ) -> Result<Classroom, String> {
        check_at_least(id, Self::MIN_ID, "id")?;
        let code = clean_code(code)?;
        let building_name = clean_building(building_name)?;
        check_floor(floor)?;
        check_capacity(capacity)?;
        Ok(Classroom {
            id,
            code,
            building_name,
            floor,
            capacity,
            room_type,
            has_projector,
            equipment: Vec::new(),
        })
    }

    /// Adds the extra equipment, builder style:
    /// `Classroom::new(...)?.with_equipment(&[Equipment::Smartboard])`.
    /// `new` keeps its v1.0 arguments, so older code still compiles.
    pub fn with_equipment(mut self, equipment: &[Equipment]) -> Classroom {
        self.equipment = normalize(equipment);
        self
    }

    // Getters
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn building_name(&self) -> &str {
        &self.building_name
    }

    pub fn floor(&self) -> i32 {
        self.floor
    }

    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    pub fn room_type(&self) -> RoomType {
        self.room_type
    }

    pub fn has_projector(&self) -> bool {
        self.has_projector
    }

    pub fn equipment(&self) -> &[Equipment] {
        &self.equipment
    }

    pub fn has_equipment(&self, item: Equipment) -> bool {
        self.equipment.contains(&item)
    }

    // Setters
    pub fn set_code(&mut self, code: &str) -> Result<(), String> {
        self.code = clean_code(code)?;
        Ok(())
    }

    pub fn set_building_name(&mut self, building_name: &str) -> Result<(), String> {
        self.building_name = clean_building(building_name)?;
        Ok(())
    }

    pub fn set_floor(&mut self, floor: i32) -> Result<(), String> {
        check_floor(floor)?;
        self.floor = floor;
        Ok(())
    }

    pub fn set_capacity(&mut self, capacity: u32) -> Result<(), String> {
        check_capacity(capacity)?;
        self.capacity = capacity;
        Ok(())
    }

    // Can't fail any more, so no Result
    pub fn set_room_type(&mut self, room_type: RoomType) {
        self.room_type = room_type;
    }

    pub fn set_has_projector(&mut self, has_projector: bool) {
        self.has_projector = has_projector;
    }

    pub fn set_equipment(&mut self, equipment: &[Equipment]) {
        self.equipment = normalize(equipment);
    }
}

fn clean_code(code: &str) -> Result<String, String> {
    non_blank(code, "classroom code cannot be blank.")
}

fn clean_building(building_name: &str) -> Result<String, String> {
    non_blank(building_name, "building name cannot be blank.")
}

fn check_floor(floor: i32) -> Result<(), String> {
    check_range(floor, Classroom::MIN_FLOOR, Classroom::MAX_FLOOR, "floor")
}

fn check_capacity(capacity: u32) -> Result<(), String> {
    check_range(
        capacity,
        Classroom::MIN_CAPACITY,
        Classroom::MAX_CAPACITY,
        "capacity",
    )
}

impl fmt::Display for Classroom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} | {} kat {} | {} | Kapasite: {} | Projeksiyon: {}",
            self.id,
            self.code,
            self.building_name,
            self.floor,
            self.room_type.label(),
            self.capacity,
            if self.has_projector { "var" } else { "yok" } // `if` is an expression, like ?:
        )?;
        if !self.equipment.is_empty() {
            write!(f, " | Donanim: {}", Equipment::labels(&self.equipment))?;
        }
        Ok(())
    }
}
