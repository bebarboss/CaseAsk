//! Desktop alerts (Phase 5). Only for services selected for the main window.
//!
//! | event                                  | alert                       |
//! |----------------------------------------|-----------------------------|
//! | new case (number not seen last round)  | once                        |
//! | case turns critical                    | once                        |
//! | case turns overdue                     | once, with sound            |
//! | warning                                | none (colour only)          |
//!
//! The first round after the app starts only records the list, so starting up never
//! fires a burst. What was alerted at which level is kept in `alerts.json` so a restart
//! doesn't repeat alerts. Clicking an alert opens the case in the default browser.

use crate::config::Config;
use crate::itsm::Case;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

/// At most this many alerts per round; the rest are summed up in one more.
const MAX_PER_ROUND: usize = 4;

static FIRST_ROUND_DONE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct AlertState {
    /// incident numbers seen in the last round (all services, open cases)
    seen: HashSet<String>,
    /// incident number → highest level already alerted: "critical" | "overdue"
    alerted: HashMap<String, String>,
}

fn path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("alerts.json"))
}

fn load(app: &AppHandle) -> AlertState {
    path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, st: &AlertState) {
    if let (Some(p), Ok(json)) = (path(app), serde_json::to_vec(st)) {
        let _ = std::fs::write(p, json);
    }
}

/// Forget everything (logout).
pub fn reset(app: &AppHandle) {
    FIRST_ROUND_DONE.store(false, Ordering::SeqCst);
    if let Some(p) = path(app) {
        let _ = std::fs::remove_file(p);
    }
}

#[derive(Debug, Clone)]
pub struct Alert {
    /// "new" | "critical" | "overdue" | "summary"
    pub kind: &'static str,
    pub incident_no: Option<String>,
    pub title: String,
    pub body: String,
    pub url: Option<String>,
    pub sound: bool,
}

/// Compare this round with the last one and decide what to alert. Pure, so it can be tested.
fn decide(st: &mut AlertState, cases: &[Case], cfg: &Config, first_round: bool) -> Vec<Alert> {
    let mut out = vec![];
    let open: Vec<&Case> = cases.iter().filter(|c| !c.closed).collect();
    let had_seen = !st.seen.is_empty();

    for c in &open {
        let level = c.urgency.as_str();
        let prev = st.alerted.get(&c.incident_no).map(String::as_str);
        let is_new = had_seen && !st.seen.contains(&c.incident_no);

        // record the level whether or not we alert, so nothing fires late
        let level_alert = match (level, prev) {
            ("overdue", Some("overdue")) => None,
            ("overdue", _) => Some("overdue"),
            ("critical", Some("critical" | "overdue")) => None,
            ("critical", _) => Some("critical"),
            _ => {
                // back to warning/ok (deadline moved): a later change may alert again
                st.alerted.remove(&c.incident_no);
                None
            }
        };
        if let Some(l) = level_alert {
            st.alerted.insert(c.incident_no.clone(), l.to_string());
        }

        if first_round || !cfg.main_has(&c.service) {
            continue;
        }
        let body = format!("{} · {}", c.service, if c.title.is_empty() { "—" } else { &c.title });
        match level_alert {
            Some("overdue") if cfg.notify_overdue => out.push(Alert {
                kind: "overdue",
                incident_no: Some(c.incident_no.clone()),
                title: format!("{} · เลย SLA แล้ว", c.incident_no),
                body,
                url: c.url.clone(),
                sound: true,
            }),
            Some("critical") if cfg.notify_critical => out.push(Alert {
                kind: "critical",
                incident_no: Some(c.incident_no.clone()),
                title: format!("{} · ใกล้เลท", c.incident_no),
                body,
                url: c.url.clone(),
                sound: false,
            }),
            // a brand-new case gets one alert: its level alert above wins over "new"
            _ if is_new && cfg.notify_new && level_alert.is_none() => out.push(Alert {
                kind: "new",
                incident_no: Some(c.incident_no.clone()),
                title: format!("{} · เคสใหม่", c.incident_no),
                body,
                url: c.url.clone(),
                sound: false,
            }),
            _ => {}
        }
    }

    st.seen = open.iter().map(|c| c.incident_no.clone()).collect();
    st.alerted.retain(|k, _| st.seen.contains(k));

    if out.len() > MAX_PER_ROUND {
        let rest = out.len() - (MAX_PER_ROUND - 1);
        let sound = out.iter().any(|a| a.sound);
        out.truncate(MAX_PER_ROUND - 1);
        out.push(Alert {
            kind: "summary",
            incident_no: None,
            title: format!("และอีก {rest} เคส"),
            body: "เปิด CaseAsk เพื่อดูทั้งหมด".into(),
            url: None,
            sound,
        });
    }
    out
}

/// Called after every successful round.
pub fn on_round(app: &AppHandle, cases: &[Case], cfg: &Config) {
    let first = !FIRST_ROUND_DONE.swap(true, Ordering::SeqCst);
    let mut st = load(app);
    let alerts = decide(&mut st, cases, cfg, first);
    save(app, &st);
    deliver(app, alerts, crate::mock::enabled());
}

fn deliver(app: &AppHandle, alerts: Vec<Alert>, demo: bool) {
    if alerts.is_empty() {
        return;
    }
    record(app, &alerts, demo);
    for a in alerts {
        show(app, a);
    }
}

// ------------------------------------------------------------------ history (alert-history.json)

const HISTORY_MAX: usize = 200;
static HISTORY_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    /// ms since epoch
    pub at: i64,
    pub kind: String,
    pub incident_no: Option<String>,
    pub title: String,
    pub body: String,
    pub url: Option<String>,
    /// made by "ทดสอบการแจ้งเตือน" or mock mode, not a real case
    pub demo: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct HistoryFile {
    items: Vec<HistoryItem>,
    last_seen_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    pub items: Vec<HistoryItem>,
    pub unread: usize,
}

fn history_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("alert-history.json"))
}

fn load_history(app: &AppHandle) -> HistoryFile {
    history_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_history(app: &AppHandle, h: &HistoryFile) {
    if let (Some(p), Ok(json)) = (history_path(app), serde_json::to_vec(h)) {
        let _ = std::fs::write(p, json);
    }
}

fn view(h: HistoryFile) -> HistoryView {
    let unread = h.items.iter().filter(|i| i.at > h.last_seen_at).count();
    HistoryView { items: h.items, unread }
}

fn emit_history(app: &AppHandle, h: HistoryFile) {
    let _ = app.emit("alerts-changed", view(h));
}

fn record(app: &AppHandle, alerts: &[Alert], demo: bool) {
    let _g = HISTORY_LOCK.lock();
    let mut h = load_history(app);
    let now = chrono::Utc::now().timestamp_millis();
    // newest first; a few ms apart so they keep their order
    for (i, a) in alerts.iter().enumerate().rev() {
        h.items.insert(0, HistoryItem {
            at: now + (alerts.len() - i) as i64,
            kind: a.kind.to_string(),
            incident_no: a.incident_no.clone(),
            title: a.title.clone(),
            body: a.body.clone(),
            url: a.url.clone(),
            demo,
        });
    }
    h.items.truncate(HISTORY_MAX);
    save_history(app, &h);
    emit_history(app, h);
}

pub fn history(app: &AppHandle) -> HistoryView {
    let _g = HISTORY_LOCK.lock();
    view(load_history(app))
}

pub fn mark_read(app: &AppHandle) {
    let _g = HISTORY_LOCK.lock();
    let mut h = load_history(app);
    h.last_seen_at = h.items.first().map(|i| i.at).unwrap_or(0).max(chrono::Utc::now().timestamp_millis());
    save_history(app, &h);
    emit_history(app, h);
}

pub fn clear_history(app: &AppHandle) {
    let _g = HISTORY_LOCK.lock();
    let h = HistoryFile { items: vec![], last_seen_at: chrono::Utc::now().timestamp_millis() };
    save_history(app, &h);
    emit_history(app, h);
}

/// "ทดสอบการแจ้งเตือน": one alert of each kind, made-up cases, so the user can see
/// what they look and sound like. Recorded in the history marked as a test.
pub fn demo(app: &AppHandle) {
    let base = crate::config::load(app).base();
    let alerts = vec![
        Alert {
            kind: "new",
            incident_no: Some("2026/999101".into()),
            title: "2026/999101 · เคสใหม่".into(),
            body: "Store Time Management · ลงเวลาเข้างานผ่านแอปไม่ได้ (ตัวอย่าง)".into(),
            url: Some(base.clone()),
            sound: false,
        },
        Alert {
            kind: "critical",
            incident_no: Some("2026/999102".into()),
            title: "2026/999102 · ใกล้เลท".into(),
            body: "Store Retention Management · สมาชิกสะสมแต้มไม่ได้ (ตัวอย่าง)".into(),
            url: Some(base.clone()),
            sound: false,
        },
        Alert {
            kind: "overdue",
            incident_no: Some("2026/999103".into()),
            title: "2026/999103 · เลย SLA แล้ว".into(),
            body: "Human Resource Management · อนุมัติใบลาค้างในขั้นหัวหน้างาน (ตัวอย่าง)".into(),
            url: Some(base),
            sound: true,
        },
    ];
    deliver(app, alerts, true);
}

#[cfg(windows)]
fn show(app: &AppHandle, a: Alert) {
    use tauri_winrt_notification::{Sound, Toast};
    // Installed app: our AppUserModelID (set on the Start-menu shortcut by the installer).
    // Dev build from target\: Windows only shows toasts for a registered id, so borrow PowerShell's.
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.display().to_string())).unwrap_or_default();
    let dev = exe_dir.ends_with("\\target\\debug") || exe_dir.ends_with("\\target\\release");
    let app_id = if dev { Toast::POWERSHELL_APP_ID.to_string() } else { app.config().identifier.clone() };

    let handle = app.clone();
    let url = a.url.clone();
    let res = Toast::new(&app_id)
        .title(&a.title)
        .text1(&a.body)
        .sound(if a.sound { Some(Sound::Default) } else { None })
        .on_activated(move |_| {
            match &url {
                Some(u) => {
                    let _ = crate::open_itsm_url(&handle, u);
                }
                None => crate::windows::show_main(&handle),
            }
            Ok(())
        })
        .show();
    if let Err(e) = res {
        log::warn!("toast failed: {e}");
    }
}

#[cfg(not(windows))]
fn show(_app: &AppHandle, a: Alert) {
    log::info!("alert: {} — {}", a.title, a.body);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(no: &str, svc: &str, urgency: &str) -> Case {
        Case {
            incident_no: no.into(), id: "1".into(), url: Some(format!("https://x/{no}")), service: svc.into(),
            support_group: String::new(), status: "Work around".into(), title: "t".into(), owner: String::new(),
            priority: String::new(), deadline: String::new(), deadline_ms: None, hours_left: None,
            urgency: urgency.into(), late_status: String::new(), closed: false, unassigned: false,
            created_at: String::new(), reporter: String::new(), office: String::new(), category: String::new(),
            sub_category: String::new(), type_document: String::new(), category_name: String::new(),
        }
    }

    #[test]
    fn first_round_is_silent_then_one_alert_per_change() {
        let cfg = Config::default();
        let mut st = AlertState::default();
        // first round: critical already — remembered, not alerted
        assert!(decide(&mut st, &[case("A", "S", "critical"), case("B", "S", "ok")], &cfg, true).is_empty());
        // same again: nothing
        assert!(decide(&mut st, &[case("A", "S", "critical"), case("B", "S", "ok")], &cfg, false).is_empty());
        // A overdue (sound), B critical, C new
        let a = decide(&mut st, &[case("A", "S", "overdue"), case("B", "S", "critical"), case("C", "S", "ok")], &cfg, false);
        let titles: Vec<_> = a.iter().map(|x| (x.title.as_str(), x.sound)).collect();
        assert_eq!(titles, [("A · เลย SLA แล้ว", true), ("B · ใกล้เลท", false), ("C · เคสใหม่", false)]);
        // nothing repeats
        assert!(decide(&mut st, &[case("A", "S", "overdue"), case("B", "S", "critical"), case("C", "S", "ok")], &cfg, false).is_empty());
    }

    #[test]
    fn only_selected_services_and_switches() {
        let mut cfg = Config::default();
        cfg.main_services = Some(vec!["Mine".into()]);
        cfg.notify_new = false;
        let mut st = AlertState::default();
        decide(&mut st, &[case("A", "Mine", "ok")], &cfg, true);
        let a = decide(&mut st, &[case("A", "Mine", "ok"), case("B", "Other", "overdue"), case("C", "Mine", "ok")], &cfg, false);
        assert!(a.is_empty(), "{a:?}");
        let a = decide(&mut st, &[case("A", "Mine", "critical"), case("C", "Mine", "ok")], &cfg, false);
        assert_eq!(a.len(), 1);
    }

    #[test]
    fn burst_is_capped() {
        let cfg = Config::default();
        let mut st = AlertState::default();
        decide(&mut st, &[case("Z", "S", "ok")], &cfg, true);
        let many: Vec<Case> = (0..9).map(|i| case(&format!("N{i}"), "S", "ok")).collect();
        let a = decide(&mut st, &many, &cfg, false);
        assert_eq!(a.len(), MAX_PER_ROUND);
        assert!(a.last().unwrap().title.contains("อีก 6"));
    }
}
