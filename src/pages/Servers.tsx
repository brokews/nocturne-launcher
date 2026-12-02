import { useEffect, useState } from "react";
import { Button, IconButton } from "../components/Button";
import { Chip, Panel } from "../components/Panel";
import { errorMessage } from "../lib/format";
import { api } from "../lib/ipc";
import { useStore } from "../state/store";

interface ServerEntry {
  id: string;
  name: string;
  address: string;
  builtIn: boolean;
}

const STORAGE_KEY = "nocturne.servers.v1";
const DEFAULT_SERVERS: ServerEntry[] = [
  { id: "hypixel", name: "Hypixel", address: "mc.hypixel.net", builtIn: true },
  { id: "funtime", name: "FunTime", address: "play.funtime.su", builtIn: true },
  { id: "cubecraft", name: "CubeCraft", address: "play.cubecraft.net", builtIn: true },
];

function loadServers(): ServerEntry[] {
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    if (!stored) return DEFAULT_SERVERS;
    const parsed: unknown = JSON.parse(stored);
    if (!Array.isArray(parsed)) return DEFAULT_SERVERS;
    const entries = parsed.filter(
      (entry): entry is ServerEntry =>
        Boolean(entry) &&
        typeof entry.id === "string" &&
        typeof entry.name === "string" &&
        typeof entry.address === "string" &&
        typeof entry.builtIn === "boolean",
    );
    return entries.length > 0 ? entries : DEFAULT_SERVERS;
  } catch {
    return DEFAULT_SERVERS;
  }
}

function isValidAddress(value: string): boolean {
  const parts = value.split(":");
  if (parts.length > 2) return false;
  const host = parts[0];
  if (!host || host.length > 253) return false;
  const validHost = host.split(".").every(
    (label) =>
      label.length > 0 &&
      label.length <= 63 &&
      /^[a-z\d-]+$/i.test(label) &&
      /^[a-z\d]/i.test(label) &&
      /[a-z\d]$/i.test(label),
  );
  if (!validHost) return false;
  if (parts.length === 1) return true;
  return /^\d{1,5}$/.test(parts[1]) && Number(parts[1]) > 0 && Number(parts[1]) <= 65535;
}

export function ServersPage() {
  const { t, activeProfile, game, notify } = useStore();
  const [servers, setServers] = useState<ServerEntry[]>(loadServers);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [formError, setFormError] = useState<string | null>(null);
  const [connecting, setConnecting] = useState<string | null>(null);

  useEffect(() => {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(servers));
    } catch {
      // Keep the list usable for this session if browser storage is unavailable.
    }
  }, [servers]);

  function addServer() {
    const trimmedName = name.trim();
    const trimmedAddress = address.trim();
    if (!trimmedName) {
      setFormError(t("servers.nameRequired"));
      return;
    }
    if (!isValidAddress(trimmedAddress)) {
      setFormError(t("servers.invalidAddress"));
      return;
    }
    if (servers.some((server) => server.address.toLowerCase() === trimmedAddress.toLowerCase())) {
      setFormError(t("servers.duplicateAddress"));
      return;
    }
    setServers((current) => [
      ...current,
      {
        id: `custom-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
        name: trimmedName,
        address: trimmedAddress,
        builtIn: false,
      },
    ]);
    setName("");
    setAddress("");
    setFormError(null);
  }

  async function copyAddress(server: ServerEntry) {
    try {
      await navigator.clipboard.writeText(server.address);
      notify(t("servers.copied"), "success");
    } catch {
      notify(t("servers.copyFailed"), "error");
    }
  }

  async function connect(server: ServerEntry) {
    if (!activeProfile) {
      notify(t("servers.noProfile"), "error");
      return;
    }
    if (game.running) {
      notify(t("servers.gameAlreadyRunning"), "error");
      return;
    }
    setConnecting(server.id);
    try {
      await api.launchGame(activeProfile.id, server.address);
      notify(t("servers.launching", { name: server.name }), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setConnecting(null);
    }
  }

  return (
    <div className="page servers-page">
      <div className="page__head">
        <div>
          <div className="eyebrow">NOCTURNE</div>
          <h1 className="page__title">{t("servers.title")}</h1>
          <div className="page__subtitle">{t("servers.subtitle")}</div>
        </div>
        {activeProfile && (
          <Chip>
            {activeProfile.name} · {activeProfile.mcVersion}
          </Chip>
        )}
      </div>

      <Panel title={t("servers.addTitle")}>
        <div className="server-form">
          <label className="field">
            <span className="field__label">{t("servers.name")}</span>
            <input
              className="input"
              value={name}
              maxLength={48}
              onChange={(event) => setName(event.target.value)}
              placeholder={t("servers.namePlaceholder")}
            />
          </label>
          <label className="field">
            <span className="field__label">{t("servers.address")}</span>
            <input
              className="input"
              value={address}
              maxLength={260}
              onChange={(event) => setAddress(event.target.value)}
              placeholder="play.example.net:25565"
            />
          </label>
          <Button variant="primary" icon="plus" onClick={addServer}>
            {t("servers.add")}
          </Button>
        </div>
        {formError ? (
          <div className="field__hint server-form__error" role="alert">
            {formError}
          </div>
        ) : (
          <div className="field__hint server-form__hint">{t("servers.hint")}</div>
        )}
      </Panel>

      <div className="server-list">
        {servers.map((server) => (
          <article key={server.id} className="server-card">
            <div className="server-card__details">
              <div className="server-card__name">
                <strong>{server.name}</strong>
                {server.builtIn && <Chip tone="muted">{t("servers.popular")}</Chip>}
              </div>
              <code className="server-card__address">{server.address}</code>
            </div>
            <div className="server-card__actions">
              <Button
                size="sm"
                variant="primary"
                icon="play"
                loading={connecting === server.id}
                disabled={
                  !activeProfile ||
                  game.running ||
                  (connecting !== null && connecting !== server.id)
                }
                onClick={() => void connect(server)}
              >
                {t("servers.connect")}
              </Button>
              <IconButton
                name="copy"
                label={t("servers.copy")}
                onClick={() => void copyAddress(server)}
              />
              {!server.builtIn && (
                <IconButton
                  name="trash"
                  label={t("servers.remove")}
                  onClick={() =>
                    setServers((current) => current.filter((item) => item.id !== server.id))
                  }
                />
              )}
            </div>
          </article>
        ))}
      </div>
    </div>
  );
}
