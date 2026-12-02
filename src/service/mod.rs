// Java package: tr.edu.kodkampi.service
//
// Java put static methods in `final` classes with a private constructor so they
// could never be created. Rust doesn't need that trick: a module of plain
// functions is exactly "a bag of static methods".
//
// Every check returns Ok(()) when it is fine, or Err(message) when it is not.
// Java's
//     String problem = check(...);
//     if (problem != null) { return problem; }
// becomes a single `check(...)?;` in Rust.

pub mod classroom_rules;
pub mod classroom_service;
pub mod course_rules;
pub mod course_service;
pub mod department_service;
pub mod schedule_service;
pub mod teacher_rules;
pub mod teacher_service;

// New after v1.0 (plan section 10.1)
pub mod auth;
pub mod auto_scheduler;
pub mod availability_rules;
pub mod workflow;
