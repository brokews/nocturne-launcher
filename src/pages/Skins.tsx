import { useEffect, useState } from "react";
import { Button } from "../components/Button";
import { SelectField } from "../components/Field";
import { Panel } from "../components/Panel";
import { SkinViewer } from "../components/SkinViewer";
import { errorMessage, formatDateTime } from "../lib/format";
import { api, pickFiles } from "../lib/ipc";
import { useStore } from "../state/store";
import type { SkinInfo } from "../lib/types";

export function SkinsPage() {
  const { t, accounts, activeAccount, notify, reloadAccounts } = useStore();
  const [accountId, setAccountId] = useState(activeAccount?.id ?? "");
  const [skin, setSkin] = useState<SkinInfo | null>(null);
  const [model, setModel] = useState("classic");
  const [busy, setBusy] = useState(false);

  const account =
    accounts.find((entry) => entry.id === accountId) ?? activeAccount ?? accounts[0] ?? null;

  useEffect(() => {
    if (account) setModel(account.skinModel === "slim" ? "slim" : "classic");
  }, [account?.id, account?.skinModel]);

  useEffect(() => {
    if (!account) {
      setSkin(null);
      return;
    }
    let cancelled = false;
    api
      .getSkin(account.id)
      .then((info) => {
        if (!cancelled) setSkin(info);
      })
      .catch(() => {
        if (!cancelled) setSkin(null);
      });
    return () => {
      cancelled = true;
    };
  }, [account?.id]);

  async function chooseSkin() {
    if (!account) return;
    try {
      const files = await pickFiles(["png"], false);
      if (files.length === 0) return;
      const info = await api.importSkin(account.id, files[0]);
      setSkin(info);
      notify(t("toast.skinImported"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function apply(official: boolean) {
    if (!account) return;
    if (official && account.kind !== "microsoft") {
      notify(t("skins.offlineNote"), "error");
      return;
    }
    setBusy(true);
    try {
      const info = await api.applySkin(account.id, model);
      setSkin(info);
      notify(official ? t("skins.uploaded") : t("common.saved"), "success");
      await reloadAccounts();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  }

  async function syncOfficial() {
    if (!account) return;
    setBusy(true);
    try {
      const info = await api.syncOfficialSkin(account.id);
      setSkin(info);
      notify(t("common.done"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{t("nav.skins")}</div>
          <h1 className="page__title">{t("skins.title")}</h1>
          <div className="page__subtitle">{t("skins.subtitle")}</div>
        </div>
      </div>

      <div className="grid-2">
        <div className="skin-stage">
          <SkinViewer skinPath={skin?.path ?? null} model={model} height={420} />
          {!skin && (
            <div
              style={{
                position: "absolute",
                bottom: 14,
                left: 0,
                right: 0,
                textAlign: "center",
                fontSize: 11.5,
                color: "var(--silver-500)",
              }}
            >
              {t("skins.noSkin")}
            </div>
          )}
        </div>

        <div className="stack">
          <Panel title={account ? account.name : t("accounts.title")}>
            <div className="form-grid">
              <SelectField
                label={t("nav.accounts")}
                value={account?.id ?? ""}
                onChange={setAccountId}
                options={accounts.map((entry) => ({
                  value: entry.id,
                  label: `${entry.name} · ${entry.kind === "microsoft" ? t("accounts.microsoft") : entry.kind === "elyby" ? t("accounts.elyby") : t("accounts.offline")}`,
                }))}
              />
              <SelectField
                label={t("skins.model")}
                value={model}
                onChange={setModel}
                options={[
                  { value: "classic", label: t("skins.classic") },
                  { value: "slim", label: t("skins.slim") },
                ]}
              />
            </div>

            <div className="field__hint" style={{ margin: "10px 0 12px" }}>
              {t("skins.hint")}
            </div>

            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <Button icon="upload" onClick={() => void chooseSkin()}>
                {t("skins.upload")}
              </Button>
              <Button
                variant="primary"
                icon="check"
                loading={busy}
                onClick={() => void apply(account?.kind === "microsoft")}
              >
                {account?.kind === "microsoft" ? t("skins.applyOfficial") : t("skins.apply")}
              </Button>
              {account?.kind === "microsoft" && (
                <Button variant="ghost" icon="download" loading={busy} onClick={() => void syncOfficial()}>
                  {t("skins.sync")}
                </Button>
              )}
            </div>

            {account?.kind === "elyby" && (
              <div className="field__hint" style={{ marginTop: 12 }}>
                {t("skins.elybyNote")}
              </div>
            )}
            {account?.kind === "offline" && (
              <div className="field__hint" style={{ marginTop: 12 }}>
                {t("skins.offlineNote")}
              </div>
            )}

            {skin && (
              <div style={{ marginTop: 14, fontSize: 11.5, color: "var(--silver-500)" }}>
                {skin.width}×{skin.height} · {skin.model} · {formatDateTime(skin.updatedAt)}
              </div>
            )}
          </Panel>

          <Panel title={t("skins.fileHint")} className="panel--flat">
            <div className="field__hint">{t("skins.offlineNote")}</div>
          </Panel>
        </div>
      </div>
    </div>
  );
}
