//! ITSM session cookie storage — Windows Credential Manager only (via `keyring`).
//! The cookie never touches a file, a log line or the frontend; the UI only learns
//! whether one is stored.
//!
//! A Credential Manager entry holds at most 2560 bytes (UTF-16 → ~1280 chars), and a
//! cookie header can be longer, so it is split into numbered chunks:
//! `CaseAsk/ITSM session` · `count`, `part-0`, `part-1`, …

use crate::errors::AppResult;

const SERVICE: &str = "CaseAsk/ITSM session";
const CHUNK: usize = 1000;
const MAX_PARTS: usize = 32;

fn entry(user: &str) -> AppResult<keyring::Entry> {
    Ok(keyring::Entry::new(SERVICE, user)?)
}

fn read(user: &str) -> AppResult<Option<String>> {
    match entry(user)?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn remove(user: &str) -> AppResult<()> {
    match entry(user)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Store the full `Cookie:` header value for the ITSM site.
pub fn set_cookie(header: &str) -> AppResult<()> {
    delete_cookie()?;
    let chars: Vec<char> = header.trim().chars().collect();
    let parts: Vec<String> = chars.chunks(CHUNK).map(|c| c.iter().collect()).collect();
    for (i, p) in parts.iter().enumerate() {
        entry(&format!("part-{i}"))?.set_password(p)?;
    }
    entry("count")?.set_password(&parts.len().to_string())?;
    Ok(())
}

pub fn get_cookie() -> AppResult<Option<String>> {
    let Some(n) = read("count")? else { return Ok(None) };
    let n: usize = n.parse().unwrap_or(0);
    if n == 0 {
        return Ok(None);
    }
    let mut out = String::new();
    for i in 0..n.min(MAX_PARTS) {
        match read(&format!("part-{i}"))? {
            Some(p) => out.push_str(&p),
            None => return Ok(None), // half-written: treat as no cookie
        }
    }
    Ok(Some(out))
}

pub fn delete_cookie() -> AppResult<()> {
    remove("count")?;
    for i in 0..MAX_PARTS {
        remove(&format!("part-{i}"))?;
    }
    Ok(())
}

pub fn has_cookie() -> bool {
    matches!(get_cookie(), Ok(Some(_)))
}

// ---- shared token for the central server (single short value, its own entry) ----

const TEAMS_TOKEN_USER: &str = "teams-token";

pub fn set_teams_token(token: &str) -> AppResult<()> {
    let t = token.trim();
    if t.is_empty() {
        return delete_teams_token();
    }
    entry(TEAMS_TOKEN_USER)?.set_password(t)?;
    Ok(())
}

pub fn get_teams_token() -> AppResult<Option<String>> {
    read(TEAMS_TOKEN_USER)
}

pub fn delete_teams_token() -> AppResult<()> {
    remove(TEAMS_TOKEN_USER)
}

pub fn has_teams_token() -> bool {
    matches!(get_teams_token(), Ok(Some(t)) if !t.is_empty())
}
