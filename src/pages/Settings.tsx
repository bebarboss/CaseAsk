// Settings (Phase 6): tab rail on the left, one section at a time.
import { useEffect, useMemo, useState } from "react";
import { AlertCircle, BellRing, ChevronLeft, LogIn, LogOut, Mail, RefreshCw, Search, ShieldCheck } from "lucide-react";
import { th } from "../i18n/th";
import { api, errText, hhmm, type Theme, type TeamsInfo, type UpdateInfo } from "../lib/api";
import type { AppData } from "../lib/store";
import { initials, serviceColor } from "../lib/services";
import { ConfirmDialog, Switch } from "../components/ui";
import { LoginNotice } from "../components/LoginNotice";

export type Tab = "services" | "alerts" | "teams" | "general" | "account";
const TABS: Tab[] = ["services", "alerts", "teams", "general", "account"];

export function SettingsPage({ d, tab, setTab, onBack, onError, onUpdate }: {
  d: AppData; tab: Tab; setTab: (t: Tab) => void; onBack: () => void;
  onError: (m: string) => void; onUpdate: (u: UpdateInfo) => void;
}) {
  return (
    <div className="app">
      <nav className="sidebar settings-rail" aria-label={th.set.title}>
        <div className="row tight rail-head">
          <button className="icon-btn" aria-label={th.set.back} title={th.set.back} onClick={onBack}><ChevronLeft size={18} aria-hidden="true" /></button>
          <h1>{th.set.title}</h1>
        </div>
        {TABS.map((t) => (
          <button key={t} className={`rail-item ${tab === t ? "on" : ""}`} aria-current={tab === t ? "page" : undefined} onClick={() => setTab(t)}>
            <span className="dot" aria-hidden="true" />{th.set.tabs[t]}
          </button>
        ))}
      </nav>
      <main className="content">
        <div className="settings-body">
          {tab === "services" && <ServicesTab d={d} onError={onError} />}
          {tab === "alerts" && <AlertsTab d={d} onError={onError} />}
          {tab === "teams" && <TeamsTab d={d} onError={onError} />}
          {tab === "general" && <GeneralTab d={d} onError={onError} onUpdate={onUpdate} />}
          {tab === "account" && <AccountTab d={d} onError={onError} />}
        </div>
      </main>
    </div>
  );
}

function Head({ title, hint }: { title: string; hint?: string }) {
  return (
    <div>
      <h2 className="h2">{title}</h2>
      {hint && <p className="muted small">{hint}</p>}
    </div>
  );
}

// ------------------------------------------------------------------ Service

function ServicesTab({ d, onError }: { d: AppData; onError: (m: string) => void }) {
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState(false);
  const [updatedAt, setUpdatedAt] = useState<number | null>(null);
  useEffect(() => { api.serviceList().then((s) => setUpdatedAt(s.updatedAt)); }, [d.snapshot]);

  const all = d.allServices;
  const shown = useMemo(() => all.filter((s) => s.toLowerCase().includes(q.trim().toLowerCase())), [all, q]);
  const main = d.mainServices;
  const widget = d.widgetServices;

  const save = (patch: Parameters<AppData["saveConfig"]>[0]) => d.saveConfig(patch).catch((e) => onError(errText(e)));
  const toggle = (list: string[], s: string, on: boolean) => (on ? [...new Set([...list, s])] : list.filter((x) => x !== s));

  return (
    <section className="stack lg">
      <Head title={th.set.tabs.services} hint={th.set.servicesHint} />
      <div className="row">
        <label className="search grow">
          <Search size={16} aria-hidden="true" />
          <input type="search" aria-label={th.set.searchService} placeholder={th.set.searchService} value={q} onChange={(e) => setQ(e.target.value)} />
        </label>
        <span className="muted small">{th.set.found(all.length, hhmm(updatedAt))}</span>
        <button className="icon-btn bordered" aria-label={th.set.refetch} title={th.set.refetch} disabled={busy || !d.auth?.loggedIn}
          onClick={async () => {
            setBusy(true);
            try { const r = await api.refetchServices(); setUpdatedAt(r.updatedAt); } catch (e) { onError(errText(e)); } finally { setBusy(false); }
          }}>
          <RefreshCw size={16} aria-hidden="true" className={busy ? "spin" : undefined} />
        </button>
      </div>

      {all.length === 0 ? (
        <div className="card pad-lg muted">{th.set.noService}</div>
      ) : (
        <div className="table-box">
          <table className="tbl">
            <thead>
              <tr>
                <th>Service</th>
                <th className="center w120">{th.set.colMain}</th>
                <th className="center w120">{th.set.colWidget}</th>
              </tr>
            </thead>
            <tbody>
              <tr className="sub-row">
                <td className="muted small">{th.set.selectAll} / {th.set.selectNone}</td>
                <td className="center">
                  <input type="checkbox" aria-label={`${th.set.selectAll} ${th.set.colMain}`} checked={main.length === all.length}
                    ref={(el) => { if (el) el.indeterminate = main.length > 0 && main.length < all.length; }}
                    onChange={(e) => save({ mainServices: e.target.checked ? [...all] : [] })} />
                </td>
                <td className="center">
                  <input type="checkbox" aria-label={`${th.set.selectAll} ${th.set.colWidget}`} checked={widget.length === all.length}
                    ref={(el) => { if (el) el.indeterminate = widget.length > 0 && widget.length < all.length; }}
                    onChange={(e) => save({ widgetServices: e.target.checked ? [...all] : [] })} />
                </td>
              </tr>
              {shown.map((s) => (
                <tr key={s}>
                  <td><span className="svc-cell"><span className="swatch" style={{ background: serviceColor(s) }} aria-hidden="true" />{s}</span></td>
                  <td className="center">
                    <input type="checkbox" checked={main.includes(s)} aria-label={th.set.showIn(s, th.set.colMain)}
                      onChange={(e) => save({ mainServices: toggle(main, s, e.target.checked) })} />
                  </td>
                  <td className="center">
                    <input type="checkbox" checked={widget.includes(s)} aria-label={th.set.showIn(s, th.set.colWidget)}
                      onChange={(e) => save({ widgetServices: toggle(widget, s, e.target.checked) })} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

// ------------------------------------------------------------------ แจ้งเตือน

const CRIT_OPTIONS = [0.5, 1, 2];
const WARN_OPTIONS = [4, 8, 24];

function AlertsTab({ d, onError }: { d: AppData; onError: (m: string) => void }) {
  const c = d.config;
  if (!c) return null;
  const save = (patch: Parameters<AppData["saveConfig"]>[0]) => d.saveConfig(patch).catch((e) => onError(errText(e)));
  const crit = [...new Set([...CRIT_OPTIONS, c.criticalHours])].sort((a, b) => a - b);
  const warn = [...new Set([...WARN_OPTIONS, c.warningHours])].sort((a, b) => a - b);
  const rows = [
    { key: "notifyNew" as const, cls: "accent", title: th.set.alertNew, hint: th.set.alertNewHint },
    { key: "notifyCritical" as const, cls: "lv-critical", title: th.set.alertCritical, hint: th.set.alertCriticalHint },
    { key: "notifyOverdue" as const, cls: "lv-overdue", title: th.set.alertOverdue, hint: th.set.alertOverdueHint },
  ];
  return (
    <section className="stack lg">
      <Head title={th.set.alertsTitle} hint={th.set.alertsHint} />
      <div className="card list">
        {rows.map((r) => (
          <div className="list-row" key={r.key}>
            <span className={`dot big ${r.cls}`} aria-hidden="true" />
            <div className="grow">
              <div className="strong">{r.title}</div>
              <div className="muted small">{r.hint}</div>
            </div>
            <Switch checked={c[r.key]} label={r.title} onChange={(v) => save({ [r.key]: v })} />
          </div>
        ))}
        <div className="list-row wrap">
          <label className="field">
            <span className="strong small">{th.set.criticalAt}</span>
            <select className="select" value={c.criticalHours} onChange={(e) => save({ criticalHours: Number(e.target.value) })}>
              {crit.map((h) => <option key={h} value={h} disabled={h >= c.warningHours}>{th.set.hours(h)}</option>)}
            </select>
          </label>
          <label className="field">
            <span className="strong small">{th.set.warningAt}</span>
            <select className="select" value={c.warningHours} onChange={(e) => save({ warningHours: Number(e.target.value) })}>
              {warn.map((h) => <option key={h} value={h} disabled={h <= c.criticalHours}>{th.set.hours(h)}</option>)}
            </select>
          </label>
        </div>
      </div>
      <div className="card pad-lg row">
        <div className="grow">
          <div className="strong">{th.set.testAlerts}</div>
          <div className="muted small">{th.set.testAlertsHint}</div>
        </div>
        <button className="btn btn-md" onClick={() => api.testAlerts().then(() => onError(th.set.testAlertsSent)).catch((e) => onError(errText(e)))}>
          <BellRing size={16} aria-hidden="true" />{th.set.testAlerts}
        </button>
      </div>
      <p className="muted small">{th.set.alertWarningNote}</p>
    </section>
  );
}

// ------------------------------------------------------------------ Teams (Phase 7)

function TeamsTab({ d, onError }: { d: AppData; onError: (m: string) => void }) {
  const c = d.config;
  const [url, setUrl] = useState("");
  const [token, setToken] = useState("");
  const [info, setInfo] = useState<TeamsInfo | null>(null);
  const [test, setTest] = useState<{ busy: boolean; msg: string | null }>({ busy: false, msg: null });
  useEffect(() => { if (c) setUrl(c.teamsServerUrl); }, [c?.teamsServerUrl]);
  useEffect(() => { api.teamsInfo().then(setInfo).catch(() => {}); }, []);
  if (!c) return null;
  const save = (patch: Parameters<AppData["saveConfig"]>[0]) => d.saveConfig(patch).catch((e) => onError(errText(e)));
  const on = c.teamsEnabled;
  const baked = info?.baked ?? false; // server URL + token baked in at build → hide the fields

  return (
    <section className="stack lg">
      <Head title={th.set.teamsTitle} hint={th.set.teamsHint} />
      <div className="card list">
        <div className="list-row">
          <div className="grow">
            <div className="strong">{th.set.teamsReceive}</div>
            <div className="info-line small"><Mail size={15} aria-hidden="true" />{th.set.teamsSendTo} <span className="mono">{d.auth?.email ?? "—"}</span></div>
          </div>
          <Switch checked={on} label={th.set.teamsReceive} onChange={(v) => save({ teamsEnabled: v })} />
        </div>
        {baked ? (
          <div className="list-row info-line small muted">
            <ShieldCheck size={15} aria-hidden="true" />{th.set.teamsBaked}{info?.serverLabel && <> · <span className="mono">{info.serverLabel}</span></>}
          </div>
        ) : (
          <>
            <div className="list-row col">
              <label className="field full">
                <span className="strong">{th.set.teamsServerUrl}</span>
                <div className="row">
                  <input className="input mono w420" type="url" placeholder="https://…" value={url} onChange={(e) => setUrl(e.target.value)} />
                  <button className="btn btn-md" disabled={url.trim() === c.teamsServerUrl} onClick={() => save({ teamsServerUrl: url.trim() })}>{th.save}</button>
                </div>
                <span className="muted small">{th.set.teamsServerHint}</span>
              </label>
            </div>
            <div className="list-row col">
              <label className="field full">
                <span className="strong">{th.set.teamsToken}{info?.hasToken && <span className="muted small"> · {th.set.teamsTokenSaved}</span>}</span>
                <div className="row">
                  <input className="input w420" type="password" autoComplete="off" placeholder={info?.hasToken ? "••••••••" : ""} value={token} onChange={(e) => setToken(e.target.value)} />
                  <button className="btn btn-md" disabled={!token.trim()} onClick={async () => {
                    try { await api.saveTeamsToken(token.trim()); setToken(""); setInfo(await api.teamsInfo()); }
                    catch (e) { onError(errText(e)); }
                  }}>{th.save}</button>
                </div>
                <span className="muted small">{th.set.teamsTokenHint}</span>
              </label>
            </div>
          </>
        )}
        <div className="list-row">
          <span className="grow small ok-line" aria-live="polite">{test.msg ?? ""}</span>
          <button className="btn btn-md" disabled={test.busy} onClick={async () => {
            setTest({ busy: true, msg: null });
            try { setTest({ busy: false, msg: await api.teamsTest() }); }
            catch (e) { setTest({ busy: false, msg: null }); onError(errText(e)); }
          }}>{test.busy ? th.set.teamsTesting : th.set.teamsTest}</button>
        </div>
        <div className="list-row">
          <div className="warn-box row tight nowrap-icon">
            <AlertCircle size={16} aria-hidden="true" /><span>{th.set.teamsNote}</span>
          </div>
        </div>
      </div>
    </section>
  );
}

// ------------------------------------------------------------------ ทั่วไป

function GeneralTab({ d, onError, onUpdate }: { d: AppData; onError: (m: string) => void; onUpdate: (u: UpdateInfo) => void }) {
  const c = d.config;
  const [url, setUrl] = useState(c?.itsmUrl ?? "");
  const [group, setGroup] = useState(c?.supportGroup ?? "");
  const [auto, setAuto] = useState<boolean | null>(null);
  const [upd, setUpd] = useState<"idle" | "checking" | "latest">("idle");
  useEffect(() => { if (c) { setUrl(c.itsmUrl); setGroup(c.supportGroup); } }, [c?.itsmUrl, c?.supportGroup]);
  useEffect(() => { api.getAutostart().then(setAuto); }, []);
  if (!c) return null;
  const save = (patch: Parameters<AppData["saveConfig"]>[0]) => d.saveConfig(patch).catch((e) => onError(errText(e)));

  return (
    <section className="stack lg">
      <Head title={th.set.generalTitle} />
      <div className="card list">
        <div className="list-row col">
          <label className="field full">
            <span className="strong">{th.set.itsmUrl}</span>
            <div className="row">
              <input className="input mono w420" type="url" value={url} onChange={(e) => setUrl(e.target.value)} />
              <button className="btn btn-md" disabled={url.trim() === c.itsmUrl} onClick={() => save({ itsmUrl: url.trim() })}>{th.save}</button>
            </div>
            <span className="muted small">{th.set.itsmUrlHint}</span>
          </label>
        </div>
        <div className="list-row col">
          <label className="field full">
            <span className="strong">{th.set.supportGroup}</span>
            <div className="row">
              <input className="input w420" value={group} onChange={(e) => setGroup(e.target.value)} />
              <button className="btn btn-md" disabled={!group.trim() || group.trim() === c.supportGroup} onClick={() => save({ supportGroup: group.trim() })}>{th.save}</button>
            </div>
            <span className="muted small">{th.set.supportGroupHint}</span>
          </label>
        </div>
        <div className="list-row">
          <span className="strong grow">{th.set.theme}</span>
          <div className="segmented" role="radiogroup" aria-label={th.set.theme}>
            {(["light", "dark", "system"] as Theme[]).map((t) => (
              <button key={t} role="radio" aria-checked={c.theme === t} onClick={() => save({ theme: t })}>{th.theme[t]}</button>
            ))}
          </div>
        </div>
        <div className="list-row">
          <div className="grow">
            <div className="strong">{th.set.autostart}</div>
            <div className="muted small">{th.set.autostartHint}</div>
          </div>
          <Switch checked={!!auto} disabled={auto === null} label={th.set.autostart}
            onChange={(v) => api.setAutostart(v).then(setAuto).catch((e) => onError(errText(e)))} />
        </div>
        <div className="list-row muted small">
          <span className="grow">
            {th.set.version(__APP_VERSION__)}{upd === "latest" && ` · ${th.set.upToDate}`}
          </span>
          <button className="btn btn-md" disabled={upd === "checking"} onClick={async () => {
            setUpd("checking");
            try {
              const u = await api.checkUpdate();
              if (u.available) { setUpd("idle"); onUpdate(u); } else setUpd("latest");
            } catch (e) { setUpd("idle"); onError(errText(e)); }
          }}>{upd === "checking" ? th.set.checking : th.set.checkUpdate}</button>
        </div>
      </div>
    </section>
  );
}

// ------------------------------------------------------------------ บัญชี

function AccountTab({ d, onError }: { d: AppData; onError: (m: string) => void }) {
  const [ask, setAsk] = useState(false);
  const a = d.auth;
  const st = d.status?.state;
  return (
    <section className="stack lg">
      <Head title={th.set.accountTitle} />
      <LoginNotice d={d} />
      <div className="card pad-lg row">
        <div className="avatar lg" aria-hidden="true">{initials(a?.userName)}</div>
        <div className="grow min200">
          <div className="strong">{a?.userName ?? (a?.loggedIn ? "—" : th.set.notLoggedIn)}</div>
          {a?.email && <div className="muted small mono">{a.email}</div>}
          {a?.loggedIn && st !== "expired" && <div className="ok-line small"><span className="dot" aria-hidden="true" />{th.loggedInAs}</div>}
          {st === "expired" && <div className="err-line small"><span className="dot" aria-hidden="true" />{th.conn.expired}</div>}
        </div>
        {(!a?.loggedIn || st === "expired") && (
          <button className="btn btn-primary btn-md" onClick={() => api.startLogin().catch((e) => onError(errText(e)))}><LogIn size={16} aria-hidden="true" />{a?.loggedIn ? th.loginAgain : th.loginItsm}</button>
        )}
        {a?.loggedIn && (
          <button className="btn btn-danger btn-md" onClick={() => setAsk(true)}><LogOut size={16} aria-hidden="true" />{th.logout}</button>
        )}
      </div>
      <p className="muted small">{th.logoutHint}</p>
      {ask && (
        <ConfirmDialog title={th.logout} body={th.logoutHint} confirmLabel={th.logout} danger
          onCancel={() => setAsk(false)}
          onConfirm={async () => { try { await api.logout(); } catch (e) { onError(errText(e)); } setAsk(false); }} />
      )}
    </section>
  );
}
