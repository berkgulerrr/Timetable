// New after v1.0 (plan section 10.1: "Rol tabanli kullanici girisi, degisiklik
// gecmisi ve onay sureci").
//
// Each user has a role and a password. Only an Argon2 hash of the password is
// kept (see password.rs). A user without a password yet (a new installation,
// the sample users) chooses one at the first login; service/auth.rs has the
// login rules.

use std::fmt;

use super::non_blank;
use super::password;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Everything, including approving other people's timetable changes
    Admin,
    /// Manages records; timetable changes wait for an admin's approval
    Editor,
    /// Read only: listing, reports and export
    Viewer,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Admin, Role::Editor, Role::Viewer];

    pub fn label(self) -> &'static str {
        match self {
            Role::Admin => "Yonetici",
            Role::Editor => "Duzenleyici",
            Role::Viewer => "Goruntuleyici",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Role::Admin => "ADMIN",
            Role::Editor => "EDITOR",
            Role::Viewer => "VIEWER",
        }
    }

    /// "1" / "ADMIN", "2" / "EDITOR", "3" / "VIEWER"
    pub fn parse(text: &str) -> Option<Role> {
        let clean = text.trim().to_uppercase();
        if let Some(found) = Self::ALL.into_iter().find(|r| r.name() == clean) {
            return Some(found);
        }
        let number: usize = clean.parse().ok()?;
        Self::ALL.get(number.checked_sub(1)?).copied()
    }

    pub fn menu() -> String {
        Self::ALL
            .iter()
            .enumerate()
            .map(|(i, r)| format!("[{}] {}", i + 1, r.label()))
            .collect::<Vec<_>>()
            .join("  ")
    }
}

/// What a person is trying to do. The menu and the workflow service both ask
/// `User::can` before doing it, so the rules live in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Add or remove departments, teachers, courses, classrooms, availability
    ManageRecords,
    /// Put a lesson on (or take it off) the timetable without approval
    ChangeScheduleDirectly,
    /// Ask for a timetable change that an admin approves later
    RequestScheduleChange,
    ApproveChanges,
    /// Fill the timetable automatically
    AutoSchedule,
    ManageUsers,
    SaveData,
    /// Replace everything in memory with a saved copy
    LoadData,
}

#[derive(Clone, PartialEq)]
pub struct User {
    username: String,
    role: Role,
    /// Argon2 PHC string, or empty while the user has no password yet
    password_hash: String,
}

// Written by hand so the hash never ends up in a debug print or a log
impl fmt::Debug for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("User")
            .field("username", &self.username)
            .field("role", &self.role)
            .field("has_password", &self.has_password())
            .finish()
    }
}

impl User {
    /// A user without a password. Usernames are trimmed, lower case and
    /// without spaces, so "Admin " and "admin" are the same person.
    pub fn new(username: &str, role: Role) -> Result<User, String> {
        let username = non_blank(username, "username cannot be blank.")?.to_lowercase();
        if username.contains(char::is_whitespace) || username.contains(',') {
            return Err("username cannot contain spaces or commas.".to_string());
        }
        Ok(User {
            username,
            role,
            password_hash: String::new(),
        })
    }

    /// A new user with a password (checked for strength, then hashed)
    pub fn with_password(username: &str, role: Role, password: &str) -> Result<User, String> {
        let mut user = User::new(username, role)?;
        user.set_password(password)?;
        Ok(user)
    }

    /// Puts back a saved hash; empty means "no password yet"
    pub fn with_password_hash(mut self, hash: &str) -> Result<User, String> {
        let hash = hash.trim();
        if !hash.is_empty() {
            password::check_hash_format(hash)?;
        }
        self.password_hash = hash.to_string();
        Ok(self)
    }

    pub fn username(&self) -> &str {
        &self.username
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn has_password(&self) -> bool {
        !self.password_hash.is_empty()
    }

    /// The stored hash, for saving
    pub fn password_hash(&self) -> &str {
        &self.password_hash
    }

    /// Replaces the password (checked for strength, then hashed)
    pub fn set_password(&mut self, password: &str) -> Result<(), String> {
        self.password_hash = password::hash(password)?;
        Ok(())
    }

    /// False when the user has no password yet
    pub fn check_password(&self, password: &str) -> bool {
        self.has_password() && password::verify(password, &self.password_hash)
    }

    pub fn can(&self, permission: Permission) -> bool {
        use Permission as P;
        match self.role {
            Role::Admin => true,
            Role::Editor => matches!(
                permission,
                P::ManageRecords | P::RequestScheduleChange | P::SaveData
            ),
            Role::Viewer => false,
        }
    }

    /// Ok when allowed, otherwise an Err that says who was refused what
    pub fn require(&self, permission: Permission) -> Result<(), String> {
        if self.can(permission) {
            Ok(())
        } else {
            Err(format!(
                "Permission denied: {} ({}) may not do this ({permission:?}).",
                self.username,
                self.role.label()
            ))
        }
    }
}

impl fmt::Display for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} | {}", self.username, self.role.label())
    }
}
