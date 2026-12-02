import { useEffect, useRef, useState } from "react";
import { Button } from "../components/Button";
import { ElybyLoginButton } from "../components/ElybyLogin";
import { TextField } from "../components/Field";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Chip, Empty, Panel } from "../components/Panel";
import { errorMessage } from "../lib/format";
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
  const [selectedAccountId, setSelectedAccountId] = useState<string | null>(activeAccountId);
  const flow = useRef(0);
  const observedActiveAccountId = useRef(activeAccountId);
  const selectedAccount = accounts.find((account) => account.id === selectedAccountId) ?? accounts[0] ?? null;

  useEffect(() => {
    setClientId(settings?.msClientId ?? "");
  }, [settings?.msClientId]);

  useEffect(() => {
    if (activeAccountId !== observedActiveAccountId.current) {
      observedActiveAccountId.current = activeAccountId;
      if (activeAccountId && accounts.some((account) => account.id === activeAccountId)) {
        setSelectedAccountId(activeAccountId);
      }
    }
    setSelectedAccountId((current) =>
      accounts.some((account) => account.id === current) ? current : accounts[0]?.id ?? null,
    );
  }, [accounts, activeAccountId]);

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
        <div className="account-manager">
          <div className="account-manager__list">
            <div className="account-manager__list-head">
              <span>{t("accounts.title")}</span>
              <Chip>{accounts.length}</Chip>
            </div>
            {accounts.map((account) => (
              <button
                key={account.id}
                type="button"
                aria-pressed={account.id === selectedAccount?.id}
                className={`account-choice${account.id === selectedAccount?.id ? " is-selected" : ""}`}
                onClick={() => setSelectedAccountId(account.id)}
              >
                <span className="avatar account-choice__avatar">
                  <span
                    className="avatar__initial"
                    style={account.avatar?.startsWith("#") ? { background: account.avatar } : undefined}
                  >
                    {account.name.slice(0, 1).toUpperCase()}
                  </span>
                </span>
                <span className="account-choice__text">
                  <strong>{account.name}</strong>
                  <small>
                    {account.kind === "microsoft"
                      ? t("accounts.microsoft")
                      : account.kind === "elyby"
                        ? t("accounts.elyby")
                        : t("accounts.offline")}
                  </small>
                </span>
                {account.id === activeAccountId && <span className="account-choice__active">●</span>}
              </button>
            ))}
          </div>

          <div className="account-manager__detail">
            {selectedAccount && (
              <>
                <div className="account-detail__identity">
                  <span className="avatar account-detail__avatar">
                    <span
                      className="avatar__initial"
                      style={selectedAccount.avatar?.startsWith("#") ? { background: selectedAccount.avatar } : undefined}
                    >
                      {selectedAccount.name.slice(0, 1).toUpperCase()}
                    </span>
                  </span>
                  <div className="account-detail__name">
                    <h2>{selectedAccount.name}</h2>
                    <Chip tone={selectedAccount.kind === "offline" ? "muted" : "hot"}>
                      {selectedAccount.kind === "microsoft"
                        ? t("accounts.microsoft")
                        : selectedAccount.kind === "elyby"
                          ? t("accounts.elyby")
                          : t("accounts.offline")}
                    </Chip>
                    {selectedAccount.id === activeAccountId && <Chip>{t("accounts.select")}</Chip>}
                  </div>
                </div>

                <div className="account-detail__facts">
                  <div>
                    <span>UUID</span>
                    <code>{selectedAccount.uuid}</code>
                  </div>
                  <div>
                    <span>{t("common.status")}</span>
                    <strong>
                      {selectedAccount.kind === "elyby"
                        ? t("accounts.elybySignedIn")
                        : selectedAccount.kind === "microsoft"
                          ? selectedAccount.signedIn
                            ? t("accounts.ownsMc")
                            : t("accounts.noOwnership")
                          : t("accounts.offline")}
                    </strong>
                  </div>
                  {selectedAccount.kind === "microsoft" && selectedAccount.ownsMinecraft === false && (
                    <div className="account-detail__warning">{t("accounts.noOwnership")}</div>
                  )}
                </div>

                <div className="account-detail__actions">
                  {selectedAccount.id !== activeAccountId && (
                    <Button size="sm" variant="primary" icon="check" onClick={() => void setActiveAccount(selectedAccount.id)}>
                      {t("accounts.select")}
                    </Button>
                  )}
                  {(selectedAccount.kind === "microsoft" || selectedAccount.kind === "elyby") && (
                    <Button size="sm" variant="ghost" icon="refresh" onClick={() => void refresh(selectedAccount.id)}>
                      {t("accounts.refresh")}
                    </Button>
                  )}
                  <Button size="sm" variant="danger" icon="trash" onClick={() => void remove(selectedAccount.id, selectedAccount.name)}>
                    {t("accounts.remove")}
                  </Button>
                </div>
              </>
            )}
          </div>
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
