// While the ITSM login window is open: what's happening, and where that window is.
import { th } from "../i18n/th";
import { api } from "../lib/api";
import type { AppData } from "../lib/store";

export function LoginNotice({ d }: { d: AppData; onError?: (m: string) => void }) {
  if (!d.auth?.loginOpen) return null;
  const msg =
    d.login?.phase === "checking" ? th.loginChecking :
    d.login?.phase === "offline" ? th.loginOffline(d.login.message ?? "") : th.loginWaiting;
  return (
    <div className="warn-box banner" role="status">
      <div className="stack0">
        <span>{msg}</span>
        {d.loginUrl && <span className="mono tiny break">{th.loginAt} {d.loginUrl}</span>}
      </div>
      <button className="btn" onClick={() => api.cancelLogin()}>{th.closeLoginWindow}</button>
    </div>
  );
}
