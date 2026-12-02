import { useState } from "react";
import { Button } from "./Button";
import { TextField } from "./Field";
import { Modal } from "./Modal";
import { errorMessage } from "../lib/format";
import { api } from "../lib/ipc";
import { useStore } from "../state/store";

export function ElybyLoginButton() {
  const { t, notify, reloadAccounts } = useStore();
  const [open, setOpen] = useState(false);
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [totp, setTotp] = useState("");
  const [busy, setBusy] = useState(false);

  function close() {
    if (busy) return;
    setOpen(false);
    setPassword("");
    setTotp("");
  }

  async function signIn() {
    if (!username.trim() || !password) return;
    setBusy(true);
    const request = api.addElybyAccount(username.trim(), password, totp.trim());
    setPassword("");
    setTotp("");
    try {
      await request;
      await reloadAccounts();
      setOpen(false);
      setUsername("");
      notify(t("toast.accountAdded"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <Button variant="primary" icon="shield" onClick={() => setOpen(true)}>
        {t("accounts.addElyby")}
      </Button>
      {open && (
        <Modal
          title={t("accounts.addElyby")}
          onClose={close}
          footer={
            <>
              <Button variant="ghost" disabled={busy} onClick={close}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                icon="shield"
                loading={busy}
                disabled={!username.trim() || !password || busy}
                onClick={() => void signIn()}
              >
                {t("accounts.addElyby")}
              </Button>
            </>
          }
        >
          <TextField
            label={t("accounts.elybyUsername")}
            value={username}
            onChange={setUsername}
            placeholder="name@example.com"
            disabled={busy}
          />
          <TextField
            label={t("accounts.elybyPassword")}
            value={password}
            onChange={setPassword}
            type="password"
            disabled={busy}
          />
          <TextField
            label={t("accounts.elybyTotp")}
            value={totp}
            onChange={setTotp}
            hint={t("accounts.elybyTotpHint")}
            disabled={busy}
          />
          <div className="field__hint">{t("accounts.elybyNote")}</div>
        </Modal>
      )}
    </>
  );
}
