//! In-app updates via tauri-plugin-updater — same scheme as DocAsk.
//! First install: the NSIS setup.exe from GitHub Releases. After that the app finds
//! `latest.json` there, verifies the signature (public key in tauri.conf.json) and installs.

use crate::errors::{AppError, AppResult};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Url};
use tauri_plugin_updater::UpdaterExt;

/// Override at build time: `$env:CASEASK_UPDATE_URL="https://.../latest.json"; npm run tauri build`
/// Default: the latest GitHub Release of this repo (published by .github/workflows/release.yml).
pub const UPDATE_URL: &str = match option_env!("CASEASK_UPDATE_URL") {
    Some(u) => u,
    None => "https://github.com/bebarboss/caseask/releases/latest/download/latest.json",
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub done: bool,
}

fn err(e: impl std::fmt::Display) -> AppError {
    let t = e.to_string();
    let low = t.to_lowercase();
    if low.contains("connect") || low.contains("dns") || low.contains("timed out") || low.contains("resolve") {
        return AppError::new("update_unreachable", "ต่อ server อัปเดตไม่ได้ — ตรวจอินเทอร์เน็ตแล้วลองใหม่");
    }
    if low.contains("signature") {
        return AppError::new("update_signature", "ไฟล์อัปเดตมีลายเซ็นไม่ถูกต้อง — ไม่ติดตั้ง");
    }
    AppError::new("update", format!("อัปเดตไม่สำเร็จ: {t}"))
}

fn updater(app: &AppHandle) -> AppResult<tauri_plugin_updater::Updater> {
    let url: Url = UPDATE_URL.parse().map_err(|_| AppError::new("update_url", "URL อัปเดตไม่ถูกต้อง"))?;
    app.updater_builder().endpoints(vec![url]).map_err(err)?.build().map_err(err)
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> AppResult<UpdateInfo> {
    let current = app.package_info().version.to_string();
    let found = updater(&app)?.check().await.map_err(err)?;
    Ok(match found {
        Some(u) => UpdateInfo {
            available: true,
            current_version: current,
            version: Some(u.version.clone()),
            notes: u.body.clone(),
            date: u.date.map(|d| d.date().to_string()),
        },
        None => UpdateInfo { available: false, current_version: current, version: None, notes: None, date: None },
    })
}

/// Download, verify the signature, run the installer (passive), then restart.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> AppResult<()> {
    let Some(update) = updater(&app)?.check().await.map_err(err)? else {
        return Err(AppError::new("update_none", "ไม่มีเวอร์ชันใหม่"));
    };
    let mut got: u64 = 0;
    let a = app.clone();
    update
        .download_and_install(
            |chunk, total| {
                got += chunk as u64;
                let _ = a.emit("update-progress", UpdateProgress { downloaded: got, total, done: false });
            },
            || {
                let _ = a.emit("update-progress", UpdateProgress { downloaded: 0, total: None, done: true });
            },
        )
        .await
        .map_err(err)?;
    app.restart();
}
