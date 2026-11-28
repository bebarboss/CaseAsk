//! ITSM HTTP client — a Rust port of itsm-watcher `app/itsm_client.py`.
//!
//! Endpoint: `POST {base}/api/report/performance/details`
//! body `{ "month": "YYYY-MM", "year": "YYYY", "column": "service", "value": "<service | empty>" }`
//! reply `{ success, message?, data: { columns: [...], details: [...] } }`
//!
//! All HTTP lives here; the frontend never talks to the network.

use crate::config::Config;
use chrono::{Datelike, FixedOffset, NaiveDateTime, TimeZone, Utc};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

pub const DETAILS_PATH: &str = "/api/report/performance/details";

/// Bangkok, no DST (itsm-watcher `ITSM_TZ=Asia/Bangkok`).
pub fn bkk() -> FixedOffset {
    FixedOffset::east_opt(7 * 3600).expect("valid offset")
}

/// What went wrong talking to ITSM — the polling loop treats these very differently.
#[derive(Debug, Clone)]
pub enum FetchError {
    /// 401/403, a redirect (to the login page) or an HTML page instead of JSON:
    /// the cookie is gone. Stop polling and ask the user to log in again.
    Expired(String),
    /// Network down, timeout, 5xx: keep the last data, retry next round, never pop the login.
    Offline(String),
    /// ITSM answered but said no (`success: false`) or sent odd JSON.
    Rejected(String),
}

impl FetchError {
    pub fn message(&self) -> &str {
        match self {
            FetchError::Expired(m) | FetchError::Offline(m) | FetchError::Rejected(m) => m,
        }
    }
}

/// Browser-like headers — CloudFront WAF in front of ITSM blocks anything else with 403.
fn headers(base: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    let mut put = |k: &'static str, v: &str| {
        if let Ok(v) = HeaderValue::from_str(v) {
            h.insert(k, v);
        }
    };
    put("content-type", "application/json");
    put("accept", "application/json, text/plain, */*");
    put("accept-language", "th-TH,th;q=0.9,en-US;q=0.8,en;q=0.7");
    put(
        "user-agent",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
    );
    put("origin", base);
    put("referer", &format!("{base}/"));
    put("sec-ch-ua", "\"Microsoft Edge\";v=\"131\", \"Chromium\";v=\"131\", \"Not_A Brand\";v=\"24\"");
    put("sec-ch-ua-mobile", "?0");
    put("sec-ch-ua-platform", "\"Windows\"");
    put("sec-fetch-dest", "empty");
    put("sec-fetch-mode", "cors");
    put("sec-fetch-site", "same-origin");
    h
}

pub fn client(cfg: &Config) -> reqwest::Client {
    reqwest::Client::builder()
        .default_headers(headers(&cfg.base()))
        // a redirect here means "go log in" — never follow it
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .expect("reqwest client")
}

/// Current month in Bangkok as ("YYYY-MM", "YYYY").
pub fn current_month() -> (String, String) {
    let now = Utc::now().with_timezone(&bkk());
    (format!("{:04}-{:02}", now.year(), now.month()), format!("{:04}", now.year()))
}

/// "YYYY-MM" → previous month (crosses the year correctly).
pub fn prev_month(month: &str) -> String {
    let mut it = month.splitn(2, '-');
    let y: i32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(2000);
    let m: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    if m <= 1 { format!("{:04}-12", y - 1) } else { format!("{y:04}-{:02}", m - 1) }
}

/// Raw report call. Returns the whole JSON body on `success: true`.
pub async fn post_details(
    http: &reqwest::Client,
    cfg: &Config,
    cookie: &str,
    payload: &Value,
) -> Result<(u16, Value), FetchError> {
    let url = format!("{}{}", cfg.base(), DETAILS_PATH);
    checked(http.post(&url).header("cookie", cookie).json(payload)).await
}

/// GET a JSON API of the ITSM site (same checks as the report call).
pub async fn get_json(http: &reqwest::Client, url: &str, cookie: &str) -> Result<(u16, Value), FetchError> {
    checked(http.get(url).header("cookie", cookie)).await
}

/// POST a JSON API of the ITSM site (same checks as the report call).
pub async fn post_json(http: &reqwest::Client, url: &str, cookie: &str, body: &Value) -> Result<(u16, Value), FetchError> {
    checked(http.post(url).header("cookie", cookie).json(body)).await
}

/// Send, then sort the outcome into ok / expired / offline / rejected.
async fn checked(req: reqwest::RequestBuilder) -> Result<(u16, Value), FetchError> {
    let res = req.send().await.map_err(|e| {
        let why = if e.is_timeout() { "หมดเวลารอ ITSM".to_string() } else { format!("เชื่อมต่อ ITSM ไม่ได้: {e}") };
        FetchError::Offline(why)
    })?;
    let status = res.status().as_u16();
    if status == 401 || status == 403 {
        return Err(FetchError::Expired(format!("ITSM ตอบ {status} — คุกกี้หมดอายุหรือไม่ถูกต้อง")));
    }
    if (300..400).contains(&status) {
        let to = res.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        return Err(FetchError::Expired(format!("ITSM ส่งไปหน้าล็อกอิน ({status} → {})", short(&to, 80))));
    }
    if status >= 500 {
        return Err(FetchError::Offline(format!("ITSM ตอบ {status}")));
    }
    let is_html = res
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.contains("text/html"))
        .unwrap_or(false);
    let text = res.text().await.map_err(|e| FetchError::Offline(format!("อ่านคำตอบ ITSM ไม่ได้: {e}")))?;
    if is_html || text.trim_start().starts_with('<') {
        return Err(FetchError::Expired("ITSM ส่งหน้าเว็บกลับมาแทนข้อมูล (น่าจะเป็นหน้าล็อกอิน)".into()));
    }
    if status >= 400 {
        return Err(FetchError::Rejected(format!("ITSM ตอบ {status}: {}", short(&text, 200))));
    }
    let body: Value = serde_json::from_str(&text).map_err(|_| FetchError::Rejected("ITSM ไม่ได้ตอบเป็น JSON".into()))?;
    if !body.get("success").and_then(Value::as_bool).unwrap_or(false) {
        let msg = body.get("message").and_then(Value::as_str).unwrap_or("ITSM returned success=false");
        return Err(FetchError::Rejected(msg.to_string()));
    }
    Ok((status, body))
}

pub fn details_payload(month: &str, year: &str, column: &str, value: &str) -> Value {
    json!({ "month": month, "year": year, "column": column, "value": value })
}

/// Who is logged in — from `GET /api/auth/ping`, the call the ITSM web app itself makes on start.
#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: Option<String>,
    pub email: Option<String>,
    pub employee_id: Option<String>,
}

pub async fn ping(http: &reqwest::Client, cfg: &Config, cookie: &str) -> Result<Profile, FetchError> {
    let (_, body) = checked(http.get(format!("{}/api/auth/ping", cfg.base())).header("cookie", cookie)).await?;
    let text = |k: &str| {
        body.pointer(&format!("/data/{k}"))
            .and_then(|v| match v { Value::String(s) => Some(s.trim().to_string()), Value::Number(n) => Some(n.to_string()), _ => None })
            .filter(|s| !s.is_empty())
    };
    let p = Profile { name: text("name"), email: text("email"), employee_id: text("employeeID") };
    if p.name.is_none() && p.employee_id.is_none() {
        // answered, but not as a logged-in user
        return Err(FetchError::Expired("ITSM ยังไม่รู้ว่าเป็นใคร (ยังไม่ได้ล็อกอิน)".into()));
    }
    Ok(p)
}

/// Does this cookie work? Some(profile) = yes, None = not logged in. Network trouble = Err.
pub async fn cookie_works(http: &reqwest::Client, cfg: &Config, cookie: &str) -> Result<Option<Profile>, FetchError> {
    match ping(http, cfg, cookie).await {
        Ok(p) => Ok(Some(p)),
        Err(FetchError::Expired(_)) | Err(FetchError::Rejected(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

// ------------------------------------------------------------------ case maths (itsm_client.py)

/// deadline "DD/MM/YYYY HH:mm" (Bangkok) → hours from `now` (negative = overdue), 1 decimal.
pub fn hours_left(deadline: &str, now: chrono::DateTime<Utc>) -> Option<f64> {
    let naive = NaiveDateTime::parse_from_str(deadline.trim(), "%d/%m/%Y %H:%M").ok()?;
    let dl = bkk().from_local_datetime(&naive).single()?;
    let h = (dl.with_timezone(&Utc) - now).num_seconds() as f64 / 3600.0;
    Some((h * 10.0).round() / 10.0)
}

/// overdue / critical / warning / ok / unknown — thresholds from Settings (default 1 h / 4 h).
pub fn urgency(h: Option<f64>, late_status: &str, critical_hours: f64, warning_hours: f64) -> &'static str {
    if !late_status.trim().is_empty() || h.is_some_and(|h| h < 0.0) {
        return "overdue";
    }
    match h {
        None => "unknown",
        Some(h) if h < critical_hours => "critical",
        Some(h) if h < warning_hours => "warning",
        Some(_) => "ok",
    }
}

/// Case page: numbers ending in -1, -2, … are sub-forms.
pub fn case_url(base: &str, incident_no: &str, id: &Value) -> Option<String> {
    let id = match id {
        Value::Number(n) => n.to_string(),
        Value::String(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => return None,
    };
    let sub = incident_no
        .rsplit_once('-')
        .map(|(_, tail)| !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or(false);
    let path = if sub { "incidents/sub-form/form" } else { "incidents/request/main-incident" };
    Some(format!("{base}/{path}?id={id}"))
}

// ------------------------------------------------------------------ cases for polling

/// One incident as the app uses it. `hours_left`/`urgency` are as of the fetch;
/// the frontend re-derives them from `deadline_ms` every minute.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub incident_no: String,
    pub id: String,
    pub url: Option<String>,
    pub service: String,
    pub support_group: String,
    pub status: String,
    pub title: String,
    pub owner: String,
    pub priority: String,
    pub deadline: String,
    pub deadline_ms: Option<i64>,
    pub hours_left: Option<f64>,
    /// overdue | critical | warning | ok | unknown
    pub urgency: String,
    pub late_status: String,
    pub closed: bool,
    /// status is one of `always_status` ("รอดำเนินการ Assign")
    pub unassigned: bool,
    pub created_at: String,
    pub reporter: String,
    pub office: String,
    pub category: String,
    pub sub_category: String,
    pub type_document: String,
    /// Category name from the case page (details.rs); empty until fetched or when not set yet
    #[serde(default)]
    pub category_name: String,
}

fn s(d: &Value, k: &str) -> String {
    match d.get(k) {
        Some(Value::String(v)) => v.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn deadline_ms(deadline: &str) -> Option<i64> {
    let naive = NaiveDateTime::parse_from_str(deadline.trim(), "%d/%m/%Y %H:%M").ok()?;
    Some(bkk().from_local_datetime(&naive).single()?.timestamp_millis())
}

pub fn to_case(d: &Value, cfg: &Config, now: chrono::DateTime<Utc>) -> Case {
    let base = cfg.base();
    let incident_no = s(d, "incident_no");
    let deadline = s(d, "deadline");
    let late_status = s(d, "lateStatus");
    let status = s(d, "status");
    let h = hours_left(&deadline, now);
    let fold = status.to_lowercase();
    Case {
        url: case_url(&base, &incident_no, d.get("id").unwrap_or(&Value::Null)),
        id: s(d, "id"),
        service: s(d, "service"),
        support_group: s(d, "support_group"),
        title: s(d, "problemtopic"),
        owner: s(d, "to_support_name"),
        priority: s(d, "priority_level"),
        deadline_ms: deadline_ms(&deadline),
        hours_left: h,
        urgency: urgency(h, &late_status, cfg.critical_hours, cfg.warning_hours).to_string(),
        closed: cfg.closed_statuses.iter().any(|c| c.trim().to_lowercase() == fold),
        unassigned: cfg.always_status.iter().any(|c| c.trim().to_lowercase() == fold),
        created_at: { let a = s(d, "createDate"); if a.is_empty() { s(d, "createdate") } else { a } },
        reporter: s(d, "employee_name"),
        office: s(d, "office"),
        category: s(d, "category"),
        sub_category: s(d, "sub_category"),
        type_document: s(d, "type_document"),
        category_name: String::new(),
        incident_no,
        deadline,
        late_status,
        status,
    }
}

/// One polling round: ONE report call per month for every service at once
/// (`column=support_group`, `value=<support group>`), current + previous month in parallel,
/// merged by incident number (current month wins), sorted by hours left (no deadline last).
pub async fn fetch_cases(http: &reqwest::Client, cfg: &Config, cookie: &str) -> Result<Vec<Case>, FetchError> {
    let group = cfg.support_group.trim();
    if group.is_empty() {
        return Err(FetchError::Rejected("ยังไม่ได้ตั้ง support group".into()));
    }
    let (m, y) = current_month();
    let pm = prev_month(&m);
    let py = pm[..4].to_string();
    let cur_p = details_payload(&m, &y, "support_group", group);
    let prev_p = details_payload(&pm, &py, "support_group", group);
    let (cur, prev) = tokio::join!(post_details(http, cfg, cookie, &cur_p), post_details(http, cfg, cookie, &prev_p));
    // an expired cookie wins over everything; otherwise any failure fails the round
    for r in [&cur, &prev] {
        if let Err(e @ FetchError::Expired(_)) = r {
            return Err(e.clone());
        }
    }
    let (_, cur) = cur?;
    let (_, prev) = prev?;
    let rows = |b: &Value| b.pointer("/data/details").and_then(Value::as_array).cloned().unwrap_or_default();
    let now = Utc::now();
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for d in rows(&cur).iter().chain(rows(&prev).iter()) {
        let c = to_case(d, cfg, now);
        if c.incident_no.is_empty() || !seen.insert(c.incident_no.clone()) {
            continue;
        }
        out.push(c);
    }
    sort_cases(&mut out);
    Ok(out)
}

pub fn sort_cases(v: &mut [Case]) {
    v.sort_by(|a, b| match (a.hours_left, b.hours_left) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.incident_no.cmp(&b.incident_no),
    });
}

fn short(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urgency_levels() {
        assert_eq!(urgency(Some(-0.1), "", 1.0, 4.0), "overdue");
        assert_eq!(urgency(Some(5.0), "Late", 1.0, 4.0), "overdue");
        assert_eq!(urgency(Some(0.5), "", 1.0, 4.0), "critical");
        assert_eq!(urgency(Some(3.9), "", 1.0, 4.0), "warning");
        assert_eq!(urgency(Some(4.0), "", 1.0, 4.0), "ok");
        assert_eq!(urgency(None, "", 1.0, 4.0), "unknown");
    }

    #[test]
    fn hours() {
        let now = bkk().with_ymd_and_hms(2026, 11, 27, 18, 0, 0).unwrap().with_timezone(&Utc);
        assert_eq!(hours_left("27/11/2026 20:30", now), Some(2.5));
        assert_eq!(hours_left("27/11/2026 17:00", now), Some(-1.0));
        assert_eq!(hours_left("", now), None);
    }

    #[test]
    fn links_and_months() {
        assert_eq!(case_url("https://x", "2026/023850-1", &json!(5)).unwrap(), "https://x/incidents/sub-form/form?id=5");
        assert_eq!(case_url("https://x", "2026/023850", &json!("7")).unwrap(), "https://x/incidents/request/main-incident?id=7");
        assert_eq!(case_url("https://x", "2026/023850", &Value::Null), None);
        assert_eq!(prev_month("2026-01"), "2025-12");
        assert_eq!(prev_month("2026-11"), "2026-10");
    }

    #[test]
    fn case_and_sort() {
        let cfg = Config::default();
        let now = bkk().with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap().with_timezone(&Utc);
        let row = |no: &str, dl: &str, st: &str| json!({"incident_no": no, "id": 1, "deadline": dl, "status": st, "lateStatus": "", "service": "S"});
        let mut v: Vec<Case> = vec![
            to_case(&row("A", "", "รอดำเนินการ Assign"), &cfg, now),
            to_case(&row("B", "30/11/2026 15:00", "Work around"), &cfg, now),
            to_case(&row("C", "30/11/2026 12:30", "Closed"), &cfg, now),
            to_case(&row("D", "30/11/2026 11:00", "Work around"), &cfg, now),
        ];
        sort_cases(&mut v);
        let order: Vec<_> = v.iter().map(|c| (c.incident_no.as_str(), c.urgency.as_str())).collect();
        assert_eq!(order, [("D", "overdue"), ("C", "critical"), ("B", "warning"), ("A", "unknown")]);
        assert!(v[1].closed && !v[0].closed);
        assert!(v[3].unassigned);
    }

    /// Live: `cargo test live -- --ignored --nocapture` after logging in with the app.
    /// Prints counts only, never the cookie.
    #[tokio::test]
    #[ignore]
    async fn live_round() {
        let cfg = Config::default();
        let cookie = crate::secrets::get_cookie().unwrap().expect("log in with the app first");
        let http = client(&cfg);
        let p = ping(&http, &cfg, &cookie).await.map_err(|e| e.message().to_string()).unwrap();
        println!("ping: name={} email={}", p.name.is_some(), p.email.is_some());
        let t = std::time::Instant::now();
        let cases = fetch_cases(&http, &cfg, &cookie).await.map_err(|e| e.message().to_string()).unwrap();
        let mut by: std::collections::BTreeMap<&str, usize> = Default::default();
        for c in &cases { *by.entry(c.urgency.as_str()).or_default() += 1; }
        let svcs: std::collections::BTreeSet<_> = cases.iter().map(|c| c.service.as_str()).collect();
        println!("cases={} services={} urgency={by:?} unassigned={} ({} ms)", cases.len(), svcs.len(),
            cases.iter().filter(|c| c.unassigned).count(), t.elapsed().as_millis());
        println!("first: {:?}", cases.first().map(|c| (&c.incident_no, &c.urgency, c.hours_left, c.url.is_some())));
    }
}

#[cfg(test)]
mod probe_lists {
    //! Live: `cargo test probe_lists -- --ignored --nocapture` — ITSM's code→name lists for one case.
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn lists() {
        let cfg = Config::default();
        let cookie = crate::secrets::get_cookie().unwrap().expect("log in first");
        let http = client(&cfg);
        let cases = fetch_cases(&http, &cfg, &cookie).await.map_err(|e| e.message().to_string()).unwrap();
        let c = cases.iter().find(|c| c.status == "Work around" && c.type_document == "Main").unwrap();
        let (_, d) = checked(http.get(format!("{}/api/main-incident/{}", cfg.base(), c.id)).header("cookie", &cookie)).await.map_err(|e| e.message().to_string()).unwrap();
        let g = |k: &str| d.pointer(&format!("/data/{k}")).and_then(Value::as_str).unwrap_or("").to_string();
        let (svc, sg, cat, sub) = (g("service_assign"), g("support_group_assign"), g("category_workaround"), g("subcategory_workaround"));
        println!("case {} svc={svc} sg={sg} cat={cat} sub={sub} topic={} criteria={} ctype={} impact={} time={:?}/{:?}",
            c.incident_no, g("problemtopic_workaround"), g("criteria_workaround"), g("criteria_type_workaround"), g("business_impact_code_workaround"),
            g("service_time_workaround"), g("service_time_assigne"));
        let base = format!("{}/api/common/", cfg.base());
        let tries = [
            ("category/list", json!({"service": svc})),
            ("sub-category/list", json!({"service": svc, "supportGroup": sg, "category": cat})),
            ("problem-topic/list", json!({"service": svc, "supportGroup": sg, "category": cat, "subcategory": sub})),
            ("criteria/list", json!({"criteriaType": g("criteria_type_workaround"), "businessImpact": g("business_impact_code_workaround")})),
        ];
        for (path, body) in tries {
            let r = checked(http.post(format!("{base}{path}")).header("cookie", &cookie).json(&body)).await;
            match r {
                Ok((_, b)) => {
                    let data = b.get("data").cloned().unwrap_or(Value::Null);
                    let first = data.as_array().and_then(|a| a.first().cloned());
                    println!("\n{path}: {} items; first = {}", data.as_array().map_or(0, |a| a.len()),
                        first.map(|f| f.to_string().chars().take(300).collect::<String>()).unwrap_or_default());
                }
                Err(e) => println!("\n{path}: ERR {}", e.message()),
            }
        }
    }
}
