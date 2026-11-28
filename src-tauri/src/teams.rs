//! Register this user with the central CaseAsk server, which polls ITSM and relays
//! alerts to each person's private Teams chat. The server needs a live ITSM cookie and
//! the list of services this user cares about; it verifies the cookie (its own
//! `/api/auth/ping`) to learn the email, so the client never sends an identity of its own.
//!
//! The cookie never touches a file or a log line. The optional shared token is baked in at
//! build time only. All of this is skipped in mock mode and when the feature is off.

use crate::{config, itsm, secrets};
use serde::Serialize;
use serde_json::json;
use tauri::AppHandle;

/// Server URL and the optional token can be baked in at build time (GitHub Secrets → env),
/// so a released build "just works" and the settings fields can stay hidden. Empty/unset =
/// not baked. The token is never entered by hand; a server that needs none just omits it.
fn baked_url() -> Option<&'static str> {
    option_env!("CASEASK_TEAMS_SERVER_URL").map(str::trim).filter(|s| !s.is_empty())
}
fn baked_token() -> Option<&'static str> {
    option_env!("CASEASK_TEAMS_TOKEN").map(str::trim).filter(|s| !s.is_empty())
}

/// What the settings page needs to know without seeing any secret.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamsInfo {
    /// a server URL is baked in → hide the URL field, the app is pre-configured
    pub baked: bool,
    /// host of the effective server URL, for display only ("" when none)
    pub server_label: String,
}

pub fn info(app: &AppHandle) -> TeamsInfo {
    let cfg = config::load(app);
    let url = base_url(&cfg);
    let label = url
        .as_deref()
        .and_then(|u| u.split("://").nth(1))
        .map(|rest| rest.split('/').next().unwrap_or(rest).to_string())
        .unwrap_or_default();
    TeamsInfo { baked: baked_url().is_some(), server_label: label }
}

/// Services this user wants relayed: the ones picked for the main window, or — when none
/// are picked (the app then shows every service) — all services seen so far.
fn services_for(app: &AppHandle, cfg: &config::Config) -> Vec<String> {
    match &cfg.main_services {
        Some(v) => v.clone(),
        None => crate::poller::state(app).snapshot.map(|s| s.services).unwrap_or_default(),
    }
}

/// Effective server URL: the one saved in config overrides a baked default.
fn base_url(cfg: &config::Config) -> Option<String> {
    let u = cfg.teams_server_url.trim().trim_end_matches('/');
    if !u.is_empty() {
        return Some(u.to_string());
    }
    baked_url().map(|b| b.trim_end_matches('/').to_string())
}

async fn post(cfg: &config::Config, path: &str, body: serde_json::Value) -> Result<(), String> {
    let base = base_url(cfg).ok_or("ยังไม่ได้ตั้งที่อยู่เซิร์ฟเวอร์")?;
    let http = itsm::client(cfg);
    let mut req = http.post(format!("{base}{path}")).json(&body);
    if let Some(token) = baked_token() {
        req = req.bearer_auth(token); // only when a token was baked in; the server may need none
    }
    let res = req
        .send()
        .await
        .map_err(|_| "ติดต่อเซิร์ฟเวอร์ไม่ได้".to_string())?;
    let status = res.status();
    if status.is_success() {
        Ok(())
    } else if status.as_u16() == 401 {
        Err("โทเคนไม่ถูกต้อง หรือเซิร์ฟเวอร์ยืนยันคุกกี้ไม่ผ่าน".into())
    } else {
        Err(format!("เซิร์ฟเวอร์ตอบ {}", status.as_u16()))
    }
}

/// Announce (or refresh) this user to the server. No-op when off, in mock mode, or not
/// logged in. Errors are returned so a manual test can show them; callers that fire this
/// in the background ignore the result.
pub async fn register(app: &AppHandle) -> Result<(), String> {
    let cfg = config::load(app);
    if !cfg.teams_enabled || crate::mock::enabled() {
        return Ok(());
    }
    let Some(cookie) = secrets::get_cookie().map_err(|e| e.message)? else {
        return Ok(()); // not logged in — nothing to register yet
    };
    let services = services_for(app, &cfg);
    post(&cfg, "/api/register", json!({ "cookie": cookie, "services": services })).await
}

/// Tell the server to stop relaying to this user. Best-effort; call before the cookie is
/// wiped on logout so the server can still identify who to drop.
pub async fn unregister(app: &AppHandle) {
    let cfg = config::load(app);
    if base_url(&cfg).is_none() || crate::mock::enabled() {
        return;
    }
    let Ok(Some(cookie)) = secrets::get_cookie() else { return };
    let _ = post(&cfg, "/api/unregister", json!({ "cookie": cookie })).await;
}

/// Spawn a background register; used from sync paths (login, config save, startup).
pub fn register_in_background(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = register(&app).await {
            log::warn!("teams register failed: {e}");
        }
    });
}

/// The settings "test" button: register now and report the outcome in Thai. Needs the
/// user to be logged in, because the server verifies the cookie.
pub async fn test(app: &AppHandle) -> Result<String, String> {
    let cfg = config::load(app);
    if base_url(&cfg).is_none() {
        return Err("ยังไม่ได้ตั้งที่อยู่เซิร์ฟเวอร์".into());
    }
    if secrets::get_cookie().map_err(|e| e.message)?.is_none() {
        return Err("ต้องล็อกอิน ITSM ก่อน แล้วจึงทดสอบได้".into());
    }
    let services = services_for(app, &cfg);
    let cookie = secrets::get_cookie().map_err(|e| e.message)?.unwrap();
    post(&cfg, "/api/register", json!({ "cookie": cookie, "services": services })).await?;
    Ok(format!("เชื่อมต่อสำเร็จ · ส่งแจ้งเตือนของ {} service", services.len()))
}
