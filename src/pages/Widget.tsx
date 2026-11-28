// Widget (Phase 4): 320×320, borderless, always on top, pinned bottom-right.
// Title bar: total open cases (coloured by the worst level) + bell (alert history, unread count).
// Folded = title bar only. Double-click the card to open the main window.
import { useEffect, useMemo, useState } from "react";
import { Bell, BellRing, ChevronDown, ChevronUp, LogIn, Maximize2, Trash2, X } from "lucide-react";
import { th } from "../i18n/th";
import { api, errText, hhmm, leftWords, on, whenText, type HistoryView } from "../lib/api";
import { countByService, type AppData } from "../lib/store";
import { serviceColor } from "../lib/services";

export function WidgetPage({ d }: { d: AppData }) {
  const services = d.widgetServices;
  const mine = useMemo(() => d.cases.filter((c) => services.includes(c.service) && !c.closed), [d.cases, services]);
  const [view, setView] = useState<"cases" | "history">("cases");
  const [hist, setHist] = useState<HistoryView>({ items: [], unread: 0 });

  useEffect(() => {
    api.alertHistory().then(setHist);
    const u = on.alertsChanged(setHist);
    return () => { u.then((f) => f()); };
  }, []);

  const collapsed = !!d.config?.widgetCollapsed;
  const showingHistory = view === "history" && !collapsed;
  // reading the list = everything in it is read (also alerts that arrive while it is open)
  useEffect(() => { if (showingHistory && hist.unread > 0) api.markAlertsRead(); }, [showingHistory, hist.unread]);

  const rows = useMemo(() => {
    const counts = countByService(mine, services);
    return services
      .map((s) => ({ name: s, n: counts.get(s)! }))
      .sort((a, b) => b.n.overdue - a.n.overdue || b.n.critical - a.n.critical || b.n.warning - a.n.warning || a.name.localeCompare(b.name));
  }, [mine, services]);
  const total = rows.reduce((t, r) => ({ o: t.o + r.n.overdue, c: t.c + r.n.critical, w: t.w + r.n.warning, all: t.all + sumOf(r.n) }), { o: 0, c: 0, w: 0, all: 0 });

  // most urgent case that is not late yet
  const top = mine.find((c) => c.liveHours != null && c.liveHours >= 0 && c.level !== "overdue");

  const st = d.status?.state ?? "checking";
  const loggedOut = st === "loggedOut" || (d.auth != null && !d.auth.loggedIn);
  const bad = st !== "ok";
  const foot =
    st === "ok" ? { cls: "", text: th.lastUpdated(hhmm(d.status?.lastOkAt)) } :
    st === "offline" ? { cls: "offline", text: `${th.conn.offline} · ${th.dataAt(hhmm(d.status?.lastOkAt))}` } :
    st === "expired" ? { cls: "expired", text: th.conn.expired } :
    loggedOut ? { cls: "expired", text: th.conn.loggedOut } :
    { cls: "checking", text: th.conn.checking };

  const onBell = () => {
    if (collapsed) { setView("history"); api.setWidgetCollapsed(false); return; }
    setView(view === "history" ? "cases" : "history");
  };
  const onDouble = (e: React.MouseEvent) => {
    if ((e.target as HTMLElement).closest("button, a")) return;
    api.showMain();
  };
  const BellIcon = hist.unread > 0 ? BellRing : Bell;
  const totalsLabel = th.widget.countsLabel(total.o, total.c, total.w);

  return (
    <div className={`widget ${collapsed ? "collapsed" : ""}`} onDoubleClick={onDouble}>
      <div className="w-head">
        <div className="logo-mark sm" aria-hidden="true">C</div>
        <span className="w-title">CaseAsk</span>
        {bad && <span className={`w-state ${foot.cls}`} title={foot.text} aria-label={foot.text} role="img" />}
        <span className={`w-totals mono ${bad ? "dim" : ""}`} title={totalsLabel} aria-label={totalsLabel} role="img">
          <span className={`lv-${worst(total.o, total.c, total.w)}`}>{total.all}</span>
        </span>
        <button className={`icon-btn sm bell-btn ${showingHistory ? "on" : ""}`} aria-label={th.widget.bell(hist.unread)} title={th.widget.bell(hist.unread)} aria-pressed={showingHistory} onClick={onBell}>
          <BellIcon size={15} aria-hidden="true" className={hist.unread ? "bell-icon ring" : "bell-icon"} />
          {hist.unread > 0 && <span className="bell-count mono">{hist.unread > 9 ? "9+" : hist.unread}</span>}
        </button>
        <button className="icon-btn sm" aria-label={collapsed ? th.widget.expand : th.widget.collapse} title={collapsed ? th.widget.expand : th.widget.collapse}
          onClick={() => { if (!collapsed) setView("cases"); api.setWidgetCollapsed(!collapsed); }}>
          {collapsed ? <ChevronUp size={14} aria-hidden="true" /> : <ChevronDown size={14} aria-hidden="true" />}
        </button>
        <button className="icon-btn sm" aria-label={th.widget.openMain} title={th.widget.openMain} onClick={() => api.showMain()}>
          <Maximize2 size={14} aria-hidden="true" />
        </button>
        <button className="icon-btn sm" aria-label={th.widget.hide} title={th.widget.hide} onClick={() => api.setWidgetVisible(false)}>
          <X size={14} aria-hidden="true" />
        </button>
      </div>

      {!collapsed && (showingHistory ? (
        <History hist={hist} onBack={() => setView("cases")} />
      ) : (
        <>
          <div className={`w-body ${bad ? "dim" : ""}`}>
            {d.snapshot?.mock && <div className="w-mock">{th.mockBadge}</div>}
            <div className="w-rows">
              {rows.length === 0 && <p className="muted small pad">{d.snapshot ? th.widget.noServices : "—"}</p>}
              {rows.map((r) => (
                <div className="w-row" key={r.name} title={`${r.name} · ${th.widget.counts(r.n.overdue, r.n.critical, r.n.warning)}`}>
                  <span className="swatch sm" style={{ background: serviceColor(r.name) }} aria-hidden="true" />
                  <span className="w-name">{r.name}</span>
                  <span className="w-nums mono">
                    <span className={`lv-${worst(r.n.overdue, r.n.critical, r.n.warning)}`}>{sumOf(r.n)}</span>
                  </span>
                </div>
              ))}
            </div>

            <div className={`w-urgent lv-${top ? top.level : "unknown"}`}>
              <span className="w-urgent-label">{th.widget.urgentNotLate}</span>
              {top ? (
                <>
                  <div className="w-urgent-top">
                    {top.url ? (
                      <a href={top.url} className="mono strong" onClick={(e) => { e.preventDefault(); api.openItsm(top.url!).catch((x) => console.warn(errText(x))); }}>{top.incidentNo}</a>
                    ) : <span className="mono strong">{top.incidentNo}</span>}
                    <span className="mono w-left">{th.widget.left(leftWords(top.liveHours!))}</span>
                  </div>
                  <span className="w-sub">{top.service} · {top.title || "—"}</span>
                </>
              ) : <span className="w-sub">{th.widget.noUrgent}</span>}
            </div>
          </div>

          <div className={`w-foot ${foot.cls}`} role="status">
            <span className="dot" aria-hidden="true" />
            <span className="w-foot-text">{foot.text}</span>
            {(st === "expired" || loggedOut) && (
              <button className="btn btn-primary btn-xs" onClick={() => api.startLogin().catch((e) => console.warn(errText(e)))}>
                <LogIn size={12} aria-hidden="true" />{th.login}
              </button>
            )}
          </div>
        </>
      ))}
    </div>
  );
}

const KIND_LEVEL = { new: "new", critical: "critical", overdue: "overdue", summary: "unknown" } as const;

function History({ hist, onBack }: { hist: HistoryView; onBack: () => void }) {
  return (
    <div className="w-history">
      <div className="w-hist-head">
        <button className="link-btn small" onClick={onBack}>‹ {th.widget.back}</button>
        <span className="strong small grow center-text">{th.widget.history}</span>
        <button className="icon-btn sm" aria-label={th.widget.clear} title={th.widget.clear} disabled={hist.items.length === 0} onClick={() => api.clearAlertHistory()}>
          <Trash2 size={13} aria-hidden="true" />
        </button>
      </div>
      <div className="w-hist-list">
        {hist.items.length === 0 && <p className="muted small pad center-text">{th.widget.historyEmpty}</p>}
        {hist.items.map((h) => {
          const body = (
            <>
              <span className={`w-hist-dot lv-${KIND_LEVEL[h.kind] ?? "unknown"}`} aria-hidden="true" />
              <span className="w-hist-text">
                <span className="w-hist-title">{h.title}{h.demo && <span className="w-demo">{th.widget.demoTag}</span>}</span>
                <span className="w-hist-body">{h.body}</span>
              </span>
              <span className="mono tiny muted w-hist-time">{whenText(h.at)}</span>
            </>
          );
          return h.url ? (
            <button key={h.at} className="w-hist-item" onClick={() => api.openItsm(h.url!).catch((e) => console.warn(errText(e)))}>{body}</button>
          ) : (
            <div key={h.at} className="w-hist-item">{body}</div>
          );
        })}
      </div>
    </div>
  );
}

/** all open cases of a service, whatever their level */
const sumOf = (n: Record<string, number>) => Object.values(n).reduce((a, b) => a + b, 0);
/** colour of the total: the worst level in it */
const worst = (o: number, c: number, w: number) => (o ? "overdue" : c ? "critical" : w ? "warning" : "unknown");
