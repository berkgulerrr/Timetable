// Logging in and changing passwords. The console menu and the window both
// go through here, so the rules are the same in both.
//
// A user without a password yet (a new installation, the sample users, an
// admin created by a load that had none) gets `Login::FirstLogin` and must
// choose a password before going on. Every other user needs the right one.

use std::sync::OnceLock;

use crate::model::{Permission, User, password};
use crate::repository::DataStore;

pub enum Login {
    Success(User),
    /// The user exists but has no password yet: ask for a new one and call
    /// `first_password`
    FirstLogin(User),
    /// Unknown user or wrong password; the message does not say which
    Failed,
}

/// The one message for a failed login, so nobody can find out which
/// usernames exist by trying
pub const LOGIN_FAILED: &str = "Wrong username or password.";

pub fn login(store: &DataStore, username: &str, password_text: &str) -> Login {
    match store.find_user(username) {
        Some(user) if !user.has_password() => Login::FirstLogin(user.clone()),
        Some(user) if user.check_password(password_text) => Login::Success(user.clone()),
        Some(_) => Login::Failed,
        None => {
            // Hash anyway, so an unknown name takes as long as a wrong password
            password::verify(password_text, dummy_hash());
            Login::Failed
        }
    }
}

/// Sets the password of a user who has none yet (the first login)
pub fn first_password(store: &mut DataStore, username: &str, new: &str) -> Result<User, String> {
    let user = store
        .find_user(username)
        .ok_or_else(|| LOGIN_FAILED.to_string())?;
    if user.has_password() {
        return Err("This user already has a password.".to_string());
    }
    store.set_password(username, new)?;
    let user = store.find_user(username).cloned().expect("just updated");
    store.log(user.username(), "set a password at the first login");
    Ok(user)
}

/// A user changes their own password; the old one must be right
pub fn change_password(store: &mut DataStore, username: &str, old: &str, new: &str) -> Result<(), String> {
    let user = store
        .find_user(username)
        .ok_or_else(|| LOGIN_FAILED.to_string())?;
    if !user.check_password(old) {
        return Err("The current password is wrong.".to_string());
    }
    let name = user.username().to_string();
    store.set_password(&name, new)?;
    store.log(&name, "changed their password");
    Ok(())
}

/// An admin gives someone a new password (for a forgotten one)
pub fn reset_password(store: &mut DataStore, admin: &User, username: &str, new: &str) -> Result<(), String> {
    admin.require(Permission::ManageUsers)?;
    store.set_password(username, new)?;
    let name = username.trim().to_lowercase();
    store.log(admin.username(), &format!("reset the password of {name}"));
    Ok(())
}

/// A real hash of a throw-away password, made once
fn dummy_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| password::hash("not a real password").unwrap_or_default())
}
