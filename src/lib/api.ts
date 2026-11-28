// Typed wrappers around Tauri commands/events. The frontend never makes HTTP requests.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Theme = "light" | "dark" | "system";

export type Config = {
  itsmUrl: string;
  supportGroup: string;
  alwaysStatus: string[];
  closedStatuses: string[];
  criticalHours: number;
  warningHours: number;
  theme: Theme;
  mainServices: string[] | null;
  widgetServices: string[] | null;
  notifyNew: boolean;
  notifyCritical: boolean;
  notifyOverdue: boolean;
  widgetVisible: boolean;
  widgetCollapsed: boolean;
  autostartInitialized: boolean;
  teamsEnabled: boolean;
  teamsServerUrl: string;
};

export type AuthStatus = { loggedIn: boolean; expired: boolean; userName: string | null; email: string | null; loginOpen: boolean };
export type LoginState = { phase: "open" | "checking" | "done" | "cancelled" | "offline"; message: string | null };

export type Urgency = "overdue" | "critical" | "warning" | "ok" | "unknown";
export type Case = {
  incidentNo: string;
  id: string;
  url: string | null;
  service: string;
  supportGroup: string;
  status: string;
  title: string;
  owner: string;
  priority: string;
  deadline: string;
  deadlineMs: number | null;
  hoursLeft: number | null;
  urgency: Urgency;
  lateStatus: string;
  closed: boolean;
  unassigned: boolean;
  createdAt: string;
  reporter: string;
  office: string;
  category: string;
  subCategory: string;
  typeDocument: string;
  /** Category name from the case page; "" until fetched or not set in ITSM yet */
  categoryName: string;
};
export type CaseDetail = {
  incidentNo: string;
  fetchedAt: number;
  status: string;
  step: string;
  serviceName: string;
  supportGroup: string;
  supportManager: string;
  toSupportName: string;
  systemName: string;
  systemCode: string;
  category: string;
  subCategory: string;
  problemTopic: string;
  criteria: string;
  businessImpact: string;
  policy: string;
  level: string;
  resolutionTime: string;
  supportTime: string;
  deadline: string;
  description: string;
  createdAt: string;
  reporter: { name: string; position: string; department: string; division: string };
};
export type Snapshot = {
  fetchedAt: number;
  cases: Case[];
  services: string[];
  criticalHours: number;
  warningHours: number;
  /** made-up data (npm run dev:mock) */
  mock: boolean;
};
export type ConnState = "checking" | "ok" | "offline" | "expired" | "loggedOut";
export type ConnStatus = {
  state: ConnState;
  message: string | null;
  lastOkAt: number | null;
  lastTryAt: number | null;
  nextAt: number | null;
};
export type PollState = { status: ConnStatus; snapshot: Snapshot | null };
export type ServiceList = { names: string[]; updatedAt: number | null };
export type UpdateInfo = { available: boolean; currentVersion: string; version: string | null; notes: string | null; date: string | null };
export type TeamsInfo = { baked: boolean; hasToken: boolean; serverLabel: string };
export type UpdateProgress = { downloaded: number; total: number | null; done: boolean };
export type AlertKind = "new" | "critical" | "overdue" | "summary";
export type HistoryItem = {
  at: number;
  kind: AlertKind;
  incidentNo: string | null;
  title: string;
  body: string;
  url: string | null;
  demo: boolean;
};
export type HistoryView = { items: HistoryItem[]; unread: number };
export type AppError = { code: string; message: string };

export const errText = (e: unknown) =>
  typeof e === "object" && e && "message" in e ? String((e as AppError).message) : String(e);

export const api = {
  getConfig: () => invoke<Config>("get_config"),
  saveConfig: (config: Config) => invoke<Config>("save_config", { config }),
  authStatus: () => invoke<AuthStatus>("auth_status"),
  startLogin: () => invoke<void>("start_login"),
  cancelLogin: () => invoke<void>("cancel_login"),
  logout: () => invoke<void>("logout"),
  pollState: () => invoke<PollState>("poll_state"),
  refreshNow: () => invoke<void>("refresh_now"),
  serviceList: () => invoke<ServiceList>("service_list"),
  refetchServices: () => invoke<ServiceList>("refetch_services"),
  caseDetail: (incidentNo: string) => invoke<CaseDetail>("case_detail", { incidentNo }),
  openItsm: (url: string) => invoke<void>("open_itsm", { url }),
  showMain: () => invoke<void>("show_main"),
  setWidgetVisible: (visible: boolean) => invoke<void>("set_widget_visible", { visible }),
  widgetVisible: () => invoke<boolean>("widget_visible"),
  setWidgetCollapsed: (collapsed: boolean) => invoke<void>("set_widget_collapsed", { collapsed }),
  alertHistory: () => invoke<HistoryView>("alert_history"),
  markAlertsRead: () => invoke<void>("mark_alerts_read"),
  clearAlertHistory: () => invoke<void>("clear_alert_history"),
  testAlerts: () => invoke<void>("test_alerts"),
  teamsInfo: () => invoke<TeamsInfo>("teams_info"),
  saveTeamsToken: (token: string) => invoke<void>("save_teams_token", { token }),
  teamsTest: () => invoke<string>("teams_test"),
  getAutostart: () => invoke<boolean>("get_autostart"),
  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
};

const sub = <T,>(name: string) => (cb: (p: T) => void): Promise<UnlistenFn> => listen<T>(name, (e) => cb(e.payload));
export const on = {
  authChanged: sub<AuthStatus>("auth-changed"),
  casesUpdated: sub<Snapshot | null>("cases-updated"),
  statusChanged: sub<ConnStatus>("status-changed"),
  loginState: sub<LoginState>("login-state"),
  configChanged: sub<Config>("config-changed"),
  widgetVisible: sub<{ visible: boolean }>("widget-visible"),
  updateProgress: sub<UpdateProgress>("update-progress"),
  alertsChanged: sub<HistoryView>("alerts-changed"),
};

export function applyTheme(t: Theme) {
  document.documentElement.dataset.theme = t;
}

/** "19:58" in local time */
export const hhmm = (ms: number | null | undefined) =>
  ms ? new Date(ms).toLocaleTimeString("th-TH", { hour: "2-digit", minute: "2-digit", hour12: false }) : "—";

/** Urgency recomputed from the deadline at `now` (same rules as Rust itsm::urgency). */
export function liveUrgency(c: Case, now: number, criticalHours: number, warningHours: number): { hoursLeft: number | null; urgency: Urgency } {
  if (c.deadlineMs == null) return { hoursLeft: null, urgency: c.lateStatus.trim() ? "overdue" : "unknown" };
  const h = (c.deadlineMs - now) / 3_600_000;
  const urgency: Urgency = c.lateStatus.trim() || h < 0 ? "overdue" : h < criticalHours ? "critical" : h < warningHours ? "warning" : "ok";
  return { hoursLeft: h, urgency };
}

/** "2d 5h" / "5h 30m" / "25m" left, "เลย 1h 20m" when overdue, "—" without a deadline. */
export function leftText(hoursLeft: number | null): string {
  if (hoursLeft == null) return "—";
  const t = unitText(Math.floor(Math.abs(hoursLeft) * 60));
  return hoursLeft < 0 ? `เลย ${t}` : t;
}

const DAY_MINS = 24 * 60;
/** a day or more: days + hours (minutes don't matter at this range); under a day: hours + minutes */
function unitText(mins: number): string {
  if (mins >= DAY_MINS) {
    const d = Math.floor(mins / DAY_MINS);
    const h = Math.floor((mins % DAY_MINS) / 60);
    return h ? `${d}d ${h}h` : `${d}d`;
  }
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m ? `${h}h ${m}m` : `${h}h`;
}

/** time left for the widget (never negative): same units as leftText */
export function leftWords(hoursLeft: number): string {
  return unitText(Math.max(0, Math.floor(hoursLeft * 60)));
}

/** "30/11/2026 15:18" → "30/11 15:18" */
export const shortDeadline = (d: string) => {
  const m = d.match(/^(\d{1,2}\/\d{1,2})\/\d{4}\s+(\d{1,2}:\d{2})/);
  return m ? `${m[1]} ${m[2]}` : d || "—";
};

/** "14:05" today, "27/11 14:05" otherwise */
export function whenText(ms: number): string {
  const d = new Date(ms);
  const t = d.toLocaleTimeString("th-TH", { hour: "2-digit", minute: "2-digit", hour12: false });
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return t;
  return `${String(d.getDate()).padStart(2, "0")}/${String(d.getMonth() + 1).padStart(2, "0")} ${t}`;
}
