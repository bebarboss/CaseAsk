//! Polling: one round every 50–70 s (random, never exactly every 60 s).
//!
//! - cookie gone (401/403, redirect to login, HTML instead of JSON) → status `expired`,
//!   polling stops until the user logs in again
//! - network down / timeout / 5xx → status `offline`, keep the last data and its time,
//!   try again next round, never pop up the login window
//!
//! Results go to the frontend as events: `cases-updated` (Snapshot | null) and
//! `status-changed` (ConnStatus).

use crate::config::{self, Config};
use crate::itsm::{self, Case, FetchError};
use crate::AppState;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// ms since epoch
    pub fetched_at: i64,
    pub cases: Vec<Case>,
    /// every service ever seen in the data (persisted), sorted
    pub services: Vec<String>,
    pub critical_hours: f64,
    pub warning_hours: f64,
    /// made-up data (mock mode)
    pub mock: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnStatus {
    /// "checking" | "ok" | "offline" | "expired" | "loggedOut"
    pub state: &'static str,
    pub message: Option<String>,
    pub last_ok_at: Option<i64>,
    pub last_try_at: Option<i64>,
    pub next_at: Option<i64>,
}

impl Default for ConnStatus {
    fn default() -> Self {
        Self { state: "checking", message: None, last_ok_at: None, last_try_at: None, next_at: None }
    }
}

#[derive(Default)]
struct Inner {
    snapshot: Option<Snapshot>,
    status: ConnStatus,
    /// set on 401/403 etc.; cleared by a successful login
    expired: bool,
}

#[derive(Default)]
pub struct Poller {
    wake: Notify,
    inner: Mutex<Inner>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PollState {
    pub status: ConnStatus,
    pub snapshot: Option<Snapshot>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 50–70 s, from the clock's nanoseconds (no RNG crate needed for this).
fn jitter() -> Duration {
    if crate::mock::enabled() {
        return Duration::from_secs(crate::mock::INTERVAL_SECS);
    }
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    Duration::from_millis(50_000 + (n as u64 % 20_001))
}

// ------------------------------------------------------------------ known services (services.json)

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct KnownServices {
    names: BTreeSet<String>,
    updated_at: Option<i64>,
}

fn services_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("services.json"))
}

fn load_services(app: &AppHandle) -> KnownServices {
    services_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Add the services seen this round. `replace` = forget ones no longer in the data ("ดึงใหม่").
fn remember_services(app: &AppHandle, cases: &[Case], replace: bool) -> Vec<String> {
    if crate::mock::enabled() {
        // never mix made-up services into the real list
        let names: BTreeSet<String> = cases.iter().map(|c| c.service.clone()).filter(|s| !s.is_empty()).collect();
        return names.into_iter().collect();
    }
    let mut known = if replace { KnownServices::default() } else { load_services(app) };
    let before = known.names.len();
    for c in cases {
        if !c.service.is_empty() {
            known.names.insert(c.service.clone());
        }
    }
    if replace || known.names.len() != before || known.updated_at.is_none() {
        known.updated_at = Some(now_ms());
        if let (Some(p), Ok(json)) = (services_path(app), serde_json::to_vec_pretty(&known)) {
            let _ = std::fs::write(p, json);
        }
    }
    known.names.into_iter().collect()
}

// ------------------------------------------------------------------ state changes

fn poller(app: &AppHandle) -> tauri::State<'_, Poller> {
    app.state::<Poller>()
}

fn set_status(app: &AppHandle, f: impl FnOnce(&mut ConnStatus)) {
    let (st, counts) = {
        let p = poller(app);
        let mut g = p.inner.lock();
        f(&mut g.status);
        let cfg = config::load(app);
        let mut counts = (0, 0);
        if let Some(s) = &g.snapshot {
            for c in s.cases.iter().filter(|c| !c.closed && cfg.main_has(&c.service)) {
                match c.urgency.as_str() {
                    "overdue" => counts.0 += 1,
                    "critical" => counts.1 += 1,
                    _ => {}
                }
            }
        }
        (g.status.clone(), counts)
    };
    crate::windows::update_tray(app, counts.0, counts.1, st.state);
    let _ = app.emit("status-changed", st);
}

pub fn state(app: &AppHandle) -> PollState {
    let p = poller(app);
    let g = p.inner.lock();
    PollState { status: g.status.clone(), snapshot: g.snapshot.clone() }
}

/// After a successful login: clear "expired" and fetch right away.
pub fn resume(app: &AppHandle) {
    poller(app).inner.lock().expired = false;
    set_status(app, |s| {
        s.state = "checking";
        s.message = None;
    });
    poller(app).wake.notify_one();
}

/// Logout: forget the data and park the loop.
pub fn stop(app: &AppHandle) {
    {
        let p = poller(app);
        let mut g = p.inner.lock();
        g.snapshot = None;
        g.expired = false;
        g.status = ConnStatus { state: "loggedOut", ..Default::default() };
    }
    let _ = app.emit("cases-updated", Option::<Snapshot>::None);
    crate::notify::reset(app);
    crate::details::forget_all(app);
    set_status(app, |_| {});
    poller(app).wake.notify_one();
}

/// "รีเฟรช" button: run a round now (only while polling is active).
pub fn refresh_now(app: &AppHandle) {
    poller(app).wake.notify_one();
}

fn fill_systems(app: &AppHandle, cases: &mut [Case]) {
    if crate::mock::enabled() {
        return; // mock cases carry their own
    }
    let names = crate::details::categories(app);
    for c in cases.iter_mut() {
        if let Some(n) = names.get(&c.incident_no) {
            c.category_name = n.clone();
        }
    }
}

/// Case details arrived in the background: re-send the list with category names filled in.
pub fn apply_systems(app: &AppHandle) {
    let snap = {
        let p = poller(app);
        let mut g = p.inner.lock();
        let Some(s) = g.snapshot.as_mut() else { return };
        fill_systems(app, &mut s.cases);
        s.clone()
    };
    let _ = app.emit("cases-updated", Some(snap));
}

/// Re-derive urgency with new thresholds without waiting for the next round.
pub fn apply_config(app: &AppHandle, cfg: &Config) {
    let snap = {
        let p = poller(app);
        let mut g = p.inner.lock();
        let Some(s) = g.snapshot.as_mut() else { return };
        let now = chrono::Utc::now();
        for c in s.cases.iter_mut() {
            c.hours_left = itsm::hours_left(&c.deadline, now);
            c.urgency = itsm::urgency(c.hours_left, &c.late_status, cfg.critical_hours, cfg.warning_hours).to_string();
        }
        itsm::sort_cases(&mut s.cases);
        s.critical_hours = cfg.critical_hours;
        s.warning_hours = cfg.warning_hours;
        s.clone()
    };
    let _ = app.emit("cases-updated", Some(snap));
}

// ------------------------------------------------------------------ the loop

pub async fn run(app: AppHandle) {
    loop {
        let expired = poller(&app).inner.lock().expired;
        let cookie = if expired { None } else { crate::auth::session_cookie() };
        let Some(cookie) = cookie else {
            set_status(&app, |s| {
                s.state = if expired { "expired" } else { "loggedOut" };
                s.next_at = None;
            });
            poller(&app).wake.notified().await;
            continue;
        };

        round(&app, &cookie, false).await;

        let delay = jitter();
        let active = !poller(&app).inner.lock().expired && crate::auth::has_session();
        if active {
            set_status(&app, |s| s.next_at = Some(now_ms() + delay.as_millis() as i64));
        }
        let p = poller(&app);
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = p.wake.notified() => {}
        }
    }
}

/// One fetch. `replace_services` = rebuild the service list from this round only.
pub async fn round(app: &AppHandle, cookie: &str, replace_services: bool) {
    let mut cfg = config::load(app);
    if crate::mock::enabled() {
        // made-up services: show and alert on all of them, whatever the real selection is
        cfg.main_services = None;
        cfg.widget_services = None;
    }
    let http = itsm::client(&cfg);
    set_status(app, |s| s.last_try_at = Some(now_ms()));

    // learn who is logged in once per session (also a cheap check that the cookie works)
    let need_profile = app.state::<AppState>().profile.lock().is_none();
    let mut result: Result<Vec<Case>, FetchError> = Ok(vec![]);
    if crate::mock::enabled() {
        if need_profile {
            *app.state::<AppState>().profile.lock() = Some(crate::mock::profile());
            crate::auth::emit_status(app);
        }
        result = Ok(crate::mock::cases(&cfg));
    } else if need_profile {
        match itsm::ping(&http, &cfg, cookie).await {
            Ok(p) => {
                *app.state::<AppState>().profile.lock() = Some(p);
                crate::auth::emit_status(app);
            }
            Err(e @ FetchError::Expired(_)) => result = Err(e),
            Err(_) => {} // offline: the report call below will say so
        }
    }
    if result.is_ok() && !crate::mock::enabled() {
        result = itsm::fetch_cases(&http, &cfg, cookie).await;
    }

    // logged out while we were waiting on the network: drop the result
    if !crate::auth::has_session() {
        return;
    }

    match result {
        Ok(mut cases) => {
            fill_systems(app, &mut cases);
            crate::details::refresh_in_background(app, &cases);
            let services = remember_services(app, &cases, replace_services);
            let snap = Snapshot {
                fetched_at: now_ms(),
                cases,
                services,
                critical_hours: cfg.critical_hours,
                warning_hours: cfg.warning_hours,
                mock: crate::mock::enabled(),
            };
            poller(app).inner.lock().snapshot = Some(snap.clone());
            let _ = app.emit("cases-updated", Some(snap.clone()));
            crate::notify::on_round(app, &snap.cases, &cfg);
            set_status(app, |s| {
                s.state = "ok";
                s.message = None;
                s.last_ok_at = Some(snap.fetched_at);
            });
        }
        Err(FetchError::Expired(m)) => {
            poller(app).inner.lock().expired = true;
            set_status(app, |s| {
                s.state = "expired";
                s.message = Some(m);
                s.next_at = None;
            });
            crate::auth::emit_status(app);
        }
        Err(e) => set_status(app, |s| {
            s.state = "offline";
            s.message = Some(e.message().to_string());
        }),
    }
}

/// Settings › Service › "ดึงใหม่": fetch now and rebuild the service list from scratch.
pub async fn refetch_services(app: &AppHandle) -> Result<Vec<String>, String> {
    let cookie = crate::auth::session_cookie().ok_or("ยังไม่ได้ล็อกอิน ITSM")?;
    round(app, &cookie, true).await;
    let st = state(app);
    match st.status.state {
        "ok" => Ok(st.snapshot.map(|s| s.services).unwrap_or_default()),
        _ => Err(st.status.message.unwrap_or_else(|| "ดึงข้อมูลไม่สำเร็จ".into())),
    }
}

pub fn services_updated_at(app: &AppHandle) -> Option<i64> {
    load_services(app).updated_at
}
