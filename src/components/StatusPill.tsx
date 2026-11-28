import { th } from "../i18n/th";

import type { ConnState } from "../lib/api";

/** Connection status pill (sidebar, widget, account). Text can be overridden, e.g. "· อัปเดต 19:58". */
export function StatusPill({ state, text, title }: { state: ConnState; text?: string; title?: string }) {
  const cls = state === "ok" ? "ok" : state === "offline" ? "offline" : state === "checking" ? "unknown" : "expired";
  return (
    <span className={`status-pill ${cls}`} title={title} role="status">
      <span className="dot" aria-hidden="true" />
      <span>{text ?? th.conn[state]}</span>
    </span>
  );
}
