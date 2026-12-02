import { useEffect, useMemo, useState } from "react";
import { Button, IconButton } from "../components/Button";
import { SelectField, SearchBox, Tabs } from "../components/Field";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Chip, Empty, Panel, ProgressBar } from "../components/Panel";
import { errorMessage, formatDate, formatMb } from "../lib/format";
import { api, isDesktop } from "../lib/ipc";
import { useStore } from "../state/store";
import type { InstalledVersion, LoaderVersion, VersionSummary } from "../lib/types";

type Filter = "all" | "release" | "snapshot" | "installed";

const LOADERS = [
  { value: "vanilla", label: "Vanilla" },
  { value: "fabric", label: "Fabric" },
  { value: "quilt", label: "Quilt" },
  { value: "forge", label: "Forge" },
  { value: "neoforge", label: "NeoForge" },
];

export function VersionsPage() {
  const {
    t,
    manifest,
    installed,
    profiles,
    activeProfile,
    runningTasks,
    notify,
    reloadInstalled,
    reloadProfiles,
    reloadManifest,
    askConfirm,
    settings,
    saveSettings,
  } = useStore();

  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [target, setTarget] = useState<VersionSummary | null>(null);
  const [loader, setLoader] = useState("vanilla");
  const [loaderVersion, setLoaderVersion] = useState("");
  const [loaderList, setLoaderList] = useState<LoaderVersion[]>([]);
  const [loaderBusy, setLoaderBusy] = useState(false);
  const [profileId, setProfileId] = useState(activeProfile?.id ?? "");
  const [busy, setBusy] = useState(false);
  const [javaMajor, setJavaMajor] = useState<number | null>(null);
  const [javaAvailable, setJavaAvailable] = useState<boolean | null>(null);
  const [javaInstallBusy, setJavaInstallBusy] = useState(false);

  useEffect(() => {
    void reloadManifest();
    void reloadInstalled();
  }, [reloadManifest, reloadInstalled]);

  useEffect(() => {
    if (!profileId && activeProfile) setProfileId(activeProfile.id);
  }, [activeProfile, profileId]);

  const versions = useMemo(() => {
    const list = manifest?.versions ?? [];
    const filtered = list.filter((version) => {
      if (filter === "release" && version.type !== "release") return false;
      if (filter === "snapshot" && version.type !== "snapshot") return false;
      if (filter === "all" && version.type !== "release" && version.type !== "snapshot") return false;
      if (query.trim() && !version.id.toLowerCase().includes(query.trim().toLowerCase()))
        return false;
      return true;
    });
    return filtered.slice(0, 400);
  }, [manifest, filter, query]);

  const installTask = runningTasks.find((task) => task.taskId.startsWith("install-"));

  async function openInstall(version: VersionSummary) {
    setTarget(version);
    setLoader("vanilla");
    setLoaderVersion("");
    setLoaderList([]);
    setProfileId(activeProfile?.id ?? "");
  }

  useEffect(() => {
    if (!target) {
      setJavaMajor(null);
      setJavaAvailable(null);
      return;
    }
    let cancelled = false;
    setJavaAvailable(null);
    const checkJava = async () => {
      const required = await api.javaRequirement(target.id);
      if (!cancelled) setJavaMajor(required);
      if (!isDesktop) return;
      let runtimes = await api.detectJava();
      const selectedProfile = profiles.find((profile) => profile.id === profileId);
      const profileJavaPath = selectedProfile?.javaPath?.trim();
      if (
        profileJavaPath &&
        !runtimes.some((runtime) => runtime.path.toLowerCase() === profileJavaPath.toLowerCase())
      ) {
        try {
          runtimes = [...runtimes, await api.probeJava(profileJavaPath)];
        } catch {
          // A stale profile path is handled by the install suggestion below.
        }
      }
      const available = runtimes.some(
        (runtime) => runtime.major === required || (required >= 16 && runtime.major > required),
      );
      if (!cancelled) setJavaAvailable(available);
    };
    void checkJava().catch(() => {
      if (!cancelled) setJavaAvailable(null);
    });
    return () => {
      cancelled = true;
    };
  }, [target?.id, profileId, profiles]);

  useEffect(() => {
    if (!target || loader === "vanilla") {
      setLoaderList([]);
      setLoaderVersion("");
      return;
    }
    let cancelled = false;
    setLoaderBusy(true);
    api
      .loaderVersions(loader, target.id)
      .then((list) => {
        if (cancelled) return;
        setLoaderList(list);
        setLoaderVersion(list[0]?.version ?? "");
      })
      .catch((cause) => notify(errorMessage(cause), "error"))
      .finally(() => {
        if (!cancelled) setLoaderBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [target, loader, notify]);

  async function installSuggestedJava(): Promise<boolean> {
    if (!javaMajor) return false;
    setJavaInstallBusy(true);
    try {
      const runtime = await api.installJava(javaMajor);
      const selectedProfile = profiles.find((profile) => profile.id === profileId);
      if (selectedProfile) {
        await api.updateProfile({ ...selectedProfile, javaPath: runtime.path });
        await reloadProfiles();
      } else {
        await saveSettings({ javaPath: runtime.path });
      }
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

  async function install() {
    if (!target) return;
    if (loader !== "vanilla" && !loaderVersion) {
      notify(t("versions.noLoaderBuilds"), "error");
      return;
    }
    if (isDesktop && javaMajor && javaAvailable === false) {
      const approved = await askConfirm({
        title: t("home.javaOfferTitle", { major: javaMajor }),
        message: t("home.javaOfferMessage", { major: javaMajor }),
        confirmLabel: t("home.javaInstall", { major: javaMajor }),
      });
      if (approved && !(await installSuggestedJava())) return;
    }
    setBusy(true);
    try {
      await api.installGame(
        target.id,
        loader,
        loader === "vanilla" ? null : loaderVersion,
        profileId || null,
      );
      notify(t("toast.installed"), "success");
      await reloadInstalled();
      await reloadProfiles();
      setTarget(null);
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  }

  async function verify(versionId: string) {
    try {
      const report = await api.verifyGame(versionId);
      notify(
        t("versions.verified", { count: report.checked, broken: report.broken.length }),
        report.broken.length === 0 ? "success" : "error",
      );
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function repair(versionId: string) {
    try {
      await api.repairGame(versionId);
      notify(t("toast.verified"), "success");
      await reloadInstalled();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function remove(versionId: string) {
    const ok = await askConfirm({
      title: t("versions.delete"),
      message: t("versions.deleteConfirm"),
      confirmLabel: t("common.delete"),
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteVersion(versionId);
      notify(t("toast.deleted"), "success");
      await reloadInstalled();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  const installedRows: InstalledVersion[] = installed;

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{t("nav.versions")}</div>
          <h1 className="page__title">{t("versions.title")}</h1>
          <div className="page__subtitle">{t("versions.subtitle")}</div>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <Button
            variant="ghost"
            icon="external"
            onClick={() =>
              void api.openExternal("https://optifine.net/downloads").catch((cause) =>
                notify(errorMessage(cause), "error"),
              )
            }
          >
            {t("versions.optifine")}
          </Button>
          <Button
            variant="ghost"
            icon="refresh"
            onClick={() => {
              void reloadManifest(true);
              void reloadInstalled();
            }}
          >
            {t("common.refresh")}
          </Button>
        </div>
      </div>

      <Panel className="panel--flat" style={{ marginBottom: 16 }}>
        <div className="field__hint">{t("versions.optifineHint")}</div>
      </Panel>

      {installTask && (
        <Panel className="panel--flat" style={{ marginBottom: 16 }}>
          <div style={{ fontSize: 12, color: "var(--silver-300)", marginBottom: 8 }}>
            {installTask.kind} · {installTask.message}
          </div>
          <ProgressBar
            value={installTask.current}
            total={installTask.total}
            label={
              <>
                <span>
                  {installTask.current} / {installTask.total}
                </span>
                <span>
                  {formatMb(Math.round(installTask.bytes / (1024 * 1024)))} /{" "}
                  {formatMb(Math.round(installTask.totalBytes / (1024 * 1024)))}
                </span>
              </>
            }
          />
          <div style={{ marginTop: 10 }}>
            <Button
              size="sm"
              variant="danger"
              onClick={() => void api.cancelTask(installTask.taskId)}
            >
              {t("common.cancel")}
            </Button>
          </div>
        </Panel>
      )}

      <div className="toolbar">
        <Tabs
          value={filter}
          onChange={setFilter}
          items={[
            { value: "all", label: t("versions.all") },
            { value: "release", label: t("versions.release") },
            { value: "snapshot", label: t("versions.snapshot") },
            { value: "installed", label: t("versions.installedTab") },
          ]}
        />
        <div className="toolbar__spacer" />
        {filter !== "installed" && (
          <SearchBox value={query} onChange={setQuery} placeholder={t("versions.search")} />
        )}
      </div>

      {filter === "installed" ? (
        installedRows.length === 0 ? (
          <Empty title={t("common.notInstalled")} hint={t("versions.subtitle")} />
        ) : (
          <div className="list">
            {installedRows.map((row) => (
              <div key={row.id} className="row">
                <div className="row__body">
                  <div className="row__title">
                    <Icon name="layers" size={14} />
                    {row.id}
                    {row.loader && <span className="badge-loader">{row.loader}</span>}
                  </div>
                  <div className="row__meta">
                    {formatMb(Math.round(row.sizeBytes / (1024 * 1024)))} ·{" "}
                    {row.mcVersion ?? "—"} · {formatDate(row.modifiedAt)}
                  </div>
                </div>
                <div className="row__actions">
                  <Button size="sm" variant="ghost" onClick={() => void verify(row.id)}>
                    {t("versions.verify")}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => void repair(row.id)}>
                    {t("versions.repair")}
                  </Button>
                  <IconButton
                    name="trash"
                    label={t("common.delete")}
                    onClick={() => void remove(row.id)}
                  />
                </div>
              </div>
            ))}
          </div>
        )
      ) : (
        <div className="list">
          {versions.map((version) => {
            const isInstalled =
              installed.some((entry) => entry.id === version.id) ||
              installed.some((entry) => entry.mcVersion === version.id);
            return (
              <div key={version.id} className="row">
                <div className="row__body">
                  <div className="row__title">
                    {version.id}
                    <Chip tone={version.type === "snapshot" ? "muted" : "default"}>
                      {version.type}
                    </Chip>
                    {isInstalled && <Chip tone="hot">{t("common.installed")}</Chip>}
                  </div>
                  <div className="row__meta">{formatDate(version.releaseTime)}</div>
                </div>
                <div className="row__actions">
                  <Button size="sm" variant="primary" icon="download" onClick={() => void openInstall(version)}>
                    {t("versions.install")}
                  </Button>
                </div>
              </div>
            );
          })}
          {versions.length === 0 && <Empty title={t("versions.search")} />}
        </div>
      )}

      {target && (
        <Modal
          title={`${t("versions.install")} ${target.id}`}
          onClose={() => setTarget(null)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setTarget(null)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                icon="download"
                loading={busy}
                disabled={loader !== "vanilla" && !loaderVersion}
                onClick={() => void install()}
              >
                {t("versions.install")}
              </Button>
            </>
          }
        >
          <div className="form-grid">
            <SelectField
              label={t("versions.loader")}
              value={loader}
              onChange={setLoader}
              options={LOADERS.map((entry) => ({ value: entry.value, label: entry.label }))}
            />
            {loader !== "vanilla" && (
              <SelectField
                label={t("versions.loaderVersion")}
                value={loaderVersion}
                onChange={setLoaderVersion}
                disabled={loaderBusy || loaderList.length === 0}
                hint={
                  loaderList.length === 0 && !loaderBusy ? t("versions.noLoaderBuilds") : undefined
                }
                options={
                  loaderList.length === 0
                    ? [{ value: "", label: loaderBusy ? t("common.loading") : "—" }]
                    : loaderList.map((entry) => ({
                        value: entry.version,
                        label: `${entry.version}${entry.stable ? " · stable" : ""}`,
                      }))
                }
              />
            )}
            <SelectField
              label={t("versions.installFor")}
              value={profileId}
              onChange={setProfileId}
              options={[
                { value: "", label: t("common.none") },
                ...profiles.map((profile) => ({
                  value: profile.id,
                  label: `${profile.name} · ${profile.mcVersion}`,
                })),
              ]}
              hint={settings ? `${t("status.ram")}: ${formatMb(settings.maxRamMb)}` : undefined}
            />
          </div>
          {isDesktop && javaAvailable === false && javaMajor !== null && (
            <div className="home-java-callout versions-java-callout">
              <div>
                <strong>{t("home.javaRequired", { major: javaMajor })}</strong>
                <span>{t("home.javaHint")}</span>
              </div>
              <Button
                size="sm"
                variant="ghost"
                icon="download"
                loading={javaInstallBusy}
                onClick={() => void installSuggestedJava()}
              >
                {t("home.javaInstall", { major: javaMajor })}
              </Button>
            </div>
          )}
          <div className="field__hint">
            {t("versions.subtitle")}
          </div>
        </Modal>
      )}
    </div>
  );
}
