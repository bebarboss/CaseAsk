//! Settings file in the app config dir (`%APPDATA%\th.co.gosoft.caseask\config.json`).
//! No company URL or cookie is compiled in except the documented default ITSM address,
//! which the user can change. The cookie itself lives in Credential Manager (secrets.rs).

use crate::errors::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const DEFAULT_ITSM_URL: &str = "https://itsm.cpall.co.th";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// ITSM base address — login page, API and case links.
    pub itsm_url: String,
    /// Keep only rows of this support group ("" = no filter). Same default as itsm-watcher.
    pub support_group: String,
    /// Statuses that always matter even without a deadline (itsm-watcher ITSM_ALWAYS_STATUS).
    pub always_status: Vec<String>,
    /// Statuses that count as closed (dimmed, hidden unless "แสดงงานที่ปิดแล้ว").
    pub closed_statuses: Vec<String>,
    /// Urgency thresholds in hours.
    pub critical_hours: f64,
    pub warning_hours: f64,
    /// "light" | "dark" | "system"
    pub theme: String,
    /// Services shown in the main window and alerted on. None = every service.
    pub main_services: Option<Vec<String>>,
    /// Services shown on the widget. None = same as the main window.
    pub widget_services: Option<Vec<String>>,
    pub notify_new: bool,
    pub notify_critical: bool,
    pub notify_overdue: bool,
    pub widget_visible: bool,
    /// widget folded down to the small bell
    pub widget_collapsed: bool,
    /// autostart is switched on once, on the first run of an installed build
    pub autostart_initialized: bool,
    /// Send alerts to the central server (which relays them to Teams). Off by default.
    pub teams_enabled: bool,
    /// Central server base URL (e.g. a Cloudflare Tunnel https address). The shared
    /// token lives in Credential Manager (secrets.rs), never in this file.
    pub teams_server_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            itsm_url: DEFAULT_ITSM_URL.into(),
            support_group: "Application Support".into(),
            always_status: vec!["รอดำเนินการ Assign".into()],
            closed_statuses: vec!["resolved".into(), "closed".into()],
            critical_hours: 1.0,
            warning_hours: 4.0,
            theme: "system".into(),
            main_services: None,
            widget_services: None,
            notify_new: true,
            notify_critical: true,
            notify_overdue: true,
            widget_visible: true,
            widget_collapsed: false,
            autostart_initialized: false,
            teams_enabled: false,
            teams_server_url: String::new(),
        }
    }
}

impl Config {
    /// Is this service shown in the main window (and alerted on)?
    pub fn main_has(&self, service: &str) -> bool {
        self.main_services.as_ref().map_or(true, |v| v.iter().any(|s| s == service))
    }

    /// Base URL without a trailing slash.
    pub fn base(&self) -> String {
        self.itsm_url.trim().trim_end_matches('/').to_string()
    }

    pub fn base_url(&self) -> AppResult<url::Url> {
        let u: url::Url = self
            .base()
            .parse()
            .map_err(|_| AppError::new("config_url", "ที่อยู่ ITSM ไม่ถูกต้อง — แก้ที่ ตั้งค่า › ทั่วไป"))?;
        if u.scheme() != "https" || u.host_str().is_none() {
            return Err(AppError::new("config_url", "ที่อยู่ ITSM ต้องขึ้นต้นด้วย https://"));
        }
        Ok(u)
    }
}

fn path(app: &AppHandle) -> AppResult<PathBuf> {
    let dir = app.path().app_config_dir().map_err(|e| AppError::new("io", e.to_string()))?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("config.json"))
}

pub fn load(app: &AppHandle) -> Config {
    path(app)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, cfg: &Config) -> AppResult<()> {
    cfg.base_url()?;
    if !(cfg.critical_hours > 0.0 && cfg.warning_hours > cfg.critical_hours) {
        return Err(AppError::new("config_hours", "เกณฑ์เฝ้าระวังต้องมากกว่าเกณฑ์ใกล้เลท"));
    }
    let p = path(app)?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(cfg)?)?;
    std::fs::rename(tmp, p)?;
    Ok(())
}
