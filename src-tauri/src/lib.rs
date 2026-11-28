//! CaseAsk — watches ITSM incidents and warns before they breach SLA.
//! All HTTP is here in Rust; the frontend talks only through commands and events.
//!
//! Events: `cases-updated` (Snapshot | null), `status-changed` (ConnStatus),
//! `auth-changed`, `login-state`, `config-changed`, `widget-visible`, `update-progress`.

mod auth;
mod config;
mod details;
mod errors;
mod itsm;
mod mock;
mod notify;
mod poller;
mod secrets;
mod teams;
mod updater;
mod windows;

use errors::{AppError, AppResult};
use parking_lot::Mutex;
use tauri::{AppHandle, Emitter};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt;

/// Passed by the autostart entry: start in the tray, no main window.
const AUTOSTART_ARG: &str = "--autostart";

#[derive(Default)]
pub struct AppState {
    /// from /api/auth/ping — name and email of the logged-in user
    pub profile: Mutex<Option<itsm::Profile>>,
}

/// Open a page in the default browser — only addresses under the configured ITSM site.
pub fn open_itsm_url(app: &AppHandle, url: &str) -> AppResult<()> {
    let base = config::load(app).base();
    let ok = url == base || url.starts_with(&format!("{base}/")) || url.starts_with(&format!("{base}?"));
    if !ok {
        return Err(AppError::new("url", "เปิดได้เฉพาะลิงก์ของ ITSM"));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| AppError::new("opener", format!("เปิดเบราว์เซอร์ไม่ได้: {e}")))
}

// ------------------------------------------------------------------ commands: config

#[tauri::command]
fn get_config(app: AppHandle) -> config::Config {
    config::load(&app)
}

#[tauri::command]
fn save_config(app: AppHandle, config: config::Config) -> AppResult<config::Config> {
    let before = config::load(&app);
    // window-owned fields are written by Rust only
    let mut next = config;
    next.widget_visible = before.widget_visible;
    next.widget_collapsed = before.widget_collapsed;
    next.autostart_initialized = before.autostart_initialized;
    config::save(&app, &next)?;
    let after = config::load(&app);
    if before.critical_hours != after.critical_hours || before.warning_hours != after.warning_hours {
        poller::apply_config(&app, &after);
    }
    if before.base() != after.base() || before.support_group != after.support_group {
        poller::refresh_now(&app);
    }
    // re-announce to the central server when the toggle, its URL, or the chosen services change
    if before.teams_enabled != after.teams_enabled
        || before.teams_server_url != after.teams_server_url
        || before.main_services != after.main_services
    {
        if after.teams_enabled {
            teams::register_in_background(&app);
        } else if before.teams_enabled {
            let app2 = app.clone();
            tauri::async_runtime::spawn(async move { teams::unregister(&app2).await });
        }
    }
    let _ = app.emit("config-changed", &after);
    Ok(after)
}

#[tauri::command]
fn teams_info(app: AppHandle) -> teams::TeamsInfo {
    teams::info(&app)
}

#[tauri::command]
fn save_teams_token(app: AppHandle, token: String) -> AppResult<()> {
    secrets::set_teams_token(&token)?;
    teams::register_in_background(&app);
    Ok(())
}

#[tauri::command]
async fn teams_test(app: AppHandle) -> Result<String, AppError> {
    teams::test(&app).await.map_err(|m| AppError::new("teams", m))
}

// ------------------------------------------------------------------ commands: login

#[tauri::command]
fn auth_status(app: AppHandle) -> auth::AuthStatus {
    auth::status(&app)
}

#[tauri::command]
async fn start_login(app: AppHandle) -> AppResult<()> {
    auth::start_login(app).await
}

#[tauri::command]
fn cancel_login(app: AppHandle) {
    auth::cancel_login(&app)
}

#[tauri::command]
async fn logout(app: AppHandle) -> AppResult<()> {
    auth::logout(app).await
}

#[tauri::command]
fn session_info(app: AppHandle) -> AppResult<auth::SessionInfo> {
    auth::session_info(&app)
}

// ------------------------------------------------------------------ commands: cases

#[tauri::command]
fn poll_state(app: AppHandle) -> poller::PollState {
    poller::state(&app)
}

#[tauri::command]
fn refresh_now(app: AppHandle) {
    poller::refresh_now(&app)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceList {
    names: Vec<String>,
    updated_at: Option<i64>,
}

#[tauri::command]
fn service_list(app: AppHandle) -> ServiceList {
    let names = poller::state(&app).snapshot.map(|s| s.services).unwrap_or_default();
    ServiceList { names, updated_at: poller::services_updated_at(&app) }
}

#[tauri::command]
async fn refetch_services(app: AppHandle) -> AppResult<ServiceList> {
    let names = poller::refetch_services(&app).await.map_err(|m| AppError::new("refetch", m))?;
    Ok(ServiceList { names, updated_at: poller::services_updated_at(&app) })
}

/// Details panel: a fresh read of one case, codes turned into names.
#[tauri::command]
async fn case_detail(app: AppHandle, incident_no: String) -> AppResult<details::CaseDetail> {
    details::case_detail(&app, &incident_no).await.map_err(|m| AppError::new("detail", m))
}

#[tauri::command]
fn open_itsm(app: AppHandle, url: String) -> AppResult<()> {
    open_itsm_url(&app, &url)
}

// ------------------------------------------------------------------ commands: alerts

#[tauri::command]
fn alert_history(app: AppHandle) -> notify::HistoryView {
    notify::history(&app)
}

#[tauri::command]
fn mark_alerts_read(app: AppHandle) {
    notify::mark_read(&app)
}

#[tauri::command]
fn clear_alert_history(app: AppHandle) {
    notify::clear_history(&app)
}

#[tauri::command]
fn test_alerts(app: AppHandle) {
    notify::demo(&app)
}

// ------------------------------------------------------------------ commands: windows

#[tauri::command]
fn show_main(app: AppHandle) {
    windows::show_main(&app)
}

#[tauri::command]
fn set_widget_visible(app: AppHandle, visible: bool) {
    windows::set_widget_visible(&app, visible)
}

#[tauri::command]
fn set_widget_collapsed(app: AppHandle, collapsed: bool) {
    windows::set_widget_collapsed(&app, collapsed)
}

#[tauri::command]
fn widget_visible(app: AppHandle) -> bool {
    windows::widget_visible(&app)
}

// ------------------------------------------------------------------ commands: autostart

#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> AppResult<bool> {
    let al = app.autolaunch();
    let r = if enabled { al.enable() } else { al.disable() };
    r.map_err(|e| AppError::new("autostart", format!("ตั้งค่าเปิดเองตอนเปิดเครื่องไม่ได้: {e}")))?;
    Ok(al.is_enabled().unwrap_or(enabled))
}

/// Installed builds switch autostart on once (spec: on by default). Dev builds never do,
/// so a `cargo run` doesn't register target\debug\caseask.exe to start with Windows.
fn autostart_first_run(app: &AppHandle) {
    let mut cfg = config::load(app);
    if cfg.autostart_initialized || cfg!(debug_assertions) {
        return;
    }
    let _ = app.autolaunch().enable();
    cfg.autostart_initialized = true;
    let _ = config::save(app, &cfg);
}

// ------------------------------------------------------------------ app

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // must be first: a second launch just brings the running app forward
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| windows::show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .manage(AppState::default())
        .manage(poller::Poller::default())
        .manage(details::Details::default())
        .setup(|app| {
            let handle = app.handle().clone();
            autostart_first_run(&handle);
            let by_autostart = std::env::args().any(|a| a == AUTOSTART_ARG);
            windows::setup(&handle, by_autostart)?;
            teams::register_in_background(&handle); // re-announce if already logged in + enabled
            tauri::async_runtime::spawn(poller::run(handle));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            auth_status,
            start_login,
            cancel_login,
            logout,
            session_info,
            poll_state,
            refresh_now,
            service_list,
            refetch_services,
            case_detail,
            open_itsm,
            show_main,
            set_widget_visible,
            set_widget_collapsed,
            widget_visible,
            alert_history,
            mark_alerts_read,
            clear_alert_history,
            test_alerts,
            teams_info,
            save_teams_token,
            teams_test,
            get_autostart,
            set_autostart,
            updater::check_update,
            updater::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running CaseAsk");
}
