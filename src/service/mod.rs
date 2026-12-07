// The rules of the timetable, as modules of plain functions.
//
// Every check returns Ok(()) when it is fine, or Err(message) when it is not,
// so a list of checks is a list of `check(...)?;` lines.

pub mod classroom_rules;
pub mod classroom_service;
pub mod course_rules;
pub mod course_service;
pub mod department_service;
pub mod schedule_service;
pub mod teacher_rules;
pub mod teacher_service;

pub mod auth;
pub mod auto_scheduler;
pub mod availability_rules;
pub mod choices;
pub mod dashboard;
pub mod hierarchy;
pub mod room_usage;
pub mod workflow;
