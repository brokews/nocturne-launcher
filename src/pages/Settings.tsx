import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { Button } from "../components/Button";
import { SelectField, SliderRow, Tabs, TextField, Toggle } from "../components/Field";
import { Chip, Empty, Panel, SectionHead } from "../components/Panel";
import { ACCENTS, DEFAULT_APPEARANCE } from "../lib/appearance";
import { errorMessage, formatMb } from "../lib/format";
import { api, isDesktop, pickDirectory, pickFiles } from "../lib/ipc";
import { useStore } from "../state/store";
import type { JavaInfo, UpdateStatus } from "../lib/types";

type Section =
  | "general"
  | "appearance"
  | "minecraft"
  | "java"
  | "downloads"
  | "backup"
  | "advanced";

export function SettingsPage() {
  const { t, settings, system, activeProfile, notify, saveSettings, reload, askConfirm } = useStore();
  const [section, setSection] = useState<Section>("general");
  const [javaList, setJavaList] = useState<JavaInfo[]>([]);
  const [javaBusy, setJavaBusy] = useState(false);
  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  const [updateBusy, setUpdateBusy] = useState(false);
  const [draft, setDraft] = useState({
    minecraftDir: "",
    javaPath: "",
    jvmArgs: "",
    extraArgs: "",
    updaterManifestUrl: "",
  });
  const initialized = useRef(false);

  useEffect(() => {
    if (!settings || initialized.current) return;
    initialized.current = true;
    setDraft({
      minecraftDir: settings.minecraftDir ?? "",
      javaPath: settings.javaPath ?? "",
      jvmArgs: settings.jvmArgs,
      extraArgs: settings.extraGameArgs,
      updaterManifestUrl: settings.updaterManifestUrl ?? "",
    });
  }, [settings]);

  const scanJava = useMemo(
    () => async () => {
      setJavaBusy(true);
      try {
        setJavaList(await api.detectJava());
      } catch (cause) {
        notify(errorMessage(cause), "error");
      } finally {
        setJavaBusy(false);
      }
    },
    [notify],
  );

  useEffect(() => {
    void scanJava();
  }, [scanJava]);

  if (!settings) {
    return (
      <div className="page">
        <Empty title={t("common.loading")} />
      </div>
    );
  }

  const appearance = settings.appearance;
  const background = appearance.background;
  const effects = appearance.effects;

  function patchAppearance(patch: Partial<typeof appearance>) {
    void saveSettings({ appearance: { ...appearance, ...patch } });
  }

  function patchBackground(patch: Partial<typeof background>) {
    void saveSettings({
      appearance: { ...appearance, background: { ...background, ...patch } },
    });
  }

  function patchEffects(patch: Partial<typeof effects>) {
    void saveSettings({
      appearance: { ...appearance, effects: { ...effects, ...patch } },
    });
  }

  // "Restore defaults" puts the look back without touching the imported
  // background file, which has its own reset button next to the import.
  function resetAppearance() {
    void saveSettings({
      appearance: {
        ...appearance,
        theme: DEFAULT_APPEARANCE.theme,
        accent: DEFAULT_APPEARANCE.accent,
        panelOpacity: DEFAULT_APPEARANCE.panelOpacity,
        glassBlur: DEFAULT_APPEARANCE.glassBlur,
        density: DEFAULT_APPEARANCE.density,
        effects: { particles: true, fog: true, glow: true, animations: true, intensity: 0.8 },
      },
    });
    notify(t("toast.saved"), "success");
  }

  async function importBackground() {
    try {
      const files = await pickFiles(["png", "jpg", "jpeg", "webp", "avif", "bmp", "gif"], false);
      if (files.length === 0) return;
      const result = await api.importBackground(files[0]);
      await saveSettings({ appearance: { ...appearance, background: result } });
      notify(t("toast.backgroundSet"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function resetBackground() {
    try {
      const result = await api.resetBackground();
      await saveSettings({ appearance: { ...appearance, background: result } });
      notify(t("toast.backgroundReset"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function commitDraft() {
    await saveSettings({
      minecraftDir: draft.minecraftDir.trim() || null,
      javaPath: draft.javaPath.trim() || null,
      jvmArgs: draft.jvmArgs,
      extraGameArgs: draft.extraArgs,
      updaterManifestUrl: draft.updaterManifestUrl.trim() || null,
    });
    notify(t("toast.saved"), "success");
  }

  const totalRam = system?.totalRamMb ?? 8192;
  const maxCeiling = Math.max(2048, Math.min(32768, Math.round(totalRam / 512) * 512));
  const requiredJava = 21;

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{t("nav.settings")}</div>
          <h1 className="page__title">{t("settings.title")}</h1>
          <div className="page__subtitle">{t("settings.subtitle")}</div>
        </div>
        <Button variant="primary" icon="save" onClick={() => void commitDraft()}>
          {t("common.save")}
        </Button>
      </div>

      <div className="toolbar">
        <Tabs
          value={section}
          onChange={setSection}
          items={[
            { value: "general", label: t("settings.general") },
            { value: "appearance", label: t("settings.appearance") },
            { value: "minecraft", label: t("settings.minecraft") },
            { value: "java", label: t("settings.java") },
            { value: "downloads", label: t("settings.downloads") },
            { value: "backup", label: t("settings.backup") },
            { value: "advanced", label: t("settings.advanced") },
          ]}
        />
      </div>

      {section === "general" && (
        <Panel>
          <div className="form-grid">
            <SelectField
              label={t("settings.language")}
              value={settings.language}
              onChange={(language) => void saveSettings({ language })}
              options={[
                { value: "auto", label: t("settings.languageAuto") },
                { value: "en", label: "English" },
                { value: "ru", label: "Русский" },
              ]}
            />
            <TextField
              label={t("settings.msClientId")}
              value={settings.msClientId ?? ""}
              onChange={(value) => void saveSettings({ msClientId: value.trim() || null })}
              hint={t("settings.msClientIdHint")}
            />
          </div>
          <div style={{ marginTop: 8 }}>
            <Toggle
              title={t("settings.launchWithWindows")}
              description={t("settings.launchWithWindowsHint")}
              checked={false}
              disabled
              onChange={(launchWithWindows) => void saveSettings({ launchWithWindows })}
            />
            <Toggle
              title={t("settings.minimizeOnLaunch")}
              checked={settings.minimizeOnLaunch}
              onChange={(minimizeOnLaunch) => void saveSettings({ minimizeOnLaunch })}
            />
            <Toggle
              title={t("settings.notifications")}
              description={t("settings.notificationsHint")}
              checked={false}
              disabled
              onChange={(notifications) => void saveSettings({ notifications })}
            />
            <Toggle
              title={t("settings.confirmDestructive")}
              checked={settings.confirmDestructive}
              onChange={(confirmDestructive) => void saveSettings({ confirmDestructive })}
            />
            <Toggle
              title={t("settings.uiSounds")}
              checked={settings.sounds.enabled}
              onChange={(enabled) => void saveSettings({ sounds: { ...settings.sounds, enabled } })}
            />
          </div>
          <div style={{ marginTop: 14, maxWidth: 420 }}>
            <SliderRow
              title={t("settings.soundVolume")}
              value={Math.round(settings.sounds.volume * 100)}
              min={0}
              max={100}
              suffix="%"
              onChange={(value) => void saveSettings({ sounds: { ...settings.sounds, volume: value / 100 } })}
            />
          </div>
        </Panel>
      )}

      {section === "appearance" && (
        <>
          <Panel title={t("settings.theme")}>
            <SelectField
              label={t("settings.theme")}
              value={appearance.theme}
              onChange={(theme) => patchAppearance({ theme })}
              options={[
                { value: "dark", label: t("settings.theme.dark") },
                { value: "nocturne", label: t("settings.theme.nocturne") },
                { value: "silver", label: t("settings.theme.silver") },
                { value: "bloodmoon", label: t("settings.theme.bloodmoon") },
                { value: "frost", label: t("settings.theme.frost") },
              ]}
            />
          </Panel>

          <Panel title={t("appearance.accentTitle")}>
            <div className="accent-row">
              {ACCENTS.map((preset) => {
                const active = appearance.accent === preset.id;
                return (
                  <button
                    key={preset.id}
                    type="button"
                    className={`accent-swatch${active ? " is-active" : ""}`}
                    aria-pressed={active}
                    style={{ "--swatch": preset.base } as CSSProperties}
                    onClick={() => patchAppearance({ accent: preset.id })}
                  >
                    <span className="accent-swatch__dot" aria-hidden="true" />
                    {t(preset.labelKey)}
                  </button>
                );
              })}
            </div>
            <div className="form-grid" style={{ marginTop: 14 }}>
              <SliderRow
                title={t("appearance.panelOpacity")}
                value={appearance.panelOpacity}
                min={30}
                max={95}
                suffix="%"
                onChange={(panelOpacity) => patchAppearance({ panelOpacity })}
              />
              <SliderRow
                title={t("appearance.glassBlur")}
                value={appearance.glassBlur}
                min={0}
                max={40}
                suffix="px"
                onChange={(glassBlur) => patchAppearance({ glassBlur })}
              />
            </div>
            <Toggle
              title={t("appearance.compact")}
              description={t("appearance.compactHint")}
              checked={appearance.density === "compact"}
              onChange={(compact) => patchAppearance({ density: compact ? "compact" : "cozy" })}
            />
            <div
              style={{
                marginTop: 12,
                display: "flex",
                gap: 10,
                alignItems: "center",
                flexWrap: "wrap",
              }}
            >
              <Button variant="ghost" icon="rotate" onClick={resetAppearance}>
                {t("appearance.reset")}
              </Button>
              <span className="field__hint" style={{ flex: 1, minWidth: 220 }}>
                {t("appearance.accentHint")}
              </span>
            </div>
          </Panel>

          <Panel title={t("settings.background")}>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginBottom: 14 }}>
              <Button icon="upload" onClick={() => void importBackground()}>
                {t("settings.backgroundImport")}
              </Button>
              <Button variant="ghost" icon="rotate" onClick={() => void resetBackground()}>
                {t("settings.backgroundReset")}
              </Button>
              <Chip tone={background.kind === "builtin" ? "muted" : "hot"}>{background.kind}</Chip>
            </div>
            <div className="form-grid">
              <SliderRow
                title={t("settings.backgroundDim")}
                value={background.dim}
                min={0}
                max={90}
                suffix="%"
                onChange={(dim) => patchBackground({ dim })}
              />
              <SliderRow
                title={t("settings.backgroundBlur")}
                value={background.blur}
                min={0}
                max={40}
                suffix="px"
                onChange={(blur) => patchBackground({ blur })}
              />
              <SliderRow
                title={t("settings.backgroundScale")}
                value={Math.round(background.scale * 100)}
                min={100}
                max={200}
                suffix="%"
                onChange={(value) => patchBackground({ scale: value / 100 })}
              />
              <SelectField
                label={t("settings.backgroundFit")}
                value={background.fit}
                onChange={(fit) => patchBackground({ fit })}
                options={[
                  { value: "cover", label: t("settings.fit.cover") },
                  { value: "contain", label: t("settings.fit.contain") },
                  { value: "fill", label: t("settings.fit.fill") },
                ]}
              />
            </div>
            <div className="field__hint" style={{ marginTop: 10 }}>
              {background.path ?? t("settings.background")}
            </div>
          </Panel>

          <SectionHead>{t("settings.effects")}</SectionHead>
          <Panel>
            <Toggle
              title={t("settings.particles")}
              checked={effects.particles}
              onChange={(particles) => patchEffects({ particles })}
            />
            <Toggle
              title={t("settings.fog")}
              checked={effects.fog}
              onChange={(fog) => patchEffects({ fog })}
            />
            <Toggle
              title={t("settings.glow")}
              checked={effects.glow}
              onChange={(glow) => patchEffects({ glow })}
            />
            <Toggle
              title={t("settings.animations")}
              checked={effects.animations}
              onChange={(animations) => patchEffects({ animations })}
            />
            <Toggle
              title={t("settings.reducedEffects")}
              checked={settings.reducedEffects}
              onChange={(reducedEffects) => void saveSettings({ reducedEffects })}
            />
            <div className="form-grid" style={{ marginTop: 14 }}>
              <SliderRow
                title={t("settings.intensity")}
                value={Math.round(effects.intensity * 100)}
                min={0}
                max={100}
                suffix="%"
                onChange={(value) => patchEffects({ intensity: value / 100 })}
              />
            </div>
          </Panel>
        </>
      )}

      {section === "minecraft" && (
        <>
          <Panel title={t("settings.minecraft")}>
            <div className="form-grid">
              <TextField
                label={t("settings.minecraftDir")}
                value={draft.minecraftDir}
                onChange={(minecraftDir) => setDraft({ ...draft, minecraftDir })}
                placeholder="%APPDATA%\\.minecraft"
              />
              <div style={{ display: "flex", gap: 8, alignItems: "flex-end" }}>
                <Button
                  variant="ghost"
                  icon="folder"
                  onClick={() =>
                    void pickDirectory()
                      .then((path) => path && setDraft({ ...draft, minecraftDir: path }))
                      .catch((cause) => notify(errorMessage(cause), "error"))
                  }
                >
                  {t("common.browse")}
                </Button>
                <Button variant="ghost" icon="external" onClick={() => void api.openPath("minecraft")}>
                  {t("settings.openMinecraft")}
                </Button>
              </div>
            </div>

            <SectionHead>{t("status.ram")}</SectionHead>
            <div className="form-grid">
              <SliderRow
                title={t("settings.minRam")}
                value={settings.minRamMb}
                min={512}
                max={settings.maxRamMb}
                step={256}
                suffix="MB"
                onChange={(minRamMb) => void saveSettings({ minRamMb })}
              />
              <SliderRow
                title={t("settings.maxRam")}
                value={settings.maxRamMb}
                min={1024}
                max={maxCeiling}
                step={256}
                suffix="MB"
                hint={t("settings.recommended", {
                  value: formatMb(system?.recommendedMaxRamMb ?? 4096),
                })}
                onChange={(maxRamMb) => void saveSettings({ maxRamMb })}
              />
            </div>
            <div className="stat-row" style={{ marginTop: 8 }}>
              <span className="stat-row__key">{t("home.totalRam")}</span>
              <span className="stat-row__value">{formatMb(totalRam)}</span>
            </div>

            <SectionHead>JVM</SectionHead>
            <TextField
              label={t("settings.jvmArgs")}
              value={draft.jvmArgs}
              onChange={(jvmArgs) => setDraft({ ...draft, jvmArgs })}
            />
            <div style={{ marginTop: 10 }}>
              <TextField
                label={t("settings.extraArgs")}
                value={draft.extraArgs}
                onChange={(extraArgs) => setDraft({ ...draft, extraArgs })}
              />
            </div>
          </Panel>
        </>
      )}

      {section === "java" && (
        <Panel
          title={t("settings.javaDetected")}
          actions={
            <div style={{ display: "flex", gap: 8 }}>
              <Button size="sm" variant="ghost" icon="refresh" loading={javaBusy} onClick={() => void scanJava()}>
                {t("settings.javaRescan")}
              </Button>
              <Button
                size="sm"
                variant="primary"
                icon="download"
                onClick={() =>
                  void api
                    .installJava(requiredJava)
                    .then(() => scanJava())
                    .catch((cause) => notify(errorMessage(cause), "error"))
                }
              >
                {t("settings.javaInstall", { major: requiredJava })}
              </Button>
            </div>
          }
        >
          <div className="form-grid">
            <TextField
              label={t("settings.javaPath")}
              value={draft.javaPath}
              onChange={(javaPath) => setDraft({ ...draft, javaPath })}
              hint={t("settings.auto")}
            />
            <div style={{ display: "flex", gap: 8, alignItems: "flex-end" }}>
              <Button
                variant="ghost"
                icon="folder"
                onClick={() =>
                  void pickFiles([isDesktop ? "exe" : "jar"], false)
                    .then((files) => files[0] && setDraft({ ...draft, javaPath: files[0] }))
                    .catch((cause) => notify(errorMessage(cause), "error"))
                }
              >
                {t("common.browse")}
              </Button>
              <Button
                variant="ghost"
                onClick={() => void saveSettings({ javaPath: draft.javaPath.trim() || null })}
              >
                {t("common.save")}
              </Button>
            </div>
          </div>

          {activeProfile && (
            <div className="field__hint" style={{ marginTop: 10 }}>
              {t("settings.javaRequired", { major: requiredJava })} · {activeProfile.mcVersion}
            </div>
          )}

          <div className="list" style={{ marginTop: 14 }}>
            {javaList.length === 0 ? (
              <Empty title={t("settings.javaNone")} hint={t("settings.javaInstall", { major: requiredJava })} />
            ) : (
              javaList.map((entry) => (
                <div key={entry.path} className="row">
                  <div className="row__body">
                    <div className="row__title">
                      Java {entry.major}
                      <Chip tone="muted">{entry.vendor || t("common.unknown")}</Chip>
                      {entry.major >= requiredJava && <Chip tone="hot">ok</Chip>}
                    </div>
                    <div className="row__meta">{entry.path}</div>
                  </div>
                  <div className="row__actions">
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        setDraft({ ...draft, javaPath: entry.path });
                        void saveSettings({ javaPath: entry.path });
                      }}
                    >
                      {t("settings.javaUse")}
                    </Button>
                  </div>
                </div>
              ))
            )}
          </div>
        </Panel>
      )}

      {section === "downloads" && (
        <Panel title={t("settings.downloads")}>
          <div className="form-grid">
            <SliderRow
              title={t("settings.concurrentDownloads")}
              value={settings.concurrentDownloads}
              min={1}
              max={16}
              onChange={(concurrentDownloads) => void saveSettings({ concurrentDownloads })}
            />
            <SliderRow
              title={t("settings.retries")}
              value={settings.downloadRetries}
              min={0}
              max={10}
              onChange={(downloadRetries) => void saveSettings({ downloadRetries })}
            />
          </div>
          <div className="field__hint" style={{ marginTop: 10 }}>
            {t("settings.subtitle")}
          </div>
        </Panel>
      )}

      {section === "backup" && (
        <Panel title={t("settings.backup")}>
          <Toggle
            title={t("backups.enabled")}
            checked={settings.backups.enabled}
            onChange={(enabled) => void saveSettings({ backups: { ...settings.backups, enabled } })}
          />
          <Toggle
            title={t("backups.onLaunch")}
            checked={settings.backups.onLaunch}
            onChange={(onLaunch) => void saveSettings({ backups: { ...settings.backups, onLaunch } })}
          />
          <Toggle
            title={t("backups.includeSaves")}
            checked={settings.backups.includeSaves}
            onChange={(includeSaves) =>
              void saveSettings({ backups: { ...settings.backups, includeSaves } })
            }
          />
          <div className="form-grid" style={{ marginTop: 14 }}>
            <SliderRow
              title={t("settings.backupKeep")}
              value={settings.backups.keep}
              min={1}
              max={30}
              onChange={(keep) => void saveSettings({ backups: { ...settings.backups, keep } })}
            />
            <TextField
              label={t("settings.backupDir")}
              value={settings.backups.dir ?? ""}
              onChange={(dir) =>
                void saveSettings({ backups: { ...settings.backups, dir: dir.trim() || null } })
              }
              hint={t("settings.auto")}
            />
          </div>
        </Panel>
      )}

      {section === "advanced" && (
        <>
          <Panel title={t("settings.update")}>
            <div className="form-grid">
              <TextField
                label={t("settings.updateUrl")}
                value={draft.updaterManifestUrl}
                onChange={(updaterManifestUrl) => setDraft({ ...draft, updaterManifestUrl })}
                hint={t("settings.updateUrlHint")}
              />
              <div style={{ display: "flex", gap: 8, alignItems: "flex-end", flexWrap: "wrap" }}>
                <Button
                  variant="ghost"
                  icon="refresh"
                  loading={updateBusy}
                  onClick={() => {
                    setUpdateBusy(true);
                    void api
                      .checkUpdate()
                      .then(setUpdate)
                      .catch((cause) => notify(errorMessage(cause), "error"))
                      .finally(() => setUpdateBusy(false));
                  }}
                >
                  {t("settings.checkUpdate")}
                </Button>
                <Button
                  variant="primary"
                  icon="download"
                  disabled={!update?.updateAvailable}
                  onClick={() =>
                    void api
                      .installUpdate()
                      .then((path) => notify(path, "success"))
                      .catch((cause) => notify(errorMessage(cause), "error"))
                  }
                >
                  {t("settings.installUpdate")}
                </Button>
              </div>
            </div>
            {update && (
              <div className="field__hint" style={{ marginTop: 10 }}>
                {update.message}
                {update.latestVersion ? ` · ${update.latestVersion}` : ""}
              </div>
            )}
          </Panel>

          <SectionHead>{t("settings.about")}</SectionHead>
          <Panel>
            <div className="stat-row">
              <span className="stat-row__key">{t("common.version")}</span>
              <span className="stat-row__value">{system?.appVersion ?? "0.1.0"}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("settings.minecraftDir")}</span>
              <span className="stat-row__value">{draft.minecraftDir || "—"}</span>
            </div>
            <div className="stat-row">
              <span className="stat-row__key">{t("common.status")}</span>
              <span className="stat-row__value">
                {isDesktop ? "Tauri 2 · Rust" : t("app.previewMode")}
              </span>
            </div>
            <div style={{ display: "flex", gap: 8, marginTop: 14, flexWrap: "wrap" }}>
              <Button variant="ghost" icon="folder" onClick={() => void api.openPath("appData")}>
                {t("settings.openData")}
              </Button>
              <Button variant="ghost" icon="terminal" onClick={() => void api.openPath("logs")}>
                {t("logs.openFolder")}
              </Button>
              <Button
                variant="danger"
                icon="rotate"
                onClick={() => {
                  void askConfirm({
                    title: t("settings.reset"),
                    message: t("settings.resetConfirm"),
                    confirmLabel: t("settings.reset"),
                    danger: true,
                  }).then((ok) => {
                    if (!ok) return;
                    void api
                      .resetSettings()
                      .then(() => reload())
                      .then(() => notify(t("toast.saved"), "success"))
                      .catch((cause) => notify(errorMessage(cause), "error"));
                  });
                }}
              >
                {t("settings.reset")}
              </Button>
            </div>
          </Panel>
        </>
      )}
    </div>
  );
}
