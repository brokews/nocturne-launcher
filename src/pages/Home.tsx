import { useEffect, useMemo, useState } from "react";
import { Button } from "../components/Button";
import { SelectField } from "../components/Field";
import { Icon } from "../components/Icons";
import { Chip, Panel, ProgressBar } from "../components/Panel";
import { errorMessage, formatDate, formatMb, relativeTime } from "../lib/format";
import { api, isDesktop } from "../lib/ipc";
import { useStore } from "../state/store";
import type { Profile } from "../lib/types";
import type { PageId } from "../components/Sidebar";

export function HomePage({ onNavigate }: { onNavigate: (page: PageId) => void }) {
  const {
    t,
    settings,
    activeProfile,
    activeProfileId,
    profiles,
    activeAccount,
    accounts,
    installed,
    runningTasks,
    game,
    manifest,
    system,
    notify,
    askConfirm,
    refreshGame,
    reloadInstalled,
    reloadManifest,
    saveSettings,
    setActiveAccount,
    setActiveProfile,
  } = useStore();

  const [phase, setPhase] = useState<"idle" | "install" | "launch">("idle");
  const [selectedVersion, setSelectedVersion] = useState(
    activeProfile?.installedVersion ?? activeProfile?.mcVersion ?? "",
  );
  const [javaMajor, setJavaMajor] = useState<number | null>(null);
  const [javaAvailable, setJavaAvailable] = useState<boolean | null>(null);
  const [javaInstallBusy, setJavaInstallBusy] = useState(false);

  useEffect(() => {
    void reloadInstalled();
    void reloadManifest();
  }, [reloadInstalled, reloadManifest]);

  useEffect(() => {
    if (!selectedVersion && manifest?.latest.release) {
      setSelectedVersion(manifest.latest.release);
    }
  }, [selectedVersion, manifest?.latest.release]);

  useEffect(() => {
    if (!selectedVersion) {
      setJavaMajor(null);
      setJavaAvailable(null);
      return;
    }
    let cancelled = false;
    setJavaAvailable(null);
    const checkJava = async () => {
      const required = await api.javaRequirement(selectedVersion);
      if (!cancelled) setJavaMajor(required);
      if (!isDesktop) return;
      let runtimes = await api.detectJava();
      const configuredPath = settings?.javaPath?.trim();
      if (
        configuredPath &&
        !runtimes.some((runtime) => runtime.path.toLowerCase() === configuredPath.toLowerCase())
      ) {
        try {
          runtimes = [...runtimes, await api.probeJava(configuredPath)];
        } catch {
          // A stale global path is handled by the install suggestion below.
        }
      }
      const configuredRuntime = configuredPath
        ? runtimes.find((runtime) => runtime.path.toLowerCase() === configuredPath.toLowerCase())
        : undefined;
      const available = configuredPath
        ? Boolean(configuredRuntime && configuredRuntime.major >= required)
        : runtimes.some((runtime) => runtime.major >= required);
      if (!cancelled) setJavaAvailable(available);
    };
    void checkJava().catch(() => {
      if (!cancelled) setJavaAvailable(null);
    });
    return () => {
      cancelled = true;
    };
  }, [selectedVersion, settings?.javaPath]);

  useEffect(() => {
    if (game.running) setPhase("idle");
  }, [game.running]);

  // A version JSON alone is not an installation: only `complete` means the
  // game jar is really there.
  const installedVersion = useMemo(
    () => installed.find((version) => version.id === selectedVersion),
    [installed, selectedVersion],
  );
  const isInstalled = Boolean(installedVersion?.complete);
  // When the selected version is the active profile's own version, the profile
  // is launched through launch_game so its Java, RAM, JVM arguments, account
  // and isolated mods folder are used.
  const profileVersion = activeProfile
    ? (activeProfile.installedVersion ?? activeProfile.mcVersion)
    : null;
  const launchesProfile = Boolean(activeProfile && selectedVersion === profileVersion);
  const versionOptions = useMemo(() => {
    const options = new Map<string, string>();
    for (const version of manifest?.versions ?? []) {
      if (version.type === "release" || version.type === "snapshot") {
        options.set(version.id, version.id);
      }
    }
    for (const version of installed) {
      if (!options.has(version.id)) {
        options.set(
          version.id,
          `${version.id}${version.loader ? ` · ${version.loader}` : ""}`,
        );
      }
    }
    return [...options].map(([value, label]) => ({ value, label }));
  }, [manifest, installed]);

  const installTask = runningTasks.find((task) => task.taskId.startsWith("install-"));
  const busy = phase === "install" || phase === "launch" || javaInstallBusy;
  const percent =
    installTask && installTask.total > 0
      ? Math.round((installTask.current / installTask.total) * 100)
      : 0;

  async function installRequiredJava(): Promise<boolean> {
    if (!javaMajor) return false;
    setJavaInstallBusy(true);
    try {
      const runtime = await api.installJava(javaMajor);
      await saveSettings({ javaPath: runtime.path });
      setJavaAvailable(true);
      notify(t("toast.javaInstalled", { major: javaMajor }), "success");
      return true;
    } catch (cause) {
      notify(errorMessage(cause), "error");
      return false;
    } finally {
      setJavaInstallBusy(false);
    }
  }

  // Choosing a build switches the active profile and the version shown, so the
  // play button immediately launches what the card describes.
  async function selectBuild(profile: Profile) {
    if (profile.id !== activeProfileId) {
      await setActiveProfile(profile.id);
    }
    setSelectedVersion(profile.installedVersion ?? profile.mcVersion);
  }

  async function handlePlay() {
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
    if (!selectedVersion) {
      onNavigate("versions");
      return;
    }
    if (!activeAccount) {
      onNavigate("accounts");
      return;
    }
    if (javaInstallBusy) return;
    if (isDesktop && javaMajor && javaAvailable === false) {
      const approved = await askConfirm({
        title: t("home.javaOfferTitle", { major: javaMajor }),
        message: t("home.javaOfferMessage", { major: javaMajor }),
        confirmLabel: t("home.javaInstall", { major: javaMajor }),
      });
      if (!approved || !(await installRequiredJava())) return;
    }
    try {
      if (!isInstalled) {
        setPhase("install");
        if (launchesProfile && activeProfile) {
          // A loader is installed for the profile's Minecraft version, never for
          // the loader's own version id.
          await api.installGame(
            activeProfile.mcVersion,
            activeProfile.loader,
            activeProfile.loaderVersion,
            activeProfile.id,
          );
        } else {
          await api.installGame(selectedVersion, "vanilla", null, null);
        }
        await reloadInstalled();
      }
      setPhase("launch");
      if (launchesProfile && activeProfile) {
        await api.launchGame(activeProfile.id);
      } else {
        await api.launchQuick(selectedVersion, activeAccount?.id ?? null);
      }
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
      : activeAccount.kind === "elyby"
        ? t("accounts.elyby")
        : t("accounts.offline")
    : t("common.none");

  return (
    <div className="page home-page">
      <div className="page__head">
        <div>
          <div className="eyebrow">NOCTURNE</div>
          <h1 className="page__title">
            {activeProfile ? activeProfile.name : t("home.quickPlay")}
          </h1>
          <div className="page__subtitle">
            {selectedVersion ? `${selectedVersion} · ${t("home.quickPlay")}` : t("profiles.subtitle")}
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
              <div style={{ minWidth: 0 }}>
                <div className="profile-line__name">
                  {activeAccount ? activeAccount.name : t("accounts.subtitle")}
                </div>
                <div className="profile-line__meta">
                  <Chip tone={accountKind === t("accounts.offline") ? "muted" : "default"}>
                    {accountKind}
                  </Chip>
                  <Chip>{selectedVersion || "—"}</Chip>
                  {installedVersion?.loader && (
                    <Chip tone="hot">{installedVersion.loader}</Chip>
                  )}
                  {isInstalled ? (
                    <Chip>{t("common.installed")}</Chip>
                  ) : (
                    <Chip tone="muted">{t("common.notInstalled")}</Chip>
                  )}
                </div>
              </div>
            </div>
            <div className="home-selectors">
              <SelectField
                label={t("home.chooseAccount")}
                value={activeAccount?.id ?? ""}
                disabled={game.running}
                onChange={(id) => (id ? void setActiveAccount(id) : onNavigate("accounts"))}
                options={
                  accounts.length
                    ? accounts.map((account) => ({
                        value: account.id,
                        label: `${account.name} · ${account.kind === "microsoft" ? t("accounts.microsoft") : account.kind === "elyby" ? t("accounts.elyby") : t("accounts.offline")}`,
                      }))
                    : [{ value: "", label: t("home.noAccount") }]
                }
              />
              <SelectField
                label={t("home.chooseVersion")}
                value={selectedVersion}
                disabled={game.running || versionOptions.length === 0}
                onChange={setSelectedVersion}
                options={
                  selectedVersion && !versionOptions.some((option) => option.value === selectedVersion)
                    ? [{ value: selectedVersion, label: selectedVersion }, ...versionOptions]
                    : versionOptions.length
                      ? versionOptions
                      : [{ value: "", label: t("common.loading") }]
                }
              />
              <div className="home-last-played">
                <span>{t("home.lastPlayed")}</span>
                <strong>
                  {activeProfile?.lastPlayed
                    ? relativeTime(activeProfile.lastPlayed)
                    : t("home.neverPlayed")}
                </strong>
              </div>
            </div>
          </div>

          {isDesktop && javaAvailable === false && javaMajor !== null && (
            <div className="home-java-callout">
              <div>
                <strong>{t("home.javaRequired", { major: javaMajor })}</strong>
                <span>{t("home.javaHint")}</span>
              </div>
              <Button
                size="sm"
                variant="ghost"
                icon="download"
                loading={javaInstallBusy}
                onClick={() => void installRequiredJava()}
              >
                {t("home.javaInstall", { major: javaMajor })}
              </Button>
            </div>
          )}

          <div className="hero__center">
            <button
              type="button"
              className={`home-launch${game.running ? " home-launch--running" : ""}`}
              onClick={() => void handlePlay()}
              disabled={busy}
              aria-label={playLabel}
            >
              <span className="home-launch__symbol">
                {busy ? (
                  <span className="btn__spinner" />
                ) : (
                  <Icon name={game.running ? "stop" : "play"} />
                )}
              </span>
              <span className="home-launch__copy">
                <strong>{playLabel}</strong>
                <small>{selectedVersion || t("home.chooseVersion")}</small>
              </span>
              <span className="home-launch__hint">
                {game.running
                  ? t("home.running")
                  : isInstalled
                    ? t("status.ready")
                    : t("home.needsInstall")}
              </span>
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
                        {t("versions.inProgress", { version: selectedVersion })} · {installTask.message}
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
                  {selectedVersion && !isInstalled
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
        </div>
      </div>

      {profiles.length > 0 && (
        <section className="build-strip" aria-label={t("home.builds")}>
          {profiles.map((profile) => {
            const isActive = profile.id === activeProfileId;
            const loader = profile.loader && profile.loader !== "vanilla" ? profile.loader : null;
            return (
              <button
                key={profile.id}
                type="button"
                className={`build-card${isActive ? " is-active" : ""}`}
                aria-pressed={isActive}
                disabled={game.running}
                onClick={() => void selectBuild(profile)}
              >
                <span className="build-card__name">{profile.name}</span>
                <span className="build-card__meta">
                  {profile.mcVersion}
                  {loader ? ` · ${loader}` : ""}
                </span>
                <span className="build-card__foot">
                  {profile.installedVersion ? t("common.installed") : t("common.notInstalled")}
                </span>
              </button>
            );
          })}
        </section>
      )}
    </div>
  );
}
