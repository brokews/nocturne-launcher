import { formatMb } from "../lib/format";
import { isDesktop } from "../lib/ipc";
import { useStore } from "../state/store";

export function StatusBar() {
  const { t, activeProfile, activeAccount, system, runningTasks, game, settings } = useStore();

  const task = runningTasks[0];
  const dotClass = game.running
    ? "dot dot--ok"
    : runningTasks.length > 0
      ? "dot dot--busy"
      : "dot";
  const label = game.running
    ? t("status.running")
    : task
      ? `${task.kind} · ${task.message}`
      : t("status.ready");

  return (
    <footer className="statusbar">
      <span className="statusbar__item">
        <span className={dotClass} />
        {label}
      </span>
      {activeProfile && (
        <span className="statusbar__item">
          {t("status.profile")}: {activeProfile.name} · {activeProfile.mcVersion}
        </span>
      )}
      {activeAccount && (
        <span className="statusbar__item">
          {activeAccount.name} · {t(
            activeAccount.kind === "microsoft"
              ? "accounts.microsoft"
              : activeAccount.kind === "elyby"
                ? "accounts.elyby"
                : "accounts.offline",
          )}
        </span>
      )}
      {settings && (
        <span className="statusbar__item">
          {t("status.ram")}: {formatMb(settings.maxRamMb)}
        </span>
      )}
      <span className="statusbar__spacer" />
      {system && (
        <span className="statusbar__item">
          {system.os} · {system.cpuThreads} threads
        </span>
      )}
      {!isDesktop && (
        <span className="statusbar__item" style={{ color: "#e6d3a9" }}>
          {t("app.previewMode")}
        </span>
      )}
      <span className="statusbar__item">v{system?.appVersion ?? "0.1.0"}</span>
    </footer>
  );
}
