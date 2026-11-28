import { useEffect, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { api, type UpdateInfo } from "./lib/api";
import { useAppData, type AppData } from "./lib/store";
import { MainPage } from "./pages/Main";
import { SettingsPage, type Tab } from "./pages/Settings";
import { WidgetPage } from "./pages/Widget";
import { UpdateDialog } from "./components/UpdateDialog";

// One bundle, two windows: "main" and "widget" (tauri.conf.json).
const label = getCurrentWebviewWindow().label;
document.documentElement.dataset.window = label;

export default function App() {
  const d = useAppData();
  if (label === "widget") return <WidgetPage d={d} />;
  return <MainWindow d={d} />;
}

function MainWindow({ d }: { d: AppData }) {
  const [view, setView] = useState<"main" | "settings">("main");
  const [tab, setTab] = useState<Tab>("services");
  const [error, setError] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);

  // installed builds look for a new version once per start
  useEffect(() => {
    if (!import.meta.env.PROD) return;
    api.checkUpdate().then((u) => u.available && setUpdate(u)).catch(() => {});
  }, []);

  useEffect(() => {
    if (!error) return;
    const t = setTimeout(() => setError(null), 6000);
    return () => clearTimeout(t);
  }, [error]);

  return (
    <>
      {view === "main" ? (
        <MainPage d={d} onError={setError} onSettings={(t) => { if (t) setTab(t as Tab); setView("settings"); }} />
      ) : (
        <SettingsPage d={d} tab={tab} setTab={setTab} onBack={() => setView("main")} onError={setError} onUpdate={setUpdate} />
      )}
      {error && <div className="toast" role="alert" onClick={() => setError(null)}>{error}</div>}
      {update && <UpdateDialog info={update} onClose={() => setUpdate(null)} />}
    </>
  );
}
