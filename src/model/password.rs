// Password hashing. A password is never stored: only an Argon2id hash with a
// random salt, as a "PHC string" ($argon2id$v=19$m=...,t=...,p=...$salt$hash).
// Checking a password hashes it again with the same salt and compares.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};

/// Shortest password accepted
pub const MIN_LENGTH: usize = 8;

/// Err when the password is too weak to be accepted
pub fn check_strength(password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_LENGTH {
        return Err(format!("The password must be at least {MIN_LENGTH} characters long."));
    }
    if password.trim().is_empty() {
        return Err("The password cannot be only spaces.".to_string());
    }
    Ok(())
}

/// Checks the strength, then hashes with a new random salt
pub fn hash(password: &str) -> Result<String, String> {
    check_strength(password)?;
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| format!("Could not hash the password: {e}"))
}

/// True when `password` matches `hash`. A broken hash never matches.
pub fn verify(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Ok when `hash` looks like a hash written by `hash` (used when loading)
pub fn check_hash_format(hash: &str) -> Result<(), String> {
    match PasswordHash::new(hash) {
        Ok(parsed) if parsed.algorithm.as_str().starts_with("argon2") => Ok(()),
        _ => Err("password_hash is not a valid Argon2 hash".to_string()),
    }
}
