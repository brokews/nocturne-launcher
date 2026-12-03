import { useCallback, useEffect, useState } from "react";
import { Button, IconButton } from "../components/Button";
import { SliderRow, Toggle } from "../components/Field";
import { Chip, Empty, Panel } from "../components/Panel";
import { errorMessage, formatBytes, formatDateTime } from "../lib/format";
import { api } from "../lib/ipc";
import { useStore } from "../state/store";
import type { BackupEntry } from "../lib/types";

export function BackupsPage() {
  const { t, activeProfile, settings, notify, askConfirm, saveSettings } = useStore();
  const [entries, setEntries] = useState<BackupEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);

  const reload = useCallback(async () => {
    try {
      setEntries(await api.listBackups());
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    void reload();
  }, [reload]);

  async function create() {
    if (!activeProfile) return;
    setBusy(true);
    try {
      await api.createBackup(activeProfile.id);
      notify(t("backups.created"), "success");
      await reload();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  }

  async function restore(entry: BackupEntry) {
    if (!activeProfile) return;
    const ok = await askConfirm({
      title: t("backups.restore"),
      message: t("backups.restoreConfirm"),
      confirmLabel: t("backups.restore"),
    });
    if (!ok) return;
    // Choosing cancel keeps every file that is already in the folder and
    // restores only what is missing.
    const overwrite = await askConfirm({
      title: t("backups.overwriteTitle"),
      message: t("backups.overwriteMessage"),
      confirmLabel: t("backups.overwrite"),
    });
    setBusy(true);
    try {
      const count = await api.restoreBackup(entry.fileName, activeProfile.id, overwrite);
      notify(t("backups.restored", { count }), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  }

  async function remove(entry: BackupEntry) {
    const ok = await askConfirm({
      title: t("common.delete"),
      message: entry.fileName,
      confirmLabel: t("common.delete"),
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteBackup(entry.fileName);
      await reload();
      notify(t("toast.deleted"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  const total = entries.reduce((sum, entry) => sum + entry.size, 0);

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{t("nav.backups")}</div>
          <h1 className="page__title">{t("backups.title")}</h1>
          <div className="page__subtitle">{t("backups.subtitle")}</div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <Button variant="ghost" icon="folder" onClick={() => void api.openPath("backups")}>
            {t("common.open")}
          </Button>
          <Button
            variant="primary"
            icon="save"
            loading={busy}
            disabled={!activeProfile}
            onClick={() => void create()}
          >
            {t("backups.create")}
          </Button>
        </div>
      </div>

      <div className="grid-2" style={{ marginBottom: 18 }}>
        <Panel title={t("backups.enabled")}>
          <Toggle
            title={t("backups.enabled")}
            description={t("backups.subtitle")}
            checked={settings?.backups.enabled ?? false}
            onChange={(enabled) =>
              settings &&
              void saveSettings({ backups: { ...settings.backups, enabled } })
            }
          />
          <Toggle
            title={t("backups.onLaunch")}
            checked={settings?.backups.onLaunch ?? false}
            onChange={(onLaunch) =>
              settings && void saveSettings({ backups: { ...settings.backups, onLaunch } })
            }
          />
          <Toggle
            title={t("backups.includeSaves")}
            checked={settings?.backups.includeSaves ?? true}
            onChange={(includeSaves) =>
              settings && void saveSettings({ backups: { ...settings.backups, includeSaves } })
            }
          />
          <div style={{ marginTop: 14 }}>
            <SliderRow
              title={t("backups.keep")}
              value={settings?.backups.keep ?? 5}
              min={1}
              max={30}
              onChange={(keep) =>
                settings && void saveSettings({ backups: { ...settings.backups, keep } })
              }
            />
          </div>
        </Panel>

        <Panel title={t("backups.location")}>
          <div className="stat-row">
            <span className="stat-row__key">{t("backups.total")}</span>
            <span className="stat-row__value">{formatBytes(total)}</span>
          </div>
          <div className="stat-row">
            <span className="stat-row__key">{t("common.status")}</span>
            <span className="stat-row__value">
              {settings?.backups.enabled ? t("common.enabled") : t("common.disabled")}
            </span>
          </div>
          <div className="field__hint" style={{ marginTop: 10 }}>
            {settings?.backups.dir ?? "—"}
          </div>
          <div style={{ marginTop: 10 }}>
            <Button
              size="sm"
              variant="ghost"
              icon="folder"
              onClick={() => void api.openPath("backups")}
            >
              {t("library.openFolder")}
            </Button>
          </div>
        </Panel>
      </div>

      {loading ? (
        <Empty title={t("common.loading")} />
      ) : entries.length === 0 ? (
        <Empty title={t("backups.empty")} hint={t("backups.subtitle")} />
      ) : (
        <div className="list">
          {entries.map((entry) => (
            <div key={entry.fileName} className="row">
              <div className="row__body">
                <div className="row__title">
                  {entry.fileName}
                  <Chip tone="muted">{formatBytes(entry.size)}</Chip>
                </div>
                <div className="row__meta">
                  {entry.profileName} · {formatDateTime(entry.createdAt)}
                </div>
              </div>
              <div className="row__actions">
                <Button size="sm" variant="ghost" icon="rotate" onClick={() => void restore(entry)}>
                  {t("backups.restore")}
                </Button>
                <IconButton
                  name="trash"
                  label={t("common.delete")}
                  onClick={() => void remove(entry)}
                />
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
