import { useEffect, useMemo, useState } from "react";
import markUrl from "../../assets/branding/nocturne-mark.svg";
import { Button } from "../components/Button";
import { SelectField } from "../components/Field";
import { Icon } from "../components/Icons";
import { ProgressBar } from "../components/Panel";
import { errorMessage, formatMb, relativeTime } from "../lib/format";
import { api, isDesktop } from "../lib/ipc";
import { useStore } from "../state/store";
import type { Profile } from "../lib/types";
import type { PageId } from "../components/Sidebar";

// Loader ids are lowercase identifiers; the interface writes them the way the
// loaders themselves are named.
const LOADER_NAMES: Record<string, string> = {
  vanilla: "Vanilla",
  fabric: "Fabric",
  quilt: "Quilt",
  forge: "Forge",
  neoforge: "NeoForge",
  optifine: "OptiFine",
};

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

  const loaderName = useMemo(() => {
    const loader = installedVersion?.loader ?? activeProfile?.loader ?? "";
    if (!loader || loader.toLowerCase() === "vanilla") return LOADER_NAMES.vanilla;
    return LOADER_NAMES[loader.toLowerCase()] ?? loader;
  }, [installedVersion?.loader, activeProfile?.loader]);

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
  // play button immediately launches what the item describes.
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

  return (
    <div className="page home-page">
      <div className="home-bar">
        <div className="home-bar__brand">
          <img src={markUrl} alt="" />
          <span>NOCTURNE</span>
        </div>
        <div className="home-bar__side">
          {profiles.length > 0 && (
            <div className="home-builds" role="group" aria-label={t("home.builds")}>
              {profiles.map((profile) => {
                const isActive = profile.id === activeProfileId;
                const loader =
                  profile.loader && profile.loader.toLowerCase() !== "vanilla"
                    ? profile.loader
                    : null;
                return (
                  <button
                    key={profile.id}
                    type="button"
                    className={`home-build${isActive ? " is-active" : ""}`}
                    aria-pressed={isActive}
                    disabled={game.running}
                    title={loader ? `${profile.mcVersion} · ${loader}` : profile.mcVersion}
                    onClick={() => void selectBuild(profile)}
                  >
                    <span>{profile.name}</span>
                    <span className="home-build__meta">{profile.mcVersion}</span>
                  </button>
                );
              })}
            </div>
          )}
          {!isDesktop && (
            <div className="preview-mode" title={t("app.previewHint")}>
              <Icon name="info" size={13} />
              <span>{t("app.previewMode")}</span>
            </div>
          )}
        </div>
      </div>

      <div className="home-stage">
        <div className="home-stage__inner">
          <h1 className="home-stage__title">
            {activeProfile ? activeProfile.name : t("home.quickPlay")}
          </h1>
          <div className="home-stage__line">
            <span>{selectedVersion || t("home.chooseVersion")}</span>
            <span className="home-stage__dot" aria-hidden="true" />
            <span>{loaderName}</span>
            <span className="home-stage__dot" aria-hidden="true" />
            <span>{isInstalled ? t("common.installed") : t("common.notInstalled")}</span>
          </div>
          {activeProfile?.lastPlayed && (
            <div className="home-stage__hint">
              {t("home.lastPlayed")} · {relativeTime(activeProfile.lastPlayed)}
            </div>
          )}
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
        </div>
      </div>

      <div className="home-dock">
        <div className="home-dock__left">
          <button
            type="button"
            className={`home-play${game.running ? " home-play--running" : ""}`}
            onClick={() => void handlePlay()}
            disabled={busy}
            aria-label={playLabel}
          >
            {busy ? (
              <span className="btn__spinner" />
            ) : (
              <Icon name={game.running ? "stop" : "play"} size={14} />
            )}
            <span>{playLabel}</span>
          </button>
          <div className="home-dock__status">
            {installTask ? (
              <div style={{ width: "100%" }}>
                <ProgressBar
                  value={installTask.current}
                  total={installTask.total}
                  label={
                    <span>
                      {t("versions.inProgress", { version: selectedVersion })} · {percent}%
                    </span>
                  }
                />
              </div>
            ) : (
              <span>
                {game.running
                  ? `${t("home.running")}${game.session ? ` · pid ${game.session.pid}` : ""}`
                  : `${settings ? formatMb(settings.maxRamMb) : "—"} ${t("status.ram")} · ${
                      javaMajor ? `Java ${javaMajor}` : t("common.none")
                    }`}
              </span>
            )}
          </div>
        </div>

        <div className="home-dock__fields">
          <SelectField
            label={t("home.chooseAccount")}
            value={activeAccount?.id ?? ""}
            disabled={game.running}
            onChange={(id) => (id ? void setActiveAccount(id) : onNavigate("accounts"))}
            options={
              accounts.length
                ? accounts.map((account) => ({
                    value: account.id,
                    label: `${account.name} · ${
                      account.kind === "microsoft"
                        ? t("accounts.microsoft")
                        : account.kind === "elyby"
                          ? t("accounts.elyby")
                          : t("accounts.offline")
                    }`,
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
        </div>
      </div>
    </div>
  );
}
