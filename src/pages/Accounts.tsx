import { useEffect, useRef, useState } from "react";
import { Button, IconButton } from "../components/Button";
import { ElybyLoginButton } from "../components/ElybyLogin";
import { TextField } from "../components/Field";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Chip, Empty, Panel } from "../components/Panel";
import { errorMessage, shortenUuid } from "../lib/format";
import { api, isDesktop } from "../lib/ipc";
import { useStore } from "../state/store";
import type { DeviceCode } from "../lib/types";

export function AccountsPage() {
  const {
    t,
    accounts,
    activeAccountId,
    settings,
    notify,
    reloadAccounts,
    setActiveAccount,
    askConfirm,
    saveSettings,
  } = useStore();

  const [offlineName, setOfflineName] = useState("");
  const [offlineOpen, setOfflineOpen] = useState(false);
  const [device, setDevice] = useState<DeviceCode | null>(null);
  const [waiting, setWaiting] = useState(false);
  const [clientId, setClientId] = useState(settings?.msClientId ?? "");
  const flow = useRef(0);

  useEffect(() => {
    setClientId(settings?.msClientId ?? "");
  }, [settings?.msClientId]);

  async function addOffline() {
    try {
      await api.addOfflineAccount(offlineName.trim());
      setOfflineOpen(false);
      setOfflineName("");
      await reloadAccounts();
      notify(t("toast.accountAdded"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function startMicrosoft() {
    try {
      const code = await api.beginMicrosoftLogin();
      flow.current += 1;
      const current = flow.current;
      setDevice(code);
      setWaiting(true);
      const account = await api.completeMicrosoftLogin(
        code.deviceCode,
        code.interval,
        code.expiresIn,
      );
      if (flow.current !== current) return;
      setDevice(null);
      setWaiting(false);
      await reloadAccounts();
      notify(t("toast.accountAdded"), "success");
      await setActiveAccount(account.id);
    } catch (cause) {
      if (flow.current === 0) return;
      setWaiting(false);
      setDevice(null);
      notify(errorMessage(cause), "error");
    }
  }

  async function remove(id: string, name: string) {
    const ok = await askConfirm({
      title: t("accounts.remove"),
      message: t("accounts.removeConfirm", { name }),
      confirmLabel: t("common.remove"),
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteAccount(id);
      await reloadAccounts();
      notify(t("toast.deleted"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function refresh(id: string) {
    try {
      await api.refreshAccount(id);
      await reloadAccounts();
      notify(t("common.done"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{t("nav.accounts")}</div>
          <h1 className="page__title">{t("accounts.title")}</h1>
          <div className="page__subtitle">{t("accounts.subtitle")}</div>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <Button variant="ghost" icon="user" onClick={() => setOfflineOpen(true)}>
            {t("accounts.addOffline")}
          </Button>
          <ElybyLoginButton />
          <Button variant="primary" icon="shield" onClick={() => void startMicrosoft()}>
            {t("accounts.addMicrosoft")}
          </Button>
        </div>
      </div>

      {!settings?.msClientId && (
        <Panel className="panel--flat" style={{ marginBottom: 16 }}>
          <div className="panel__head" style={{ marginBottom: 8 }}>
            <span className="panel__title">{t("accounts.notConfigured")}</span>
          </div>
          <div className="field__hint" style={{ marginBottom: 10 }}>
            {t("accounts.notConfiguredHint")}
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "flex-end", flexWrap: "wrap" }}>
            <TextField
              label={t("settings.msClientId")}
              value={clientId}
              onChange={setClientId}
              placeholder="00000000-0000-0000-0000-000000000000"
              style={{ minWidth: 320 }}
            />
            <Button
              icon="save"
              onClick={() => void saveSettings({ msClientId: clientId.trim() || null })}
            >
              {t("common.save")}
            </Button>
            <Button
              variant="ghost"
              icon="external"
              onClick={() =>
                void api
                  .openExternal("https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade")
                  .catch((cause) => notify(errorMessage(cause), "error"))
              }
            >
              Azure
            </Button>
          </div>
        </Panel>
      )}

      {accounts.length === 0 ? (
        <Empty title={t("accounts.title")} hint={t("accounts.subtitle")} />
      ) : (
        <div className="list">
          {accounts.map((account) => (
            <div
              key={account.id}
              className={`row${account.id === activeAccountId ? " row--active" : ""}`}
            >
              <div className="avatar" style={{ width: 38, height: 38 }}>
                {account.avatar && account.avatar.startsWith("#") ? (
                  <span className="avatar__initial" style={{ background: account.avatar }}>
                    {account.name.slice(0, 1).toUpperCase()}
                  </span>
                ) : (
                  <span className="avatar__initial">{account.name.slice(0, 1).toUpperCase()}</span>
                )}
              </div>
              <div className="row__body">
                <div className="row__title">
                  {account.name}
                  <Chip tone={account.kind === "offline" ? "muted" : "hot"}>
                    {account.kind === "microsoft"
                      ? t("accounts.microsoft")
                      : account.kind === "elyby"
                        ? t("accounts.elyby")
                        : t("accounts.offline")}
                  </Chip>
                  {account.id === activeAccountId && <Chip>{t("accounts.select")}</Chip>}
                  {account.kind === "microsoft" && account.ownsMinecraft === false && (
                    <Chip tone="muted">{t("accounts.noOwnership")}</Chip>
                  )}
                </div>
                <div className="row__meta">
                  {shortenUuid(account.uuid)} · {account.kind === "elyby"
                    ? t("accounts.elybySignedIn")
                    : account.signedIn
                      ? t("accounts.ownsMc")
                      : "—"}
                </div>
              </div>
              <div className="row__actions">
                {(account.kind === "microsoft" || account.kind === "elyby") && (
                  <Button size="sm" variant="ghost" icon="refresh" onClick={() => void refresh(account.id)}>
                    {t("accounts.refresh")}
                  </Button>
                )}
                {account.id !== activeAccountId && (
                  <Button size="sm" variant="ghost" onClick={() => void setActiveAccount(account.id)}>
                    {t("accounts.select")}
                  </Button>
                )}
                <IconButton
                  name="trash"
                  label={t("accounts.remove")}
                  onClick={() => void remove(account.id, account.name)}
                />
              </div>
            </div>
          ))}
        </div>
      )}

      {offlineOpen && (
        <Modal
          title={t("accounts.addOffline")}
          onClose={() => setOfflineOpen(false)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setOfflineOpen(false)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                icon="plus"
                disabled={offlineName.trim().length < 3}
                onClick={() => void addOffline()}
              >
                {t("common.add")}
              </Button>
            </>
          }
        >
          <TextField
            label={t("accounts.offlineName")}
            value={offlineName}
            onChange={setOfflineName}
            hint={t("accounts.offlineHint")}
          />
          <div className="field__hint">{t("accounts.subtitle")}</div>
        </Modal>
      )}

      {device && (
        <Modal
          title={t("accounts.addMicrosoft")}
          onClose={() => {
            flow.current = 0;
            setDevice(null);
            setWaiting(false);
          }}
          footer={
            <Button
              variant="ghost"
              onClick={() => {
                flow.current = 0;
                setDevice(null);
                setWaiting(false);
              }}
            >
              {t("common.close")}
            </Button>
          }
        >
          <div className="field__hint">{t("accounts.deviceStep1")}</div>
          <div
            style={{
              fontFamily: "var(--font-mono)",
              fontSize: 30,
              letterSpacing: "0.22em",
              textAlign: "center",
              padding: "14px 0",
              color: "var(--silver-50)",
              textShadow: "0 0 22px rgba(201,69,95,0.5)",
            }}
          >
            {device.userCode}
          </div>
          <Button
            variant="primary"
            icon="external"
            onClick={() =>
              void api
                .openExternal(device.verificationUri)
                .catch((cause) => notify(errorMessage(cause), "error"))
            }
          >
            {device.verificationUri.replace("https://", "")}
          </Button>
          <div className="field__hint">{device.message}</div>
          {waiting && (
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <span className="btn__spinner" />
              {t("accounts.deviceWaiting")}
            </div>
          )}
          {!isDesktop && <div className="field__hint">{t("app.previewHint")}</div>}
        </Modal>
      )}

      <Panel className="panel--flat" style={{ marginTop: 18 }} title={t("accounts.subtitle")}>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <Icon name="shield" size={15} />
          <span className="field__hint" style={{ margin: 0 }}>
            {t("skins.offlineNote")}
          </span>
        </div>
      </Panel>
    </div>
  );
}
