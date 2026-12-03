// A lesson that belongs to one department and one class year, and
// optionally to one program of that department.

use std::fmt;

use super::equipment::normalize;
use super::{Equipment, RoomType, check_at_least, check_range, non_blank};

#[derive(Debug, Clone, PartialEq)]
pub struct Course {
    id: u32,
    code: String,
    name: String,
    department_id: u32,
    class_year: u32,
    student_count: u32,
    weekly_hours: u32,
    required_room_type: RoomType,
    projector_required: bool,
    /// What the room must have besides a projector
    required_equipment: Vec<Equipment>,
    /// None: the course is for every program of the department
    program_id: Option<u32>,
}

impl Course {
    pub const MIN_ID: u32 = 1;
    pub const MIN_DEPARTMENT_ID: u32 = 1;
    pub const MIN_CLASS_YEAR: u32 = 1;
    pub const MAX_CLASS_YEAR: u32 = 4;
    pub const MIN_STUDENT_COUNT: u32 = 1;
    pub const MAX_STUDENT_COUNT: u32 = 500;
    pub const MIN_WEEKLY_HOURS: u32 = 1;
    pub const MAX_WEEKLY_HOURS: u32 = 12;

    /// Creates a course, rejects blank fields and numbers outside the allowed ranges.
    // Clippy warns above 7 arguments; each one is a required field.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u32,
        code: &str,
        name: &str,
        department_id: u32,
        class_year: u32,
        student_count: u32,
        weekly_hours: u32,
        required_room_type: RoomType,
        projector_required: bool,
    ) -> Result<Course, String> {
        check_at_least(id, Self::MIN_ID, "id")?;
        let code = clean_code(code)?;
        let name = clean_name(name)?;
        check_department_id(department_id)?;
        check_class_year(class_year)?;
        check_student_count(student_count)?;
        check_weekly_hours(weekly_hours)?;
        Ok(Course {
            id,
            code,
            name,
            department_id,
            class_year,
            student_count,
            weekly_hours,
            required_room_type,
            projector_required,
            required_equipment: Vec::new(),
            program_id: None,
        })
    }

    /// Puts the course in one program of its department, builder style.
    /// Whether the program exists and is in that department is checked by
    /// the DataStore.
    pub fn in_program(mut self, program_id: Option<u32>) -> Course {
        self.set_program_id(program_id);
        self
    }

    pub fn program_id(&self) -> Option<u32> {
        self.program_id
    }

    /// 0 counts as "no program"
    pub fn set_program_id(&mut self, program_id: Option<u32>) {
        self.program_id = program_id.filter(|id| *id > 0);
    }

    /// Adds the required equipment, builder style:
    /// `Course::new(...)?.with_required_equipment(&[Equipment::Smartboard])`
    pub fn with_required_equipment(mut self, equipment: &[Equipment]) -> Course {
        self.required_equipment = normalize(equipment);
        self
    }

    // Getters
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn department_id(&self) -> u32 {
        self.department_id
    }

    pub fn class_year(&self) -> u32 {
        self.class_year
    }

    pub fn student_count(&self) -> u32 {
        self.student_count
    }

    pub fn weekly_hours(&self) -> u32 {
        self.weekly_hours
    }

    pub fn required_room_type(&self) -> RoomType {
        self.required_room_type
    }

    pub fn projector_required(&self) -> bool {
        self.projector_required
    }

    pub fn required_equipment(&self) -> &[Equipment] {
        &self.required_equipment
    }

    // Setters
    pub fn set_code(&mut self, code: &str) -> Result<(), String> {
        self.code = clean_code(code)?;
        Ok(())
    }

    pub fn set_name(&mut self, name: &str) -> Result<(), String> {
        self.name = clean_name(name)?;
        Ok(())
    }

    pub fn set_department_id(&mut self, department_id: u32) -> Result<(), String> {
        check_department_id(department_id)?;
        self.department_id = department_id;
        Ok(())
    }

    pub fn set_class_year(&mut self, class_year: u32) -> Result<(), String> {
        check_class_year(class_year)?;
        self.class_year = class_year;
        Ok(())
    }

    pub fn set_student_count(&mut self, student_count: u32) -> Result<(), String> {
        check_student_count(student_count)?;
        self.student_count = student_count;
        Ok(())
    }

    pub fn set_weekly_hours(&mut self, weekly_hours: u32) -> Result<(), String> {
        check_weekly_hours(weekly_hours)?;
        self.weekly_hours = weekly_hours;
        Ok(())
    }

    pub fn set_required_room_type(&mut self, required_room_type: RoomType) {
        self.required_room_type = required_room_type;
    }

    pub fn set_projector_required(&mut self, projector_required: bool) {
        self.projector_required = projector_required;
    }

    pub fn set_required_equipment(&mut self, equipment: &[Equipment]) {
        self.required_equipment = normalize(equipment);
    }
}

fn clean_code(code: &str) -> Result<String, String> {
    non_blank(code, "course code cannot be blank.")
}

fn clean_name(name: &str) -> Result<String, String> {
    non_blank(name, "course name cannot be blank.")
}

fn check_department_id(department_id: u32) -> Result<(), String> {
    check_at_least(department_id, Course::MIN_DEPARTMENT_ID, "departmentId")
}

fn check_class_year(class_year: u32) -> Result<(), String> {
    check_range(
        class_year,
        Course::MIN_CLASS_YEAR,
        Course::MAX_CLASS_YEAR,
        "classYear",
    )
}

fn check_student_count(student_count: u32) -> Result<(), String> {
    check_range(
        student_count,
        Course::MIN_STUDENT_COUNT,
        Course::MAX_STUDENT_COUNT,
        "studentCount",
    )
}

fn check_weekly_hours(weekly_hours: u32) -> Result<(), String> {
    check_range(
        weekly_hours,
        Course::MIN_WEEKLY_HOURS,
        Course::MAX_WEEKLY_HOURS,
        "weeklyHours",
    )
}

impl fmt::Display for Course {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} - {} | Bolum: {} / {}. sinif | Ogrenci: {} | {} saat/hafta | {} | Projeksiyon: {}",
            self.id,
            self.code,
            self.name,
            self.department_id,
            self.class_year,
            self.student_count,
            self.weekly_hours,
            self.required_room_type.label(),
            if self.projector_required {
                "gerekli"
            } else {
                "gerekmiyor"
            }
        )?;
        if !self.required_equipment.is_empty() {
            write!(
                f,
                " | Gerekli donanim: {}",
                Equipment::labels(&self.required_equipment)
            )?;
        }
        Ok(())
    }
}
