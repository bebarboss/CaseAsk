// One hook both windows use: config, login, connection status, last snapshot and a
// minute clock. Countdowns/urgency are recomputed every minute here — no API call.
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  api, applyTheme, liveUrgency, on,
  type AuthStatus, type Case, type Config, type ConnStatus, type LoginState, type Snapshot, type Urgency,
} from "./api";

export type LiveCase = Case & { liveHours: number | null; level: Urgency };

/** ticks on every minute boundary */
function useMinuteClock() {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    let iv: number | undefined;
    const t = window.setTimeout(() => {
      setNow(Date.now());
      iv = window.setInterval(() => setNow(Date.now()), 60_000);
    }, 60_000 - (Date.now() % 60_000) + 50);
    return () => { window.clearTimeout(t); if (iv) window.clearInterval(iv); };
  }, []);
  return now;
}

export function useAppData() {
  const [config, setConfig] = useState<Config | null>(null);
  const [auth, setAuth] = useState<AuthStatus | null>(null);
  const [status, setStatus] = useState<ConnStatus | null>(null);
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [login, setLogin] = useState<LoginState | null>(null);
  const [loginUrl, setLoginUrl] = useState<string | null>(null);
  const now = useMinuteClock();

  useEffect(() => {
    api.getConfig().then((c) => { setConfig(c); applyTheme(c.theme); });
    api.authStatus().then(setAuth);
    api.pollState().then((s) => { setStatus(s.status); setSnapshot(s.snapshot); });
    const subs = [
      on.configChanged((c) => { setConfig(c); applyTheme(c.theme); }),
      on.authChanged(setAuth),
      on.statusChanged((s) => { setStatus(s); api.authStatus().then(setAuth); }),
      on.casesUpdated(setSnapshot),
      on.loginState((s) => {
        if (s.phase === "open" && s.message) { setLoginUrl(s.message); return; }
        if (s.phase === "open") setLoginUrl(null);
        setLogin(s);
      }),
    ];
    return () => subs.forEach((p) => p.then((f) => f()));
  }, []);

  const saveConfig = useCallback(async (patch: Partial<Config>) => {
    const cur = config ?? (await api.getConfig());
    const next = await api.saveConfig({ ...cur, ...patch });
    setConfig(next);
    applyTheme(next.theme);
    return next;
  }, [config]);

  const crit = config?.criticalHours ?? snapshot?.criticalHours ?? 1;
  const warn = config?.warningHours ?? snapshot?.warningHours ?? 4;

  const cases: LiveCase[] = useMemo(() => {
    if (!snapshot) return [];
    const list = snapshot.cases.map((c) => {
      const { hoursLeft, urgency } = liveUrgency(c, now, crit, warn);
      return { ...c, liveHours: hoursLeft, level: urgency };
    });
    // sort by hours left, no deadline last (same as Rust)
    return list.sort((a, b) =>
      a.liveHours == null && b.liveHours == null ? a.incidentNo.localeCompare(b.incidentNo)
      : a.liveHours == null ? 1 : b.liveHours == null ? -1 : a.liveHours - b.liveHours);
  }, [snapshot, now, crit, warn]);

  const allServices = snapshot?.services ?? [];
  // null in config = every service; mock data ignores the real selection
  const mock = !!snapshot?.mock;
  const mainServices = (!mock && config?.mainServices) || allServices;
  const widgetServices = (!mock && config?.widgetServices) || mainServices;

  return { config, saveConfig, auth, status, snapshot, cases, now, login, loginUrl, allServices, mainServices, widgetServices };
}

export type AppData = ReturnType<typeof useAppData>;

export type Counts = Record<Urgency, number>;
export const emptyCounts = (): Counts => ({ overdue: 0, critical: 0, warning: 0, ok: 0, unknown: 0 });

export function countByService(cases: LiveCase[], services: string[]) {
  const m = new Map<string, Counts>(services.map((s) => [s, emptyCounts()]));
  for (const c of cases) {
    if (c.closed) continue;
    const row = m.get(c.service);
    if (row) row[c.level]++;
  }
  return m;
}
