//! Mock mode — `npm run dev:mock` (env `CASEASK_MOCK=1`): no ITSM, no login window, made-up cases.
//!
//! Deadlines are fixed relative to the moment the app started, and checks run every ~20 s,
//! so within the first few minutes you see the real alert flow:
//! - round 1 only records the list (silent, as in real use)
//! - ~1 min: M-004 turns "ใกล้เลท", M-005 goes "เลยกำหนด" (with sound) after ~2 min
//! - ~1 min: new case M-101 arrives; ~2 min: new case M-102 arrives already "ใกล้เลท"
//! - ~3 min: M-007 turns "เฝ้าระวัง" (colour only, no alert)

use crate::config::Config;
use crate::itsm::{self, Case};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

static START_MS: OnceLock<i64> = OnceLock::new();
static ROUND: AtomicU32 = AtomicU32::new(0);
static LOGGED_IN: AtomicBool = AtomicBool::new(true);

pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("CASEASK_MOCK").map(|v| v == "1").unwrap_or(false))
}

pub fn logged_in() -> bool {
    LOGGED_IN.load(Ordering::SeqCst)
}

pub fn set_logged_in(v: bool) {
    LOGGED_IN.store(v, Ordering::SeqCst);
    if v {
        ROUND.store(0, Ordering::SeqCst);
    }
}

pub fn profile() -> itsm::Profile {
    itsm::Profile {
        name: Some("ผู้ใช้ทดสอบ (MOCK)".into()),
        email: Some("mock.user@example.com".into()),
        employee_id: Some("0000000".into()),
    }
}

/// Seconds between checks in mock mode.
pub const INTERVAL_SECS: u64 = 20;

fn deadline(start: i64, minutes: i64) -> String {
    let t = chrono::DateTime::from_timestamp_millis(start + minutes * 60_000)
        .unwrap_or_default()
        .with_timezone(&itsm::bkk());
    t.format("%d/%m/%Y %H:%M").to_string()
}

pub fn cases(cfg: &Config) -> Vec<Case> {
    let start = *START_MS.get_or_init(|| chrono::Utc::now().timestamp_millis());
    let round = ROUND.fetch_add(1, Ordering::SeqCst) + 1;
    const HRM: &str = "Human Resource Management";
    const SRM: &str = "Store Retention Management";
    const STM: &str = "Store Time Management";
    const WHM: &str = "Warehouse Management";

    // (no, service, status, title, owner, priority, minutes to deadline — None = no SLA)
    let mut rows: Vec<(&str, &str, &str, &str, &str, &str, Option<i64>)> = vec![
        ("M-001", HRM, "Work around", "อนุมัติใบลาค้างในขั้นหัวหน้างาน", "วิภา ส.", "S2", Some(-80)),
        ("M-002", STM, "Work around", "ระบบลงเวลาไม่บันทึกเวลาออกงาน", "สมชาย ก.", "S2", Some(-10)),
        ("M-003", SRM, "Work around", "สมาชิกสะสมแต้มที่สาขาไม่ได้", "นวริศ ร.", "S2", Some(25)),
        ("M-004", STM, "Assign", "กะงานพนักงานสาขาแสดงซ้ำ", "สมชาย ก.", "S3", Some(61)),
        ("M-005", HRM, "Work around", "ข้อมูลพนักงานใหม่ไม่ซิงก์", "วิภา ส.", "S3", Some(2)),
        ("M-006", SRM, "Work around", "คูปองสมาชิกหมดอายุก่อนกำหนด", "นวริศ ร.", "S4", Some(210)),
        ("M-007", WHM, "Work around", "ใบรับสินค้าคลังไม่ตัดสต็อก", "ปกรณ์ ท.", "S3", Some(243)),
        ("M-008", HRM, "Work around", "เพิ่มสิทธิ์ผู้ใช้ใหม่ในระบบ HR", "วิภา ส.", "S4", Some(28 * 60)),
        ("M-009", WHM, "รอดำเนินการ Assign", "พิมพ์ใบหยิบสินค้าไม่ออก", "", "ไม่ระบุ", None),
        ("M-010", STM, "รอดำเนินการ Assign", "สรุปชั่วโมงทำงานรายเดือนไม่ออก", "", "ไม่ระบุ", None),
        ("M-011", SRM, "Closed", "แต้มสมาชิกไม่ตัดหลังแลกของ", "นวริศ ร.", "S3", Some(60)),
        ("M-012", WHM, "Work around", "ตำแหน่งจัดเก็บสินค้าแสดงผิดโซน", "ปกรณ์ ท.", "S4", Some(10 * 60)),
    ];
    if round >= 3 {
        rows.push(("M-101", STM, "รอดำเนินการ Assign", "ลงเวลาเข้างานผ่านแอปไม่ได้", "", "S3", Some(5 * 60)));
    }
    if round >= 6 {
        rows.push(("M-102", HRM, "Assign", "คำนวณ OT ผิดในรอบจ่ายล่าสุด", "วิภา ส.", "S2", Some(45)));
    }

    let now = chrono::Utc::now();
    let base = cfg.base();
    let mut out: Vec<Case> = rows
        .iter()
        .enumerate()
        .map(|(i, (no, svc, status, title, owner, prio, mins))| {
            let d: Value = json!({
                "incident_no": no, "id": 900_000 + i, "service": svc, "support_group": cfg.support_group,
                "status": status, "problemtopic": title, "to_support_name": owner, "priority_level": prio,
                "deadline": mins.map(|m| deadline(start, m)).unwrap_or_default(), "lateStatus": "",
                "createDate": "", "employee_name": "ผู้แจ้ง (ตัวอย่าง)", "office": "", "type_document": "Main",
            });
            let mut c = itsm::to_case(&d, cfg, now);
            c.url = Some(base.clone()); // made-up cases: open the ITSM home page
            c.category_name = category_for(no).to_string();
            c
        })
        .collect();
    itsm::sort_cases(&mut out);
    out
}

/// Made-up categories: a couple per service, a few cases left without (not assigned yet).
fn category_for(no: &str) -> &'static str {
    match no {
        "M-001" | "M-102" | "M-002" => "Application",
        "M-005" | "M-008" => "Data Correction",
        "M-010" | "M-004" => "Report",
        "M-101" | "M-003" | "M-006" => "Interface",
        "M-011" | "M-007" => "Hardware",
        _ => "",
    }
}

/// Made-up system names for the details panel.
fn system_for(no: &str) -> &'static str {
    match no {
        "M-001" | "M-102" => "Leave & Approval",
        "M-005" | "M-008" => "HR Master Data",
        "M-002" | "M-010" => "Time Attendance",
        "M-004" | "M-101" => "Shift Planning",
        "M-003" | "M-011" => "Member Point (CRM)",
        "M-006" => "Coupon Engine",
        "M-007" | "M-012" => "Warehouse Management System",
        _ => "",
    }
}

/// Details panel in mock mode.
pub fn detail(c: &Case) -> crate::details::CaseDetail {
    let mut d = crate::details::CaseDetail::default();
    d.incident_no = c.incident_no.clone();
    d.fetched_at = chrono::Utc::now().timestamp_millis();
    d.status = c.status.clone();
    d.service_name = c.service.clone();
    d.support_group = c.support_group.clone();
    d.support_manager = "ผู้จัดการทดสอบ".into();
    d.to_support_name = c.owner.clone();
    d.system_name = system_for(&c.incident_no).to_string();
    d.system_code = if d.system_name.is_empty() { String::new() } else { "MOCK".into() };
    d.category = c.category_name.clone();
    d.sub_category = "Web".into();
    d.problem_topic = c.title.clone();
    d.criteria = ">=2000 สาขา".into();
    d.business_impact = "Minor".into();
    d.level = c.priority.clone();
    d.resolution_time = "48".into();
    d.support_time = "8.5x5".into();
    d.deadline = c.deadline.clone();
    d.description = format!("รายละเอียด: {} (ข้อมูลตัวอย่าง)
รหัสร้าน 08148 แจ้งว่าเกิดปัญหาตั้งแต่เช้า รบกวนตรวจสอบด้วยครับ

IP Address", c.title);
    d.reporter = crate::details::Person {
        name: "ผู้แจ้ง ตัวอย่าง".into(),
        position: "เจ้าหน้าที่อาวุโส".into(),
        department: "ฝ่ายตรวจสอบมาตรฐานระบบร้าน".into(),
        division: "สำนัก Store Business Operations".into(),
    };
    d
}
