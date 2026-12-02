import { useEffect, useMemo, useState } from "react";
import { Button } from "../components/Button";
import { Icon } from "../components/Icons";
import { Chip, Panel, ProgressBar } from "../components/Panel";
import { errorMessage, formatDate, formatMb, relativeTime } from "../lib/format";
import { api, isDesktop } from "../lib/ipc";
import { useStore } from "../state/store";
import type { PageId } from "../components/Sidebar";

export function HomePage({ onNavigate }: { onNavigate: (page: PageId) => void }) {
  const {
    t,
    settings,
    activeProfile,
    activeAccount,
    accounts,
    installed,
    runningTasks,
    game,
    manifest,
    system,
    liveLog,
    notify,
    refreshGame,
    reloadInstalled,
    reloadProfiles,
    reloadManifest,
  } = useStore();

  const [phase, setPhase] = useState<"idle" | "install" | "launch">("idle");
  const [javaMajor, setJavaMajor] = useState<number | null>(null);

  useEffect(() => {
    void reloadInstalled();
    void reloadManifest();
  }, [reloadInstalled, reloadManifest]);

  useEffect(() => {
    const version = activeProfile?.mcVersion;
    if (!version) {
      setJavaMajor(null);
      return;
    }
    let cancelled = false;
    api
      .javaRequirement(version)
      .then((major) => {
        if (!cancelled) setJavaMajor(major);
      })
      .catch(() => {
        if (!cancelled) setJavaMajor(null);
      });
    return () => {
      cancelled = true;
    };
  }, [activeProfile?.mcVersion]);

  useEffect(() => {
    if (game.running) setPhase("idle");
  }, [game.running]);

  const versionId = activeProfile?.installedVersion ?? activeProfile?.mcVersion ?? "";
  const isInstalled = useMemo(
    () => installed.some((version) => version.id === versionId),
    [installed, versionId],
  );

  const installTask = runningTasks.find((task) => task.taskId.startsWith("install-"));
  const busy = phase === "install" || phase === "launch";
  const percent =
    installTask && installTask.total > 0
      ? Math.round((installTask.current / installTask.total) * 100)
      : 0;

  async function handlePlay() {
    if (!activeProfile) {
      onNavigate("profiles");
      return;
    }
    if (game.running) {
      try {
        await api.stopGame();
        await refreshGame();
        notify(t("toast.stopped"));
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
      return;
    }
    try {
      if (!isInstalled) {
        setPhase("install");
        await api.installGame(
          activeProfile.mcVersion,
          activeProfile.loader,
          activeProfile.loaderVersion,
          activeProfile.id,
        );
        await reloadInstalled();
        await reloadProfiles();
      }
      setPhase("launch");
      await api.launchGame(activeProfile.id);
      notify(t("toast.launched"), "success");
      await refreshGame();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setPhase("idle");
    }
  }

  const playLabel = game.running
    ? t("home.stop")
    : phase === "install"
      ? `${t("home.installing")} ${percent}%`
      : phase === "launch"
        ? t("home.launching")
        : t("home.play");

  const accountKind = activeAccount
    ? activeAccount.kind === "microsoft"
      ? t("accounts.microsoft")
      : t("accounts.offline")
    : t("common.none");

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">NOCTURNE</div>
          <h1 className="page__title">
            {activeProfile ? activeProfile.name : t("home.noProfile")}
          </h1>
          <div className="page__subtitle">
            {activeProfile
              ? `${activeProfile.mcVersion} · ${activeProfile.loader}${activeProfile.loaderVersion ? ` ${activeProfile.loaderVersion}` : ""}`
              : t("profiles.subtitle")}
          </div>
        </div>
        {!isDesktop && (
          <div className="preview-mode">
            <Icon name="info" size={14} />
            <span>
              <strong>{t("app.previewMode")}</strong> — {t("app.previewHint")}
            </span>
          </div>
        )}
      </div>

      <div className="hero">
        <div className="hero__main">
          <div className="hero__top">
            <div className="profile-line">
              <div className="avatar">
                {activeAccount?.avatar && activeAccount.avatar.startsWith("#") ? (
                  <span
                    className="avatar__initial"
                    style={{ background: activeAccount.avatar }}
                  >
                    {activeAccount.name.slice(0, 1).toUpperCase()}
                  </span>
                ) : (
                  <span className="avatar__initial">
                    {activeAccount ? activeAccount.name.slice(0, 1).toUpperCase() : "?"}
                  </span>
                )}
              </div>
              <div style={{ minWidth: 0 }}>
                <div className="profile-line__name">
                  {activeAccount ? activeAccount.name : t("accounts.subtitle")}
                </div>
                <div className="profile-line__meta">
                  <Chip tone={accountKind === t("accounts.offline") ? "muted" : "default"}>
                    {accountKind}
                  </Chip>
                  <Chip>{activeProfile?.mcVersion ?? "—"}</Chip>
                  {activeProfile && activeProfile.loader !== "vanilla" && (
                    <Chip tone="hot">{activeProfile.loader}</Chip>
                  )}
                  {isInstalled ? (
                    <Chip>{t("common.installed")}</Chip>
                  ) : (
                    <Chip tone="muted">{t("common.notInstalled")}</Chip>
                  )}
                </div>
              </div>
            </div>
            <div style={{ textAlign: "right", fontSize: 11.5, color: "var(--silver-500)" }}>
              <div>{t("home.lastPlayed")}</div>
              <div style={{ color: "var(--silver-300)", marginTop: 2 }}>
                {activeProfile?.lastPlayed
                  ? relativeTime(activeProfile.lastPlayed)
                  : t("home.neverPlayed")}
              </div>
            </div>
          </div>

          <div className="hero__center">
            <button
              type="button"
              className={`play${busy ? " play--busy" : ""}${game.running ? " play--running" : ""}`}
              onClick={() => void handlePlay()}
              disabled={phase === "install" || phase === "launch"}
              aria-label={playLabel}
            >
              {!busy && !game.running && <span className="play__ring" />}
              {playLabel}
            </button>
          </div>

          <div className="hero__foot">
            <div className="hero__progress">
              {installTask ? (
                <ProgressBar
                  value={installTask.current}
                  total={installTask.total}
                  label={
                    <>
                      <span>
                        {t("versions.inProgress", { version: versionId })} · {installTask.message}
                      </span>
                      <span>
                        {formatMb(Math.round(installTask.bytes / (1024 * 1024)))} /{" "}
                        {formatMb(Math.round(installTask.totalBytes / (1024 * 1024)))}
                      </span>
                    </>
                  }
                />
              ) : (
                <div style={{ fontSize: 11.5, color: "var(--silver-500)" }}>
                  {activeProfile && !isInstalled
                    ? t("home.needsInstall")
                    : game.running && game.session
                      ? `${t("home.running")} · pid ${game.session.pid}`
                      : `${settings ? formatMb(settings.maxRamMb) : "—"} ${t("status.ram")}`}
                </div>
              )}
            </div>
            <div className="hero__actions">
              <Button size="sm" variant="ghost" icon="users" onClick={() => onNavigate("profiles")}>
                {t("home.changeProfile")}
              </Button>
              <Button size="sm" variant="ghost" icon="book" onClick={() => onNavigate("library")}>
                {t("nav.library")}
              </Button>
              <Button size="sm" variant="ghost" icon="terminal" onClick={() => onNavigate("logs")}>
                {t("nav.logs")}
              </Button>
            </div>
          </div>
        </div>

        <div className="stack">
          <Panel title={t("home.chronicle")}>
            <div className="stat-row">
              <span className="stat-row__key">{t("home.latestRelease")}</span>
              <span className="stat-row__value">{manifest?.latest.release ?? "—"}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("home.latestSnapshot")}</span>
              <span className="stat-row__value">{manifest?.latest.snapshot ?? "—"}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("home.installedVersions")}</span>
              <span className="stat-row__value">{installed.length}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("nav.accounts")}</span>
              <span className="stat-row__value">{accounts.length}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("profiles.created")}</span>
              <span className="stat-row__value">{formatDate(activeProfile?.createdAt)}</span>
            </div>
          </Panel>

          <Panel title={t("home.system")}>
            <div className="stat-row">
              <span className="stat-row__key">{t("home.totalRam")}</span>
              <span className="stat-row__value">{system ? formatMb(system.totalRamMb) : "—"}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("home.freeRam")}</span>
              <span className="stat-row__value">
                {system ? formatMb(system.availableRamMb) : "—"}
              </span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("home.cpu")}</span>
              <span className="stat-row__value">{system?.cpuThreads ?? "—"}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("status.java")}</span>
              <span className="stat-row__value">
                {javaMajor ? `Java ${javaMajor}` : "—"}
              </span>
            </div>
          </Panel>

          <Panel
            title={t("home.recentLog")}
            actions={
              <Button size="sm" variant="ghost" onClick={() => onNavigate("logs")}>
                {t("common.open")}
              </Button>
            }
          >
            <div
              className="log-view"
              style={{ height: 132, fontSize: 10.5, padding: "8px 10px" }}
            >
              {liveLog.length === 0 ? (
                <span style={{ color: "var(--silver-600)" }}>{t("home.noLog")}</span>
              ) : (
                liveLog.slice(-8).join("\n")
              )}
            </div>
          </Panel>
        </div>
      </div>
    </div>
  );
}
