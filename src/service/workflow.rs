// The approval process.
//
// Every timetable change made from the menu goes through here:
//   Admin  -> applied at once
//   Editor -> checked now, then queued until an admin approves it
//   Viewer -> refused
// Each step is written to the change history.

use super::schedule_service;
use crate::model::{ChangeRequest, Permission, User};
use crate::repository::DataStore;

/// What happened to a change request
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    /// Done now
    Applied,
    /// Waiting for approval under this pending id
    Pending(u32),
}

/// Applies the change straight away, with every timetable rule
pub fn apply(store: &mut DataStore, request: &ChangeRequest) -> Result<(), String> {
    match *request {
        ChangeRequest::AddEntry {
            course_id,
            teacher_id,
            classroom_id,
            day,
            start,
            end,
        } => schedule_service::add_entry(store, course_id, teacher_id, classroom_id, day, start, end),
        ChangeRequest::RemoveEntry { entry_id } => schedule_service::remove_entry(store, entry_id),
        ChangeRequest::MoveEntry {
            entry_id,
            classroom_id,
            day,
            start,
            end,
        } => schedule_service::move_entry(store, entry_id, classroom_id, day, start, end),
    }
}

/// The entry point the menu uses for "add lesson" and "remove lesson"
pub fn request_change(
    store: &mut DataStore,
    user: &User,
    request: ChangeRequest,
) -> Result<Outcome, String> {
    if user.can(Permission::ChangeScheduleDirectly) {
        apply(store, &request)?;
        store.log(user.username(), &format!("{request}"));
        return Ok(Outcome::Applied);
    }

    user.require(Permission::RequestScheduleChange)?;
    // Try it on a copy first, so an editor hears about a clash now and not
    // only when the admin looks at it.
    apply(&mut store.clone(), &request)?;
    let id = store.add_pending(user.username(), request.clone())?;
    store.log(
        user.username(),
        &format!("requested approval [{id}]: {request}"),
    );
    Ok(Outcome::Pending(id))
}

/// An admin accepts a queued change. If it no longer fits (the timetable
/// changed since it was asked for), it stays in the queue and the Err says why.
pub fn approve(store: &mut DataStore, admin: &User, pending_id: u32) -> Result<(), String> {
    admin.require(Permission::ApproveChanges)?;
    let change = store
        .find_pending(pending_id)
        .ok_or_else(|| format!("Pending change with the id [{pending_id}] was not found."))?
        .clone();
    apply(store, change.request())?;
    store.take_pending(pending_id)?;
    store.log(
        admin.username(),
        &format!(
            "approved [{pending_id}] from {}: {}",
            change.requested_by(),
            change.request()
        ),
    );
    Ok(())
}

/// An admin turns a queued change down
pub fn reject(store: &mut DataStore, admin: &User, pending_id: u32) -> Result<(), String> {
    admin.require(Permission::ApproveChanges)?;
    let change = store.take_pending(pending_id)?;
    store.log(
        admin.username(),
        &format!(
            "rejected [{pending_id}] from {}: {}",
            change.requested_by(),
            change.request()
        ),
    );
    Ok(())
}
