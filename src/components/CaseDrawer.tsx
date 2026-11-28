// Right-side details panel over the main window: the boxed fields of the ITSM case page
// plus รายละเอียดปัญหา. Always a fresh read of the case when opened.
import { useCallback, useEffect, useRef, useState } from "react";
import { ExternalLink, RefreshCw, X } from "lucide-react";
import { th } from "../i18n/th";
import { api, errText, hhmm, leftText, shortDeadline, type CaseDetail } from "../lib/api";
import type { LiveCase } from "../lib/store";
import { serviceColor } from "../lib/services";
import { Skeleton } from "./ui";

export function CaseDrawer({ c, onClose }: { c: LiveCase; onClose: () => void }) {
  const [detail, setDetail] = useState<CaseDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLElement>(null);

  const load = useCallback(async () => {
    setBusy(true); setError(null);
    try { setDetail(await api.caseDetail(c.incidentNo)); }
    catch (e) { setError(errText(e)); }
    finally { setBusy(false); }
  }, [c.incidentNo]);

  useEffect(() => { setDetail(null); load(); }, [load]);
  useEffect(() => {
    ref.current?.focus();
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const d = detail;
  const v = (x: string | undefined) => (x && x.trim() ? x : null);
  const Row = ({ k, val, mono }: { k: string; val: string | null; mono?: boolean }) => (
    <div className="kv-row">
      <span className="k">{k}</span>
      <span className={`${mono ? "mono" : ""} ${val ? "" : "muted"}`}>{val ?? (busy && !d ? "…" : "—")}</span>
    </div>
  );

  return (
    <div className="drawer-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <aside className="drawer" role="dialog" aria-modal="true" aria-label={`${th.det.title} ${c.incidentNo}`} tabIndex={-1} ref={ref}>
        <header className="drawer-head">
          <div className="stack0 grow">
            <span className="muted tiny">{th.det.title}</span>
            <span className="mono drawer-no">{c.incidentNo}</span>
          </div>
          <button className="icon-btn" aria-label={th.det.reload} title={th.det.reload} disabled={busy} onClick={load}>
            <RefreshCw size={16} aria-hidden="true" className={busy ? "spin" : undefined} />
          </button>
          <button className="icon-btn" aria-label={th.det.close} title={th.det.close} onClick={onClose}><X size={18} aria-hidden="true" /></button>
        </header>

        <div className="drawer-body">
          <div className="row tight">
            <span className="chip-status">{d?.status || c.status}</span>
            <span className={`lv-pill lv-${c.closed ? "closed" : c.level}`}><span className="dot" aria-hidden="true" />{c.closed ? th.level.closed : leftText(c.liveHours)}</span>
            {c.url && (
              <button className="btn btn-xs" onClick={() => api.openItsm(c.url!).catch(() => {})}>
                <ExternalLink size={12} aria-hidden="true" />{th.det.openItsm}
              </button>
            )}
          </div>
          <div className="drawer-svc">
            <span className="swatch" style={{ background: serviceColor(c.service) }} aria-hidden="true" />
            <span className="strong">{c.service}</span>
            {v(d?.category ?? c.categoryName) && <span className="muted">› {d?.category || c.categoryName}</span>}
          </div>
          <p className="drawer-title">{c.title || "—"}</p>

          {error && <div className="err-box">{error}</div>}

          <section className="det-sec">
            <h3>{th.det.descSection}</h3>
            {d ? (
              d.description.trim() ? <div className="det-desc">{d.description}</div> : <p className="muted small">—</p>
            ) : busy ? <Skeleton h={64} /> : null}
          </section>

          <section className="det-sec">
            <h3>{th.det.sysSection}</h3>
            <div className="kv">
              <Row k={th.det.systemName} val={v(d?.systemName) ? `${d!.systemName}${d!.systemCode ? ` (${d!.systemCode})` : ""}` : d ? th.det.notYet : null} />
              <Row k={th.det.category} val={v(d?.category)} />
              <Row k={th.det.subCategory} val={v(d?.subCategory)} />
            </div>
          </section>

          <section className="det-sec">
            <h3>{th.det.problemSection}</h3>
            <div className="kv">
              <Row k={th.det.problemTopic} val={v(d?.problemTopic)} />
              <Row k={th.det.criteria} val={v(d?.criteria)} />
              <Row k={th.det.businessImpact} val={v(d?.businessImpact)} />
              <Row k={th.det.policy} val={v(d?.policy)} />
              <Row k={th.det.level} val={v(d?.level)} mono />
              <Row k={th.det.resolutionTime} val={v(d?.resolutionTime) ? th.det.hours(d!.resolutionTime) : null} />
              <Row k={th.det.supportTime} val={v(d?.supportTime)} mono />
              <Row k={th.det.deadline} val={v(d?.deadline) ?? (c.deadline ? shortDeadline(c.deadline) : null)} mono />
            </div>
          </section>

          <section className="det-sec">
            <h3>{th.det.peopleSection}</h3>
            <div className="kv">
              <Row k={th.det.reporter} val={d ? [d.reporter.name, d.reporter.position].filter(Boolean).join(" · ") || null : null} />
              {d && (d.reporter.division || d.reporter.department) && (
                <Row k="" val={[d.reporter.division, d.reporter.department].filter(Boolean).join(" · ")} />
              )}
              <Row k={th.det.owner} val={v(d?.toSupportName) ?? v(c.owner)} />
              <Row k={th.det.supportGroup} val={v(d?.supportGroup) ?? v(c.supportGroup)} />
              <Row k={th.det.supportManager} val={v(d?.supportManager)} />
              <Row k={th.det.created} val={v(c.createdAt)} mono />
            </div>
          </section>

          {d && <p className="muted tiny">{th.det.fetchedAt(hhmm(d.fetchedAt))}</p>}
        </div>
      </aside>
    </div>
  );
}
