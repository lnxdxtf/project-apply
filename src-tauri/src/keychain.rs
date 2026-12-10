//! Secrets live in the OS keychain (Windows Credential Manager), never in SQLite.

use crate::error::{AppError, AppResult};

const SERVICE: &str = "com.projectapply.desktop";
const SERPAPI_USER: &str = "serpapi";

fn entry(user: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, user).map_err(|err| AppError(format!("keychain: {err}")))
}

pub fn serpapi_key() -> Option<String> {
    entry(SERPAPI_USER)
        .ok()?
        .get_password()
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn serpapi_configured() -> bool {
    serpapi_key().is_some()
}

pub fn set_serpapi_key(key: &str) -> AppResult<()> {
    let key = key.trim();
    if key.is_empty() {
        return clear_serpapi_key();
    }
    entry(SERPAPI_USER)?
        .set_password(key)
        .map_err(|err| AppError(format!("keychain: {err}")))
}

pub fn clear_serpapi_key() -> AppResult<()> {
    match entry(SERPAPI_USER)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(AppError(format!("keychain: {err}"))),
    }
}
