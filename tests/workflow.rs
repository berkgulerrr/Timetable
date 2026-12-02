// New after v1.0: roles, change history and the approval process
// (plan section 10.1).

mod common;

use common::{at, sample_store};
use timetable::model::{ChangeRequest, Permission, Role, User, Weekday, format_utc};
use timetable::repository::DataStore;
use timetable::service::schedule_service::add_entry;
use timetable::service::workflow::{Outcome, approve, reject, request_change};

fn user(name: &str, role: Role) -> User {
    User::new(name, role).unwrap()
}

fn lesson(course_id: u32, teacher_id: u32, classroom_id: u32, start: u16, end: u16) -> ChangeRequest {
    ChangeRequest::AddEntry {
        course_id,
        teacher_id,
        classroom_id,
        day: Weekday::Monday,
        start: at(start),
        end: at(end),
    }
}

fn history_text(store: &DataStore) -> String {
    store
        .history()
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn permissions_by_role() {
    let admin = user("admin", Role::Admin);
    let editor = user("editor", Role::Editor);
    let viewer = user("viewer", Role::Viewer);

    assert!(admin.can(Permission::ApproveChanges) && admin.can(Permission::LoadData));
    assert!(editor.can(Permission::ManageRecords) && editor.can(Permission::RequestScheduleChange));
    assert!(!editor.can(Permission::ChangeScheduleDirectly) && !editor.can(Permission::ApproveChanges));
    assert!(!editor.can(Permission::LoadData) && !editor.can(Permission::ManageUsers));
    assert!(!viewer.can(Permission::ManageRecords) && !viewer.can(Permission::RequestScheduleChange));
    assert!(viewer.require(Permission::SaveData).unwrap_err().starts_with("Permission denied"));
}

#[test]
fn usernames_are_cleaned_and_checked() {
    assert_eq!(user("  Admin ", Role::Admin).username(), "admin");
    assert!(User::new("two words", Role::Viewer).is_err());
    assert!(User::new("   ", Role::Viewer).is_err());
    assert_eq!(Role::parse("2"), Some(Role::Editor));
    assert_eq!(Role::parse("viewer"), Some(Role::Viewer));
}

#[test]
fn the_last_admin_stays() {
    let mut store = DataStore::new();
    store.add_user(user("admin", Role::Admin)).unwrap();
    store.add_user(user("ayse", Role::Editor)).unwrap();
    assert!(store.add_user(user("AYSE", Role::Viewer)).is_err(), "names are unique, any case");
    assert!(store.find_user("Ayse").is_some());

    assert!(store.remove_user("admin").is_err(), "last admin");
    store.add_user(user("root", Role::Admin)).unwrap();
    assert!(store.remove_user("admin").is_ok(), "another admin is left");
    assert!(store.remove_user("nobody").is_err());
}

#[test]
fn admin_changes_apply_at_once() {
    let mut store = sample_store();
    let admin = user("admin", Role::Admin);

    assert_eq!(request_change(&mut store, &admin, lesson(1, 1, 1, 10, 12)), Ok(Outcome::Applied));
    assert_eq!(store.schedule().len(), 1);
    assert_eq!(
        request_change(&mut store, &admin, ChangeRequest::RemoveEntry { entry_id: 1 }),
        Ok(Outcome::Applied)
    );
    assert!(store.schedule().is_empty());
    assert_eq!(store.history().len(), 2, "both changes are in the history");
    assert!(store.pending().is_empty());
}

#[test]
fn viewer_is_refused() {
    let mut store = sample_store();
    let problem = request_change(&mut store, &user("viewer", Role::Viewer), lesson(1, 1, 1, 10, 12)).unwrap_err();
    assert!(problem.starts_with("Permission denied"), "got: {problem}");
    assert!(store.schedule().is_empty() && store.pending().is_empty() && store.history().is_empty());
}

#[test]
fn editor_requests_wait_for_approval() {
    let mut store = sample_store();
    let editor = user("editor", Role::Editor);
    let admin = user("admin", Role::Admin);

    assert_eq!(request_change(&mut store, &editor, lesson(1, 1, 1, 10, 12)), Ok(Outcome::Pending(1)));
    assert!(store.schedule().is_empty(), "not applied yet");
    assert_eq!(store.pending().len(), 1);

    assert!(approve(&mut store, &editor, 1).is_err(), "an editor can't approve");
    approve(&mut store, &admin, 1).unwrap();
    assert_eq!(store.schedule().len(), 1, "applied on approval");
    assert!(store.pending().is_empty());

    let history = history_text(&store);
    assert!(history.contains("editor | requested approval [1]"), "{history}");
    assert!(history.contains("admin | approved [1] from editor"), "{history}");
}

#[test]
fn editor_hears_about_a_clash_right_away() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, Weekday::Monday, at(10), at(12)).unwrap();

    let problem = request_change(&mut store, &user("editor", Role::Editor), lesson(3, 1, 4, 11, 13)).unwrap_err();
    assert!(problem.starts_with("Teacher conflict"), "got: {problem}");
    assert!(store.pending().is_empty(), "a request that can't work is not queued");
}

#[test]
fn rejected_and_stale_requests() {
    let mut store = sample_store();
    let editor = user("editor", Role::Editor);
    let admin = user("admin", Role::Admin);

    request_change(&mut store, &editor, lesson(1, 1, 1, 10, 12)).unwrap();
    request_change(&mut store, &editor, lesson(3, 2, 4, 10, 12)).unwrap();

    reject(&mut store, &admin, 1).unwrap();
    assert_eq!(store.pending().len(), 1);
    assert!(reject(&mut store, &admin, 1).is_err(), "already gone");

    // the timetable changes after the request: teacher 2 is now busy then
    add_entry(&mut store, 2, 2, 1, Weekday::Monday, at(11), at(12)).unwrap();
    let problem = approve(&mut store, &admin, 2).unwrap_err();
    assert!(problem.starts_with("Teacher conflict"), "got: {problem}");
    assert_eq!(store.pending().len(), 1, "it stays queued so the admin can reject it");
    assert!(history_text(&store).contains("rejected [1] from editor"));
}

#[test]
fn history_is_numbered_and_dated() {
    let mut store = DataStore::new();
    store.log_at(0, "system", "first");
    store.log_at(1_700_000_000, "admin", "second");
    assert_eq!(store.history()[1].seq(), 2);
    assert_eq!(store.history()[0].to_string(), "#1 1970-01-01 00:00 UTC | system | first");
    assert_eq!(format_utc(1_700_000_000), "2023-11-14 22:13 UTC");
    assert_eq!(format_utc(951_782_400), "2000-02-29 00:00 UTC", "leap day");
}
