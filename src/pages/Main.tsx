// Main window (Phase 3): sidebar with selected services, per-service cards, filters, case table.
import { useEffect, useMemo, useState } from "react";
import { ChevronRight, ExternalLink, LogIn, PanelTopOpen, RefreshCw, Search, Settings as SettingsIcon } from "lucide-react";
import { th } from "../i18n/th";
import { api, errText, hhmm, leftText, on, shortDeadline, type ConnState, type Urgency } from "../lib/api";
import { countByService, type AppData, type LiveCase } from "../lib/store";
import { initials, serviceColor } from "../lib/services";
import { StatusPill } from "../components/StatusPill";
import { LoginNotice } from "../components/LoginNotice";
import { CaseDrawer } from "../components/CaseDrawer";

type LevelFilter = "all" | "overdue" | "critical" | "warning" | "unassigned";
const RANK: Urgency[] = ["overdue", "critical", "warning", "ok", "unknown"];
/** sidebar key for cases whose System Name isn't set in ITSM yet */
const NO_SYSTEM = "\u0000none";

export function connText(d: AppData): { state: ConnState; text?: string } {
  const st = d.status?.state ?? "checking";
  if (st === "ok") return { state: st, text: `${th.conn.ok} · ${th.updatedAt(hhmm(d.status?.lastOkAt))}` };
  if (st === "offline") return { state: st, text: `${th.conn.offline} · ${th.dataAt(hhmm(d.status?.lastOkAt))}` };
  return { state: st };
}

export function MainPage({ d, onSettings, onError }: { d: AppData; onSettings: (tab?: string) => void; onError: (m: string) => void }) {
  const [svc, setSvc] = useState<string>("all");
  /** system filter inside the selected service; NO_SYSTEM = cases without a system yet */
  const [sys, setSys] = useState<string | null>(null);
  /** services the user folded; everything starts expanded */
  const [folded, setFolded] = useState<Set<string>>(new Set());
  const [drawer, setDrawer] = useState<string | null>(null);
  const [level, setLevel] = useState<LevelFilter>("all");
  const [query, setQuery] = useState("");
  const [widgetOn, setWidgetOn] = useState(false);

  useEffect(() => {
    api.widgetVisible().then(setWidgetOn);
    const u = on.widgetVisible((p) => setWidgetOn(p.visible));
    return () => { u.then((f) => f()); };
  }, []);

  const selected = d.mainServices;
  useEffect(() => { if (svc !== "all" && !selected.includes(svc)) { setSvc("all"); setSys(null); } }, [selected, svc]);
  const pickService = (s: string) => {
    setSvc(s); setSys(null);
    if (s !== "all") setFolded((f) => { const n = new Set(f); n.delete(s); return n; });
  };
  const toggleExpand = (s: string) => setFolded((f) => { const n = new Set(f); if (n.has(s)) n.delete(s); else n.add(s); return n; });

  const mine = useMemo(() => d.cases.filter((c) => selected.includes(c.service)), [d.cases, selected]);
  const counts = useMemo(() => countByService(mine, selected), [mine, selected]);
  const openOf = (name: string) => { const n = counts.get(name); return n ? RANK.reduce((a, l) => a + n[l], 0) : 0; };
  const totalOpen = mine.filter((c) => !c.closed).length;

  // systems under each service (open cases), biggest first, "no system yet" last
  const systemsOf = useMemo(() => {
    const m = new Map<string, Map<string, number>>();
    for (const c of mine) {
      if (c.closed) continue;
      const row = m.get(c.service) ?? new Map<string, number>();
      const key = c.categoryName || NO_SYSTEM;
      row.set(key, (row.get(key) ?? 0) + 1);
      m.set(c.service, row);
    }
    return (s: string) => [...(m.get(s) ?? new Map<string, number>()).entries()]
      .sort((a, b) => (a[0] === NO_SYSTEM ? 1 : b[0] === NO_SYSTEM ? -1 : b[1] - a[1] || a[0].localeCompare(b[0])));
  }, [mine]);

  const inSvc = useMemo(
    () => mine.filter((c) => (svc === "all" || c.service === svc) && (sys == null || (c.categoryName || NO_SYSTEM) === sys)),
    [mine, svc, sys],
  );
  const openInSvc = inSvc.filter((c) => !c.closed);
  const levelCount = (f: LevelFilter) =>
    f === "all" ? openInSvc.length : f === "unassigned" ? openInSvc.filter((c) => c.unassigned).length : openInSvc.filter((c) => c.level === f).length;

  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return inSvc
      .filter((c) => !c.closed)
      .filter((c) => level === "all" || (level === "unassigned" ? c.unassigned : c.level === level && !c.closed))
      .filter((c) => !q || c.incidentNo.toLowerCase().includes(q) || c.title.toLowerCase().includes(q) || c.owner.toLowerCase().includes(q));
  }, [inSvc, level, query]);

  const drawerCase = drawer ? d.cases.find((c) => c.incidentNo === drawer) ?? null : null;
  const open = (c: LiveCase) => c.url && api.openItsm(c.url).catch((e) => onError(errText(e)));
  const conn = connText(d);
  const st = d.status?.state ?? "checking";
  const loggedIn = !!d.auth?.loggedIn;

  return (
    <div className="app">
      {/* ---------------- sidebar ---------------- */}
      <aside className="sidebar">
        <div className="logo"><div className="logo-mark" aria-hidden="true">C</div><span>CaseAsk</span></div>

        <div className="side-list">
          <div className="side-head">
            <span>{th.selectedServices}</span>
            <button className="link-btn small" onClick={() => onSettings("services")}>{th.pickServices}</button>
          </div>
          <button className={`side-item ${svc === "all" ? "selected" : ""}`} onClick={() => pickService("all")}>
            <span className="swatch" style={{ background: "var(--unk-dot)" }} aria-hidden="true" />
            <span className="name">{th.allSelected}</span>
            <span className="mono count">{totalOpen}</span>
          </button>
          {selected.map((s) => {
            const systems = systemsOf(s);
            const isOpen = !folded.has(s) && systems.length > 0;
            return (
              <div key={s} className="side-group">
                <div className="side-row">
                  <button className={`side-item ${svc === s && sys == null ? "selected" : ""}`} onClick={() => pickService(s)} title={s}>
                    <span className="swatch" style={{ background: serviceColor(s) }} aria-hidden="true" />
                    <span className="name">{s}</span>
                    <span className="mono count">{openOf(s)}</span>
                  </button>
                  {systems.length > 0 && (
                    <button className="side-caret" aria-expanded={isOpen} aria-label={th.expandSystems(s)} title={th.expandSystems(s)} onClick={() => toggleExpand(s)}>
                      <ChevronRight size={14} aria-hidden="true" className={isOpen ? "rot" : undefined} />
                    </button>
                  )}
                </div>
                {isOpen && (
                  <div className="side-sub">
                    {systems.map(([name, n]) => (
                      <button key={name} className={`side-subitem ${svc === s && sys === name ? "selected" : ""}`} title={name === NO_SYSTEM ? th.noSystem : name}
                        onClick={() => { setSvc(s); setSys(name); }}>
                        <span className={`name ${name === NO_SYSTEM ? "muted" : ""}`}>{name === NO_SYSTEM ? th.noSystem : name}</span>
                        <span className="mono count">{n}</span>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
          {d.allServices.length > 0 && selected.length === 0 && <p className="muted small pad">{th.noServicesSelected}</p>}
        </div>

        <div className="side-foot">
          <StatusPill state={conn.state} text={conn.text} title={d.status?.message ?? undefined} />
          <div className="me">
            <div className="avatar" aria-hidden="true">{initials(d.auth?.userName)}</div>
            <div className="me-name">{d.auth?.userName ?? (loggedIn ? "—" : th.conn.loggedOut)}</div>
            <button className="icon-btn" aria-label={th.settings} title={th.settings} onClick={() => onSettings()}>
              <SettingsIcon size={18} aria-hidden="true" />
            </button>
          </div>
        </div>
      </aside>

      {/* ---------------- content ---------------- */}
      <main className="content">
        <div className="content-head">
          <div>
            <h1>{svc === "all" ? th.allCases : svc}{sys != null && <span className="h1-sub"> › {sys === NO_SYSTEM ? th.noSystem : sys}</span>}{d.snapshot?.mock && <span className="mock-chip">{th.mockBadge}</span>}</h1>
            <p className="muted">{th.mainSubtitle}</p>
          </div>
          <div className="row">
            <button className="btn btn-md" onClick={() => api.setWidgetVisible(!widgetOn)}>
              <PanelTopOpen size={16} aria-hidden="true" />{widgetOn ? th.hideWidget : th.openWidget}
            </button>
            <button className="icon-btn bordered" aria-label={th.refresh} title={th.refresh} disabled={st === "expired" || st === "loggedOut"} onClick={() => api.refreshNow()}>
              <RefreshCw size={16} aria-hidden="true" className={st === "checking" && loggedIn ? "spin" : undefined} />
            </button>
          </div>
        </div>

        <LoginNotice d={d} onError={onError} />

        {st === "expired" && (
          <div className="err-box banner" role="alert">
            <span>{th.expiredBanner}</span>
            <button className="btn btn-primary" onClick={() => api.startLogin().catch((e) => onError(errText(e)))}><LogIn size={16} aria-hidden="true" />{th.loginAgain}</button>
          </div>
        )}
        {st === "offline" && <div className="warn-box" role="status">{th.offlineBanner(hhmm(d.status?.lastOkAt))}{d.status?.message ? ` · ${d.status.message}` : ""}</div>}

        {!loggedIn && !d.auth?.loginOpen ? (
          <div className="card welcome">
            <div className="logo-mark big" aria-hidden="true">C</div>
            <h2>{th.welcomeTitle}</h2>
            <p className="muted">{th.welcomeBody}</p>
            <button className="btn btn-primary btn-lg" onClick={() => api.startLogin().catch((e) => onError(errText(e)))}><LogIn size={16} aria-hidden="true" />{th.loginItsm}</button>
          </div>
        ) : !d.snapshot ? (
          loggedIn && <div className="card pad-lg muted">{th.loading}</div>
        ) : (
          <div className={`cases-area ${st === "ok" || st === "checking" ? "" : "stale"}`}>
            {/* service cards */}
            <div className="svc-grid">
              {selected.map((s) => {
                const list = mine.filter((c) => c.service === s && !c.closed);
                const n = counts.get(s)!;
                const top = list[0];
                const worst = RANK.find((l) => n[l] > 0) ?? "ok";
                return (
                  <button key={s} className={`svc-card lv-${worst === "unknown" ? "ok" : worst} ${svc === s ? "picked" : ""}`} onClick={() => pickService(svc === s ? "all" : s)} aria-pressed={svc === s}>
                    <div className="svc-top">
                      <span className="svc-name"><span className="swatch" style={{ background: serviceColor(s) }} aria-hidden="true" />{s}</span>
                      <span className="mono svc-total">{list.length}</span>
                    </div>
                    <div className="svc-dots">
                      {(["overdue", "critical", "warning", "ok"] as Urgency[]).map((l) => (
                        <span key={l} className={`lv-${l}`}><span className="dot" aria-hidden="true" />{th.level[l]} <span className="mono">{l === "ok" ? n.ok + n.unknown : n[l]}</span></span>
                      ))}
                    </div>
                    <div className="svc-bottom">
                      <div className="stack0">
                        <span className="muted tiny">{th.mostUrgent}</span>
                        <span className="mono strong">{top?.incidentNo ?? "—"}</span>
                      </div>
                      <span className={`big-left lv-${top ? top.level : "unknown"}`}>{top ? leftText(top.liveHours) : "—"}</span>
                    </div>
                  </button>
                );
              })}
            </div>

            {/* filters */}
            <div className="filters">
              <div className="row tight">
                {(["all", "overdue", "critical", "warning", "unassigned"] as LevelFilter[]).map((f) => (
                  <button key={f} className={`chip-btn ${level === f ? "on" : ""}`} aria-pressed={level === f} onClick={() => setLevel(f)}>
                    {f === "all" ? th.filterAll : f === "unassigned" ? th.filterUnassigned : th.level[f]} {levelCount(f)}
                  </button>
                ))}
              </div>
              <div className="row">
                <label className="search">
                  <Search size={16} aria-hidden="true" />
                  <input type="search" aria-label={th.searchCasesLabel} placeholder={th.searchCases} value={query} onChange={(e) => setQuery(e.target.value)} />
                </label>
              </div>
            </div>

            {/* table */}
            <div className="table-box">
              <table className="tbl cases">
                <thead>
                  <tr>
                    <th>{th.col.priority}</th><th>{th.col.incident}</th><th>{th.col.service}</th><th>{th.col.status}</th>
                    <th>{th.col.title}</th><th>{th.col.owner}</th><th>{th.col.deadline}</th><th className="num">{th.col.left}</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((c) => (
                    <tr key={c.incidentNo} className={`clickable ${c.closed ? "closed" : ""} ${drawer === c.incidentNo ? "active" : ""}`}
                      onClick={(e) => { if (!(e.target as HTMLElement).closest("a, button")) setDrawer(c.incidentNo); }} title={th.rowHint}>
                      <td><span className="prio mono">{c.priority === "ไม่ระบุ" ? "" : c.priority}</span></td>
                      <td className="nowrap">
                        {c.url ? (
                          <a href={c.url} className="mono strong case-link" onClick={(e) => { e.preventDefault(); open(c); }} title={th.openInBrowser(c.incidentNo)}>
                            {c.incidentNo}<ExternalLink size={13} aria-hidden="true" />
                          </a>
                        ) : <span className="mono strong">{c.incidentNo}</span>}
                      </td>
                      <td className="text-2 svc-td">
                        <span className="svc-cell"><span className="swatch sm" style={{ background: serviceColor(c.service) }} aria-hidden="true" />{c.service}</span>
                        {c.categoryName && <span className="sys-line">{c.categoryName}</span>}
                      </td>
                      <td className="nowrap muted">{c.status}</td>
                      <td className="title-cell">{c.title}</td>
                      <td className="nowrap text-2">{c.owner || "—"}</td>
                      <td className="nowrap mono muted small">{shortDeadline(c.deadline)}</td>
                      <td className="num nowrap">
                        <span className={`lv-pill lv-${c.closed ? "closed" : c.level}`}><span className="dot" aria-hidden="true" />{c.closed ? th.level.closed : leftText(c.liveHours)}</span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {rows.length === 0 && <div className="empty-row">{th.empty}</div>}
            </div>
          </div>
        )}
      </main>
      {drawerCase && <CaseDrawer c={drawerCase} onClose={() => setDrawer(null)} />}
    </div>
  );
}
