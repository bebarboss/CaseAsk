//! Case details from the ITSM case page's own API:
//! `GET /api/main-incident/{id}` (sub-forms: `GET /api/sub-incident/{id}`).
//!
//! - In the background, after each polling round, only NEW cases and cases whose status
//!   changed are fetched (6 at a time), so the System Name can be shown under each service.
//!   Kept in memory only.
//! - The details panel fetches its case fresh and turns codes into names with ITSM's own
//!   lists (`/api/common/category/list`, `sub-category/list`, `problem-topic/list`,
//!   `criteria/list`), which are cached for the session.
//!
//! Most boxed fields exist twice: `*_assign` and `*_workaround` (the stage the case is in);
//! the workaround value wins when it is filled.

use crate::config::Config;
use crate::itsm::{self, Case, FetchError};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const PARALLEL: usize = 6;
/// re-read a case at least this often even if its status didn't change
const MAX_AGE_MS: i64 = 30 * 60 * 1000;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    pub position: String,
    pub department: String,
    pub division: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseDetail {
    pub incident_no: String,
    pub fetched_at: i64,
    pub status: String,
    pub step: String,
    pub service_name: String,
    pub support_group: String,
    pub support_manager: String,
    pub to_support_name: String,
    pub system_name: String,
    pub system_code: String,
    pub category: String,
    pub sub_category: String,
    pub problem_topic: String,
    pub criteria: String,
    pub business_impact: String,
    pub policy: String,
    pub level: String,
    /// hours, as ITSM gives it
    pub resolution_time: String,
    pub support_time: String,
    pub deadline: String,
    pub description: String,
    pub created_at: String,
    pub reporter: Person,
    /// codes, for turning into names
    #[serde(skip)]
    codes: Codes,
}

#[derive(Debug, Clone, Default)]
struct Codes {
    service: String,
    support_group: String,
    category: String,
    sub_category: String,
    problem_topic: String,
    criteria: String,
    criteria_type: String,
    business_impact: String,
}

#[derive(Default)]
pub struct Details {
    cache: Mutex<HashMap<String, CaseDetail>>,
    /// list request (path + body) → code → name
    lists: Mutex<HashMap<String, HashMap<String, String>>>,
    running: AtomicBool,
}

fn s(d: &Value, k: &str) -> String {
    match d.get(k) {
        Some(Value::String(v)) => v.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// `<base>_workaround` when filled, else `<base>_assign`, else `<fallback>`.
fn stage(d: &Value, wa: &str, assign: &str, fallback: &str) -> String {
    for k in [wa, assign, fallback] {
        if k.is_empty() {
            continue;
        }
        let v = s(d, k);
        if !v.is_empty() {
            return v;
        }
    }
    String::new()
}

fn parse(no: &str, d: &Value) -> CaseDetail {
    let codes = Codes {
        service: stage(d, "", "service_assign", "service"),
        support_group: stage(d, "", "support_group_assign", "support_group_detail"),
        category: stage(d, "category_workaround", "category_assign", ""),
        sub_category: stage(d, "subcategory_workaround", "subcategory_assign", ""),
        problem_topic: stage(d, "problemtopic_workaround", "problemtopic_assign", ""),
        criteria: stage(d, "criteria_workaround", "criteria_assign", ""),
        criteria_type: stage(d, "criteria_type_workaround", "criteria_type_assign", ""),
        business_impact: stage(d, "business_impact_code_workaround", "business_impact_code_assign", ""),
    };
    CaseDetail {
        incident_no: no.to_string(),
        fetched_at: chrono::Utc::now().timestamp_millis(),
        status: s(d, "status"),
        step: s(d, "step"),
        service_name: stage(d, "", "service_name_assign", "service_name"),
        support_group: stage(d, "", "support_group_name_assign", "support_group_name_deteil"),
        support_manager: stage(d, "", "support_manager_assign", "support_manager_detail"),
        to_support_name: s(d, "to_support_name"),
        system_name: stage(d, "systemname_workaround", "system_name", ""),
        system_code: stage(d, "systemName_code_workaround", "systemName_code_assign", ""),
        // names filled in by `resolve`; codes until then
        category: codes.category.clone(),
        sub_category: codes.sub_category.clone(),
        problem_topic: codes.problem_topic.clone(),
        criteria: codes.criteria.clone(),
        business_impact: stage(d, "businessimpact_workaround", "businessimpact_assign", ""),
        policy: stage(d, "policy_workaround", "policy_assign", ""),
        level: stage(d, "level_workaround", "level_assign", ""),
        resolution_time: stage(d, "resolutiontime_workaround", "resolutiontime_assign", ""),
        support_time: stage(d, "service_time_workaround", "service_time_assigne", ""),
        deadline: stage(d, "deadline_workaround", "deadline_assign", ""),
        description: s(d, "description"),
        created_at: s(d, "create_date"),
        reporter: Person {
            name: s(d, "employee_name"),
            position: s(d, "employee_position"),
            department: s(d, "employee_department"),
            division: s(d, "employee_division"),
        },
        codes,
    }
}

fn is_sub(c: &Case) -> bool {
    c.type_document.eq_ignore_ascii_case("sub")
        || c.incident_no.rsplit_once('-').is_some_and(|(_, t)| !t.is_empty() && t.chars().all(|ch| ch.is_ascii_digit()))
}

async fn fetch_one(http: &reqwest::Client, cfg: &Config, cookie: &str, c: &Case) -> Result<CaseDetail, FetchError> {
    let path = if is_sub(c) { "sub-incident" } else { "main-incident" };
    let url = format!("{}/api/{path}/{}", cfg.base(), c.id);
    let (_, body) = itsm::get_json(http, &url, cookie).await?;
    Ok(parse(&c.incident_no, body.get("data").unwrap_or(&Value::Null)))
}

// ------------------------------------------------------------------ names for codes

async fn list(
    app: &AppHandle,
    http: &reqwest::Client,
    cfg: &Config,
    cookie: &str,
    path: &str,
    body: Value,
    key: &str,
    name: &str,
) -> HashMap<String, String> {
    let cache_key = format!("{path}|{body}");
    if let Some(m) = app.state::<Details>().lists.lock().get(&cache_key).cloned() {
        return m;
    }
    let url = format!("{}/api/common/{path}", cfg.base());
    let mut m = HashMap::new();
    if let Ok((_, b)) = itsm::post_json(http, &url, cookie, &body).await {
        for row in b.get("data").and_then(Value::as_array).into_iter().flatten() {
            let (k, n) = (s(row, key), s(row, name));
            if !k.is_empty() && !n.is_empty() {
                m.insert(k, n);
            }
        }
        app.state::<Details>().lists.lock().insert(cache_key, m.clone());
    }
    m
}

/// Only the category code → name (one cached list per service): enough for the sidebar groups.
async fn category_name(app: &AppHandle, http: &reqwest::Client, cfg: &Config, cookie: &str, d: &mut CaseDetail) {
    let c = &d.codes;
    if c.service.is_empty() || c.category.is_empty() {
        return;
    }
    let body = json!({ "service": c.service });
    let code = c.category.clone();
    let m = list(app, http, cfg, cookie, "category/list", body, "category", "categoryDesc").await;
    d.category = m.get(&code).cloned().unwrap_or(code);
}

/// Codes → names. Unknown codes stay as they are.
async fn resolve(app: &AppHandle, http: &reqwest::Client, cfg: &Config, cookie: &str, d: &mut CaseDetail) {
    let c = d.codes.clone();
    if c.service.is_empty() {
        return;
    }
    let name_of = |m: &HashMap<String, String>, code: &str| m.get(code).cloned().unwrap_or_else(|| code.to_string());
    if !c.category.is_empty() {
        let m = list(app, http, cfg, cookie, "category/list", json!({ "service": c.service }), "category", "categoryDesc").await;
        d.category = name_of(&m, &c.category);
    }
    if !c.sub_category.is_empty() {
        let body = json!({ "service": c.service, "supportGroup": c.support_group, "category": c.category });
        let m = list(app, http, cfg, cookie, "sub-category/list", body, "subCategory", "subCategoryDesc").await;
        d.sub_category = name_of(&m, &c.sub_category);
    }
    if !c.problem_topic.is_empty() {
        let body = json!({ "service": c.service, "supportGroup": c.support_group, "category": c.category, "subcategory": c.sub_category });
        let m = list(app, http, cfg, cookie, "problem-topic/list", body, "problemTopicID", "problemTopic").await;
        d.problem_topic = name_of(&m, &c.problem_topic);
    }
    if !c.criteria.is_empty() && !c.criteria_type.is_empty() {
        let body = json!({ "criteriaType": c.criteria_type, "businessImpact": c.business_impact });
        let m = list(app, http, cfg, cookie, "criteria/list", body, "criteriaID", "criteriaDesc").await;
        d.criteria = name_of(&m, &c.criteria);
    }
}

// ------------------------------------------------------------------ public

/// Category name per case number, from what is cached.
pub fn categories(app: &AppHandle) -> HashMap<String, String> {
    let details = app.state::<Details>();
    let cache = details.cache.lock();
    cache.iter().map(|(k, v)| (k.clone(), v.category.clone())).collect()
}

pub fn forget_all(app: &AppHandle) {
    app.state::<Details>().cache.lock().clear();
}

/// After a polling round: fetch details for new / changed / stale cases in the background,
/// then let the poller re-send the case list with category names filled in.
pub fn refresh_in_background(app: &AppHandle, cases: &[Case]) {
    if crate::mock::enabled() {
        return;
    }
    let details = app.state::<Details>();
    if details.running.swap(true, Ordering::SeqCst) {
        return; // the previous batch is still going
    }
    let now = chrono::Utc::now().timestamp_millis();
    // only services picked for the main window (none picked = all): the rest are never shown
    let cfg = crate::config::load(app);
    let todo: Vec<Case> = {
        let cache = details.cache.lock();
        cases
            .iter()
            .filter(|c| !c.id.is_empty() && !c.closed) // closed cases: no badge, no alert — not worth a request
            .filter(|c| cfg.main_has(&c.service))
            .filter(|c| match cache.get(&c.incident_no) {
                None => true,
                Some(d) => d.status != c.status || now - d.fetched_at > MAX_AGE_MS,
            })
            .cloned()
            .collect()
    };
    if todo.is_empty() {
        details.running.store(false, Ordering::SeqCst);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(cookie) = crate::auth::session_cookie() else {
            app.state::<Details>().running.store(false, Ordering::SeqCst);
            return;
        };
        let cfg = crate::config::load(&app);
        let http = itsm::client(&cfg);
        let sem = Arc::new(tokio::sync::Semaphore::new(PARALLEL));
        let mut set = tokio::task::JoinSet::new();
        for c in todo {
            let (app, http, cfg, cookie, sem) = (app.clone(), http.clone(), cfg.clone(), cookie.clone(), sem.clone());
            set.spawn(async move {
                let _permit = sem.acquire_owned().await;
                let mut d = fetch_one(&http, &cfg, &cookie, &c).await?;
                category_name(&app, &http, &cfg, &cookie, &mut d).await;
                Ok::<_, FetchError>(d)
            });
        }
        let mut got = 0;
        while let Some(r) = set.join_next().await {
            match r {
                Ok(Ok(d)) => {
                    app.state::<Details>().cache.lock().insert(d.incident_no.clone(), d);
                    got += 1;
                }
                Ok(Err(FetchError::Expired(_))) => {
                    set.abort_all(); // the poller will notice and ask for a login
                    break;
                }
                _ => {}
            }
        }
        app.state::<Details>().running.store(false, Ordering::SeqCst);
        if got > 0 {
            crate::poller::apply_systems(&app);
        }
    });
}

/// The details panel: always a fresh read of this one case, with names for the codes.
pub async fn case_detail(app: &AppHandle, incident_no: &str) -> Result<CaseDetail, String> {
    let case = crate::poller::state(app)
        .snapshot
        .and_then(|s| s.cases.into_iter().find(|c| c.incident_no == incident_no))
        .ok_or("ไม่พบเคสนี้ในข้อมูลล่าสุด")?;
    if crate::mock::enabled() {
        return Ok(crate::mock::detail(&case));
    }
    let cookie = crate::auth::session_cookie().ok_or("ยังไม่ได้ล็อกอิน ITSM")?;
    let cfg = crate::config::load(app);
    let http = itsm::client(&cfg);
    let mut d = tokio::time::timeout(Duration::from_secs(30), fetch_one(&http, &cfg, &cookie, &case))
        .await
        .map_err(|_| "หมดเวลารอ ITSM".to_string())?
        .map_err(|e| e.message().to_string())?;
    resolve(app, &http, &cfg, &cookie, &mut d).await;
    let changed = {
        let details = app.state::<Details>();
        let mut cache = details.cache.lock();
        let before = cache.get(incident_no).map(|x| x.category.clone());
        cache.insert(incident_no.to_string(), d.clone());
        before.as_deref() != Some(d.category.as_str())
    };
    if changed {
        crate::poller::apply_systems(app);
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workaround_wins_then_assign() {
        let d = json!({
            "status": "Work around", "system_name": "WMS Old", "systemname_workaround": "Warehouse Management System",
            "category_assign": "1", "category_workaround": "353", "level_assign": "S4", "level_workaround": "",
            "resolutiontime_workaround": "48", "description": "รายละเอียด", "employee_name": "ก",
            "service_assign": "S025", "support_group_assign": "APS",
        });
        let x = parse("2026/1", &d);
        assert_eq!(x.system_name, "Warehouse Management System");
        assert_eq!(x.category, "353");
        assert_eq!(x.level, "S4");
        assert_eq!(x.resolution_time, "48");
        assert_eq!(x.codes.service, "S025");
    }
}
