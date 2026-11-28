import { useEffect, useState } from "react";
import { th } from "../i18n/th";
import { api, errText, on, type UpdateInfo } from "../lib/api";
import { Modal } from "./ui";

export function UpdateDialog({ info, onClose }: { info: UpdateInfo; onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const u = on.updateProgress((p) => {
      if (p.done) setProgress(th.update.installing);
      else setProgress(th.update.downloading(p.total ? `${Math.round((p.downloaded / p.total) * 100)}%` : `${(p.downloaded / 1_048_576).toFixed(1)} MB`));
    });
    return () => { u.then((f) => f()); };
  }, []);

  return (
    <Modal title={th.update.title} onClose={() => !busy && onClose()}>
      <p>{th.update.body(info.currentVersion, info.version ?? "")}</p>
      {info.notes && <p className="muted pre-wrap">{info.notes}</p>}
      {progress && <p className="small">{progress}</p>}
      {error && <div className="err-box">{error}</div>}
      <div className="modal-actions">
        <button className="btn btn-lg" disabled={busy} onClick={onClose}>{th.update.later}</button>
        <button className="btn btn-primary btn-lg" disabled={busy} onClick={async () => {
          setBusy(true); setError(null);
          try { await api.installUpdate(); } catch (e) { setError(errText(e)); setBusy(false); }
        }}>{th.update.install}</button>
      </div>
    </Modal>
  );
}
