//! Login without OAuth: open the real ITSM site in a separate webview window, let the user
//! go through Entra ID + MFA as usual, notice when ITSM accepts the session, copy the
//! cookies with `cookies_for_url()` into Credential Manager and close the window.
//!
//! The login window shows remote content, so it gets no capability (no IPC) — see
//! capabilities/default.json, which only lists "main".

use crate::config;
use crate::errors::{AppError, AppResult};
use crate::itsm;
use crate::poller;
use crate::secrets;
use crate::AppState;
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LOGIN_LABEL: &str = "login";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    /// a cookie is stored (it may still have expired — see `expired`)
    pub logged_in: bool,
    /// ITSM refused the stored cookie; polling is stopped until the next login
    pub expired: bool,
    pub user_name: Option<String>,
    pub email: Option<String>,
    pub login_open: bool,
}

/// Progress of the login window, sent as `login-state`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginState {
    /// "open" | "checking" | "done" | "cancelled" | "offline"
    pub phase: &'static str,
    pub message: Option<String>,
}

/// What Phase 1 can learn about the session without showing any cookie value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub logged_in: bool,
    pub cookie_names: Vec<String>,
    pub cookie_chars: usize,
    pub user_name: Option<String>,
    pub email: Option<String>,
    pub employee_id: Option<String>,
}

/// The cookie to use right now — a stand-in in mock mode.
pub fn session_cookie() -> Option<String> {
    if crate::mock::enabled() {
        return crate::mock::logged_in().then(|| "mock".to_string());
    }
    secrets::get_cookie().ok().flatten()
}

pub fn has_session() -> bool {
    if crate::mock::enabled() {
        return crate::mock::logged_in();
    }
    secrets::has_cookie()
}

pub fn status(app: &AppHandle) -> AuthStatus {
    let profile = app.state::<AppState>().profile.lock().clone().unwrap_or_default();
    AuthStatus {
        logged_in: has_session(),
        expired: poller::state(app).status.state == "expired",
        user_name: profile.name,
        email: profile.email,
        login_open: app.get_webview_window(LOGIN_LABEL).is_some(),
    }
}

pub fn emit_status(app: &AppHandle) {
    let _ = app.emit("auth-changed", status(app));
}

fn emit_login(app: &AppHandle, phase: &'static str, message: Option<String>) {
    let _ = app.emit("login-state", LoginState { phase, message });
}

pub async fn start_login(app: AppHandle) -> AppResult<()> {
    if crate::mock::enabled() {
        crate::mock::set_logged_in(true);
        *app.state::<AppState>().profile.lock() = Some(crate::mock::profile());
        poller::resume(&app);
        emit_login(&app, "done", None);
        emit_status(&app);
        return Ok(());
    }
    if let Some(w) = app.get_webview_window(LOGIN_LABEL) {
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Ok(());
    }
    let cfg = config::load(&app);
    let base = cfg.base_url()?;
    WebviewWindowBuilder::new(&app, LOGIN_LABEL, WebviewUrl::External(base.clone()))
        .title("CaseAsk · เข้าสู่ระบบ ITSM")
        .inner_size(520.0, 720.0)
        .min_inner_size(420.0, 520.0)
        .center()
        .focused(true)
        .build()?;
    emit_login(&app, "open", None);
    emit_status(&app);
    tauri::async_runtime::spawn(watch_login(app, cfg, base));
    Ok(())
}

/// Every ~1.2 s while the window is open: once it is back on the ITSM host, read its cookies
/// and ask ITSM whether they work. Re-ask when the cookies or the page change, or every 8 s
/// (a session can become valid server-side without the cookie changing).
async fn watch_login(app: AppHandle, cfg: config::Config, base: url::Url) {
    let http = itsm::client(&cfg);
    let host = base.host_str().unwrap_or_default().to_ascii_lowercase();
    let mut last_header = String::new();
    let mut last_url = String::new();
    let mut last_shown = String::new();
    let mut last_check = Instant::now() - Duration::from_secs(60);

    loop {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let Some(w) = app.get_webview_window(LOGIN_LABEL) else {
            emit_login(&app, "cancelled", None);
            emit_status(&app);
            return;
        };
        let Ok(cur) = w.url() else { continue };
        // tell the main window where the login window is (no query string: it can hold tokens)
        let shown = format!("{}://{}{}", cur.scheme(), cur.host_str().unwrap_or(""), cur.path());
        if shown != last_shown {
            emit_login(&app, "open", Some(shown.clone()));
            last_shown = shown;
        }
        if cur.host_str().map(|h| h.to_ascii_lowercase()) != Some(host.clone()) {
            continue; // still on login.microsoftonline.com or similar
        }
        // Not on the main thread (this is a tokio task), so this can't deadlock on Windows.
        let Ok(cookies) = w.cookies_for_url(base.clone()) else { continue };
        if cookies.is_empty() {
            continue;
        }
        let header = cookies
            .iter()
            .map(|c| format!("{}={}", c.name(), c.value()))
            .collect::<Vec<_>>()
            .join("; ");
        let url_now = cur.to_string();
        let changed = header != last_header || url_now != last_url;
        if !changed && last_check.elapsed() < Duration::from_secs(8) {
            continue;
        }
        last_header = header.clone();
        last_url = url_now;
        last_check = Instant::now();

        emit_login(&app, "checking", None);
        match itsm::cookie_works(&http, &cfg, &header).await {
            Ok(Some(profile)) => {
                if let Err(e) = secrets::set_cookie(&header) {
                    emit_login(&app, "offline", Some(e.message));
                    continue;
                }
                *app.state::<AppState>().profile.lock() = Some(profile);
                let _ = w.close();
                poller::resume(&app);
                crate::teams::register_in_background(&app);
                emit_login(&app, "done", None);
                emit_status(&app);
                return;
            }
            Ok(None) => {} // not logged in yet — keep waiting
            Err(e) => emit_login(&app, "offline", Some(e.message().to_string())),
        }
    }
}

pub fn cancel_login(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LOGIN_LABEL) {
        let _ = w.close();
    }
}

/// Delete the stored cookie, wipe the webview cookie jar (shared by all windows), stop polling.
pub async fn logout(app: AppHandle) -> AppResult<()> {
    if crate::mock::enabled() {
        crate::mock::set_logged_in(false);
        *app.state::<AppState>().profile.lock() = None;
        poller::stop(&app);
        emit_status(&app);
        return Ok(());
    }
    crate::teams::unregister(&app).await; // tell the server first, while the cookie still identifies us
    secrets::delete_cookie()?;
    *app.state::<AppState>().profile.lock() = None;
    poller::stop(&app);
    if let Some(w) = app.get_webview_window(LOGIN_LABEL) {
        let _ = w.destroy();
    }
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| AppError::new("window", "ไม่พบหน้าต่างหลัก"))?;
    main.clear_all_browsing_data()?;
    emit_status(&app);
    Ok(())
}

pub fn session_info(app: &AppHandle) -> AppResult<SessionInfo> {
    let profile = app.state::<AppState>().profile.lock().clone().unwrap_or_default();
    let Some(c) = secrets::get_cookie()? else {
        return Ok(SessionInfo { logged_in: false, cookie_names: vec![], cookie_chars: 0, user_name: None, email: None, employee_id: None });
    };
    let names = c
        .split(';')
        .filter_map(|p| p.trim().split_once('=').map(|(n, _)| n.to_string()))
        .collect();
    Ok(SessionInfo {
        logged_in: true,
        cookie_names: names,
        cookie_chars: c.chars().count(),
        user_name: profile.name,
        email: profile.email,
        employee_id: profile.employee_id,
    })
}
