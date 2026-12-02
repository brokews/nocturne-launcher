import { useEffect, useState } from "react";
import markUrl from "../../assets/branding/nocturne-mark.svg";
import { isDesktop, windowControls } from "../lib/ipc";
import { useStore } from "../state/store";
import { Icon } from "./Icons";

type AppWindow = Awaited<ReturnType<typeof windowControls>>;

export function TitleBar() {
  const { t, game, runningTasks } = useStore();
  const [appWindow, setAppWindow] = useState<AppWindow>(null);

  useEffect(() => {
    let cancelled = false;
    windowControls()
      ?.then((instance) => {
        if (!cancelled) setAppWindow(instance);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const busy = runningTasks.length > 0;
  const statusText = game.running
    ? t("status.running")
    : busy
      ? t("status.busy")
      : t("status.ready");
  const dotClass = game.running ? "dot dot--ok" : busy ? "dot dot--busy" : "dot dot--ok";

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar__brand" data-tauri-drag-region>
        <img src={markUrl} alt="" draggable={false} />
        NOCTURNE
      </div>
      <div className="titlebar__spacer" data-tauri-drag-region />
      <div className="titlebar__status">
        <span className={dotClass} />
        {statusText}
      </div>
      {isDesktop && appWindow && (
        <div className="win-controls">
          <button type="button" aria-label="Minimise" onClick={() => void appWindow.minimize()}>
            <Icon name="chevron" size={12} style={{ transform: "rotate(180deg)" }} />
          </button>
          <button type="button" aria-label="Maximise" onClick={() => void appWindow.toggleMaximize()}>
            <svg width="11" height="11" viewBox="0 0 11 11" fill="none" stroke="currentColor" strokeWidth="1.2">
              <rect x="1.5" y="1.5" width="8" height="8" rx="1" />
            </svg>
          </button>
          <button
            type="button"
            className="close"
            aria-label="Close"
            onClick={() => void appWindow.close()}
          >
            <Icon name="x" size={12} />
          </button>
        </div>
      )}
    </header>
  );
}
