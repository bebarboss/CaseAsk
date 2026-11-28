# CaseAsk

แอปเดสก์ท็อป Windows เฝ้าเคส incident ใน ITSM แล้วเตือนก่อนเคสหลุด SLA ทำงานในเครื่องผู้ใช้อย่างเดียว ไม่มี AI / RAG
(Tauri 2 + Rust + React)

- หน้าต่างหลัก: การ์ดแยกตาม service, Category เป็นรายการย่อยใต้แต่ละ service, ตัวกรองระดับ, ค้นหา, ตารางเคสเรียงตามเวลาที่เหลือ — คลิกแถวเพื่อเปิดแผงรายละเอียดด้านขวา (System Name, Category, หัวข้อปัญหา, Criteria, Impact, Level, Resolution/Support Time, Deadline, รายละเอียดปัญหา)
- วิดเจ็ต 320×320 อยู่บนสุด ปักไว้มุมขวาล่างของจอหลักเสมอ แถบหัวแสดงจำนวน เลยกำหนด / ใกล้เลท / เฝ้าระวัง และกระดิ่ง (กดดูประวัติการแจ้งเตือน ตัวเลขแดง = ยังไม่อ่าน) ย่อเหลือแถบหัวได้ — เปิดหน้าต่างหลักแล้ววิดเจ็ตจะหลบ ปิดหน้าต่างหลักแล้ววิดเจ็ตกลับมาแบบย่อเสมอ
- System tray: เปิดหน้าต่างหลัก / แสดง-ซ่อนวิดเจ็ต / ล็อกเอาท์ / ออกจากแอป — ปิดหน้าต่าง (X) = ซ่อน แอปยังเฝ้าอยู่
- แจ้งเตือนบนเครื่อง: เคสใหม่, เข้าช่วงใกล้เลท, เลยกำหนด (มีเสียง) เคสละครั้งต่อการเปลี่ยนระดับ คลิกแล้วเปิดเคสในเบราว์เซอร์
- อัปเดตในแอปผ่าน GitHub Releases, เปิดเองตอนเปิดเครื่อง (ค่าเริ่มต้นเปิด)

## ระดับความด่วน

| ระดับ | เงื่อนไข (ปรับในตั้งค่า › แจ้งเตือน) | ป้าย |
|---|---|---|
| overdue | `hours_left < 0` หรือ ITSM ใส่ `lateStatus` | เลยกำหนด |
| critical | `< 1 ชม.` | ใกล้เลท |
| warning | `< 4 ชม.` | เฝ้าระวัง |
| ok | มากกว่านั้น | ปกติ |
| unknown | ไม่มี deadline | ยังไม่มี SLA |

นับถอยหลังคำนวณใหม่ทุกนาทีในหน้าเว็บ ไม่ต้องยิง API

## ต้องมีในเครื่อง

- Node.js 20+ และ npm
- Rust (stable) + Visual Studio Build Tools (C++)
- WebView2 Runtime (Windows 10/11 มีอยู่แล้ว)

## Dev

```powershell
npm install
npm run tauri dev
```

- ตอน dev แจ้งเตือนจะขึ้นในนาม PowerShell (Windows ยอมให้แจ้งเตือนเฉพาะแอปที่ติดตั้งแล้ว) ตัวติดตั้งจริงขึ้นในนาม CaseAsk
- ตอน dev แอปจะไม่เปิด "เปิดเองตอนเปิดเครื่อง" ให้อัตโนมัติ (กันไม่ให้ไปลงทะเบียน `target\debug\caseask.exe`) — สวิตช์ในตั้งค่ายังกดเองได้
- ตอน dev ไม่เช็กอัปเดตตอนเปิดแอป

### ดูการแจ้งเตือนด้วยข้อมูลตัวอย่าง

- **ตั้งค่า › แจ้งเตือน › ทดสอบการแจ้งเตือน** — เด้งตัวอย่าง 3 แบบทันที (เคสใหม่ / ใกล้เลท / เลยกำหนดพร้อมเสียง) และเก็บในประวัติพร้อมป้าย "ทดสอบ"
- **Mock mode** — ไม่ต่อ ITSM ไม่ต้องล็อกอิน ใช้เคสสมมติที่ deadline เดินตามเวลาจริง เช็กทุก 20 วิ:

  ```powershell
  npm run dev:mock
  ```

  รอบแรกแค่จำรายการ (ไม่เด้ง) จากนั้นภายใน 2–3 นาทีจะเห็น: M-101 เคสใหม่, M-004 เข้าช่วงใกล้เลท, M-005 เลยกำหนด (มีเสียง), M-102 เคสใหม่ที่ใกล้เลททันที
  Mock mode ไม่แตะคุกกี้จริงและไม่บันทึก service สมมติลงรายชื่อ service จริง

ทดสอบฝั่ง Rust (คำนวณชั่วโมง / ระดับ / ลิงก์เคส / การเรียง / กติกาแจ้งเตือน):

```powershell
cd src-tauri
cargo test
# ยิง ITSM จริงหนึ่งรอบด้วยคุกกี้ที่แอปเก็บไว้ (ต้องล็อกอินผ่านแอปก่อน) — พิมพ์แค่จำนวน ไม่พิมพ์คุกกี้
cargo test live -- --ignored --nocapture
```

## Build

```powershell
npm run tauri build
```

ได้ตัวติดตั้ง `src-tauri\target\release\bundle\nsis\CaseAsk_<เวอร์ชัน>_x64-setup.exe` (ติดตั้งแบบผู้ใช้คนเดียว ไม่ต้องใช้สิทธิ์ admin)

ถ้าจะได้ไฟล์อัปเดต (`.sig`) ด้วย ต้องตั้งกุญแจเซ็นก่อน:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = "$env:USERPROFILE\.tauri\caseask-updater.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
npm run tauri build
```

## Release (อัปเดตอัตโนมัติ)

ใช้แบบเดียวกับ DocAsk: ติดตั้งครั้งแรกด้วย setup.exe ครั้งต่อไปแอปเจอ `latest.json` แล้วอัปเดตในแอปเอง (ตรวจลายเซ็นด้วย public key ใน `tauri.conf.json`)

**ตั้งค่าครั้งเดียว**

1. กุญแจเซ็นอยู่ที่ `%USERPROFILE%\.tauri\caseask-updater.key` (ไม่มีรหัสผ่าน) — **อย่าทำหาย อย่า commit** ถ้าหาย เครื่องที่ติดตั้งแล้วจะรับอัปเดตใหม่ไม่ได้
2. GitHub repo › Settings › Secrets and variables › Actions › New repository secret
   `TAURI_SIGNING_PRIVATE_KEY` = เนื้อหาไฟล์ `caseask-updater.key`
3. แอปเช็กอัปเดตที่ `https://github.com/bebarboss/caseask/releases/latest/download/latest.json` เป็นค่าเริ่มต้น
   ถ้า repo ชื่ออื่น workflow จะใส่ URL ของ repo นั้นให้เองตอน build (`CASEASK_UPDATE_URL`)

**ปล่อยเวอร์ชันใหม่ผ่าน GitHub**

```powershell
# 1) แก้ "version" ใน package.json เช่น 0.2.0 แล้ว commit
git tag v0.2.0
git push origin v0.2.0
```

`.github/workflows/release.yml` จะ build ตัวติดตั้งที่เซ็นแล้ว + `latest.json` แล้วสร้าง GitHub Release ให้ (tag ต้องตรงกับเวอร์ชันใน package.json)

**ปล่อยเองบน server ภายใน (ไม่ใช้ GitHub)**

```powershell
.\scripts\release.ps1 -BaseUrl https://<server>/caseask -Notes "แก้บั๊ก"
```

ได้โฟลเดอร์ `release\<เวอร์ชัน>\` (setup.exe + latest.json) อัปโหลดทั้งโฟลเดอร์ไปที่ BaseUrl
ตัวที่ build ด้วยสคริปต์นี้จะเช็กอัปเดตที่ `<BaseUrl>/latest.json`

## ITSM API ที่ใช้

| ใช้ทำอะไร | เรียก |
|---|---|
| ดึงเคสทุก service ในครั้งเดียว | `POST /api/report/performance/details` body `{"month":"YYYY-MM","year":"YYYY","column":"support_group","value":"Application Support"}` — รอบละ 2 ครั้ง (เดือนนี้ + เดือนก่อน) รวมกันด้วยเลขเคส |
| รายละเอียดเคส (Category, System Name ฯลฯ) | `GET /api/main-incident/{id}` (sub-form: `/api/sub-incident/{id}`) — ดึงเบื้องหลังเฉพาะเคสใหม่/สถานะเปลี่ยน ทีละ 6, เก็บในหน่วยความจำ; แผงรายละเอียดดึงสดทุกครั้งที่เปิด |
| แปลงรหัสเป็นชื่อ | `POST /api/common/category/list`, `sub-category/list`, `problem-topic/list`, `criteria/list` (จำไว้ทั้ง session) |
| เช็กคุกกี้ + ชื่อ/อีเมลผู้ใช้ | `GET /api/auth/ping` → `data.name`, `data.email`, `data.employeeID` |

- `column=service` กับ `value` ว่างได้ 0 รายการ จึงใช้ `support_group` แทน (ได้ผลเท่ากับ itsm-watcher ที่กรอง support group `Application Support`) เปลี่ยน support group ได้ที่ ตั้งค่า › ทั่วไป
- เช็กทุก 50–70 วิแบบสุ่ม
- 401/403, โดน redirect, ได้หน้าเว็บแทน JSON → **ต้องล็อกอินใหม่** หยุดเช็กจนกว่าจะล็อกอิน
- เน็ตหลุด, timeout, 5xx → **เชื่อมต่อไม่ได้** เก็บข้อมูลล่าสุดไว้พร้อมเวลา ลองใหม่รอบถัดไป ไม่เด้งหน้าล็อกอิน

## ล็อกอิน

ไม่มีสิทธิ์ตั้งค่า Entra ID จึงไม่ใช้ OAuth: แอปเปิดหน้าต่างแสดงหน้า ITSM จริงให้ล็อกอินผ่าน Entra + MFA ตามปกติ
พอกลับมาที่โดเมน ITSM แอปอ่านคุกกี้ (`cookies_for_url`) ถาม `/api/auth/ping` ว่าใช้ได้ไหม ถ้าได้ก็เก็บแล้วปิดหน้าต่างเอง
ล็อกเอาท์ = ลบคุกกี้ใน Credential Manager + ล้างคุกกี้ของ webview + หยุดเช็ก

## ที่เก็บข้อมูล

| อะไร | ที่ไหน |
|---|---|
| ค่าตั้งค่า (ที่อยู่ ITSM, service ที่เลือก, เกณฑ์, ธีม, ตำแหน่งวิดเจ็ต) | `%APPDATA%\th.co.gosoft.caseask\config.json` |
| รายชื่อ service ที่เคยเห็นในข้อมูล | `%APPDATA%\th.co.gosoft.caseask\services.json` |
| เคสไหนเตือนระดับไหนไปแล้ว | `%APPDATA%\th.co.gosoft.caseask\alerts.json` |
| ประวัติการแจ้งเตือน (200 รายการล่าสุด) | `%APPDATA%\th.co.gosoft.caseask\alert-history.json` |
| คุกกี้ ITSM | Windows Credential Manager → Generic Credentials → `CaseAsk/ITSM session` (แบ่งเป็น `part-0`, `part-1`, … เพราะ entry หนึ่งเก็บได้ไม่เกิน 2.5 KB) |

ไม่มีคุกกี้หรือ URL ภายในบริษัทฝังในโค้ด นอกจากค่าเริ่มต้นของที่อยู่ ITSM ซึ่งแก้ได้ในแอป

## ความปลอดภัย

- HTTP ทั้งหมดอยู่ใน Rust (`reqwest`) หน้าเว็บคุยผ่าน Tauri command/event เท่านั้น CSP ห้ามหน้าเว็บยิงออกนอกแอป
- capability ให้หน้าต่างหลักกับวิดเจ็ตแค่ `core:default` + ลากหน้าต่าง; หน้าต่างล็อกอินแสดงเว็บ ITSM จริงจึงไม่ได้ capability ใด ๆ
- ลิงก์เคสเปิดในเบราว์เซอร์หลักผ่านคำสั่ง Rust ที่ยอมเปิดเฉพาะลิงก์ใต้ที่อยู่ ITSM ที่ตั้งไว้
- หน้าเว็บรู้แค่ว่า "มีคุกกี้แล้ว / ยังไม่มี" ไม่เห็นค่าคุกกี้
- ปิด `freezePrototype` ของ Tauri ไว้ เพราะมันถูกฉีดเข้าหน้า ITSM ในหน้าต่างล็อกอินด้วยและทำให้หน้า ITSM (React) พังเป็นจอขาว

## โครงโค้ด

| ไฟล์ | หน้าที่ |
|---|---|
| `src-tauri/src/auth.rs` | หน้าต่างล็อกอิน, จับคุกกี้, ล็อกเอาท์ |
| `src-tauri/src/secrets.rs` | เก็บคุกกี้ใน Credential Manager |
| `src-tauri/src/itsm.rs` | เรียก ITSM, คำนวณ hours_left / ระดับ / ลิงก์เคส |
| `src-tauri/src/poller.rs` | รอบเช็ก 50–70 วิ, สถานะการเชื่อมต่อ, event `cases-updated` / `status-changed` |
| `src-tauri/src/notify.rs` | กติกาแจ้งเตือน + toast ของ Windows |
| `src-tauri/src/windows.rs` | หน้าต่างหลัก, วิดเจ็ต, system tray |
| `src-tauri/src/updater.rs` | อัปเดตในแอป |
| `src/pages/Main.tsx`, `Widget.tsx`, `Settings.tsx` | หน้าจอ |
| `src/i18n/th.ts` | ข้อความ UI ทั้งหมด |

## แจ้งเตือนทาง Teams (Phase 7 — ฝั่งแอป)

ตั้งค่า › Teams: เปิดสวิตช์ "รับแจ้งเตือนทาง Teams" แล้วกด "ทดสอบการเชื่อมต่อ" เมื่อเปิดใช้ แอปจะยิงไปลงทะเบียนกับเซิร์ฟเวอร์กลางเอง: ตอนล็อกอินสำเร็จ, ตอนเปลี่ยน service ที่เลือก, และตอนเปิดแอป เซิร์ฟเวอร์กลางคือตัวดึง ITSM แล้วส่งการ์ดเข้าแชทส่วนตัว Teams ของแต่ละคน (สเปกเซิร์ฟเวอร์อยู่ใน `caseask-server-prompt.md` ซึ่งไม่ขึ้น repo)

สัญญาระหว่างแอป ↔ เซิร์ฟเวอร์ (ถ้า build ฝังโทเคนไว้ จะแนบ `Authorization: Bearer <SHARED_TOKEN>` ด้วย ถ้าไม่มีก็ไม่แนบ):

| คำขอ | เมื่อไหร่ | body |
|---|---|---|
| `POST /api/register` | ล็อกอิน / เปลี่ยน service / เปิดแอป | `{ "cookie": "<ITSM session>", "services": ["..."] }` |
| `POST /api/unregister` | ล็อกเอาท์ | `{ "cookie": "<ITSM session>" }` |

- โทเคนเป็นตัวเลือก ฝังมากับ build เท่านั้น (ไม่มีช่องให้กรอกในแอป) เซิร์ฟเวอร์ที่ไม่ใช้โทเคนก็ไม่ต้องตั้ง
- คุกกี้ส่งเฉพาะในเนื้อหา body ไม่ติดใน header และเซิร์ฟเวอร์ต้องยืนยันด้วย `/api/auth/ping` ก่อนเพื่อรู้อีเมลจริง (กันปลอมเป็นคนอื่น)
- `services` = service ที่เลือกไว้สำหรับหน้าต่างหลัก ถ้ายังไม่ได้เลือก (แอปแสดงทุก service) จะส่งทุก service ที่เคยเห็น
- ปิดสวิตช์หรือล็อกเอาท์ → แอปเรียก `/api/unregister` ให้เซิร์ฟเวอร์หยุดส่ง

### ฝังที่อยู่เซิร์ฟเวอร์มากับแอป (ให้ผู้ใช้ไม่ต้องกรอก)

ตั้ง secret ใน repo Settings › Secrets and variables › Actions แล้ว tag release ใหม่ ค่าจะถูกฝังเข้าไฟล์ติดตั้งตอน build (ผ่าน `option_env!` ใน Rust ไม่ลงซอร์สโค้ด จึงไม่หลุดใน repo):

| Secret | จำเป็น | ค่า |
|---|---|---|
| `CASEASK_TEAMS_SERVER_URL` | ต้องมี | ที่อยู่ HTTPS ของเซิร์ฟเวอร์กลาง |
| `CASEASK_TEAMS_TOKEN` | ตัวเลือก | โทเคนลับ (SHARED_TOKEN) ถ้าเซิร์ฟเวอร์ใช้ |

เมื่อฝัง URL แล้ว หน้า ตั้งค่า › Teams จะซ่อนช่องที่อยู่เซิร์ฟเวอร์ เหลือแค่สวิตช์เปิด/ปิดกับปุ่มทดสอบ — ผู้ใช้แค่เปิดสวิตช์ โทเคนไม่มีช่องให้กรอก ฝังผ่าน secret อย่างเดียว ถ้าไม่ตั้ง `CASEASK_TEAMS_SERVER_URL` หน้านี้จะโชว์ช่องที่อยู่เซิร์ฟเวอร์ให้กรอกเอง (สำหรับ dev)

> **quick tunnel เปลี่ยน URL ทุก restart:** ถ้าเซิร์ฟเวอร์ใช้ `cloudflared` แบบ quick tunnel ที่อยู่จะเปลี่ยนทุกครั้งที่เปิดใหม่ ต้องอัปเดต secret `CASEASK_TEAMS_SERVER_URL` แล้ว tag release ใหม่ (เครื่องผู้ใช้รับผ่านอัปเดตอัตโนมัติ) หรือทำ named tunnel ให้ได้โดเมนคงที่เพื่อเลี่ยงปัญหานี้
>
> **โทเคนในไฟล์ติดตั้ง:** release เป็น public ใครโหลดไฟล์ติดตั้งไปก็แกะโทเคนออกได้ แต่เซิร์ฟเวอร์ยังบังคับยืนยันคุกกี้ ITSM ผ่าน `/api/auth/ping` อยู่ คนที่มีแค่โทเคนแต่ไม่มีคุกกี้ที่ใช้ได้จึงลงทะเบียนหรือดึงข้อมูลไม่ได้
