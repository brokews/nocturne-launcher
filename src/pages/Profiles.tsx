import { useEffect, useMemo, useState } from "react";
import { Button, IconButton } from "../components/Button";
import { SelectField, TextField, Toggle } from "../components/Field";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Chip, Empty } from "../components/Panel";
import { errorMessage, formatDate } from "../lib/format";
import { api } from "../lib/ipc";
import { useStore } from "../state/store";
import type { LoaderVersion, Profile } from "../lib/types";

const LOADERS = [
  { value: "vanilla", label: "Vanilla" },
  { value: "fabric", label: "Fabric" },
  { value: "quilt", label: "Quilt" },
  { value: "forge", label: "Forge" },
  { value: "neoforge", label: "NeoForge" },
];

const ICONS: { value: string; label: string }[] = [
  { value: "moon", label: "Moon" },
  { value: "skull", label: "Skull" },
  { value: "crown", label: "Crown" },
  { value: "rune", label: "Rune" },
];

function emptyDraft(): Profile {
  return {
    id: "",
    name: "New profile",
    icon: "moon",
    background: null,
    mcVersion: "",
    loader: "vanilla",
    loaderVersion: null,
    installedVersion: null,
    isolated: true,
    javaPath: null,
    minRamMb: 0,
    maxRamMb: 0,
    jvmArgs: "",
    extraArgs: "",
    accountId: null,
    createdAt: "",
    lastPlayed: null,
  };
}

export function ProfilesPage() {
  const {
    t,
    profiles,
    activeProfileId,
    manifest,
    accounts,
    notify,
    reloadProfiles,
    setActiveProfile,
    askConfirm,
    reloadManifest,
  } = useStore();

  const [draft, setDraft] = useState<Profile | null>(null);
  const [loaderList, setLoaderList] = useState<LoaderVersion[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void reloadManifest();
  }, [reloadManifest]);

  const releases = useMemo(
    () => (manifest?.versions ?? []).filter((version) => version.type === "release").slice(0, 120),
    [manifest],
  );

  useEffect(() => {
    if (!draft || draft.loader === "vanilla" || !draft.mcVersion) {
      setLoaderList([]);
      return;
    }
    let cancelled = false;
    api
      .loaderVersions(draft.loader, draft.mcVersion)
      .then((list) => {
        if (!cancelled) setLoaderList(list);
      })
      .catch(() => {
        if (!cancelled) setLoaderList([]);
      });
    return () => {
      cancelled = true;
    };
  }, [draft?.loader, draft?.mcVersion, draft]);

  async function save() {
    if (!draft) return;
    setBusy(true);
    try {
      if (draft.id) {
        await api.updateProfile(draft);
      } else {
        await api.createProfile({
          name: draft.name,
          mcVersion: draft.mcVersion,
          loader: draft.loader,
          loaderVersion: draft.loader === "vanilla" ? null : draft.loaderVersion,
          icon: draft.icon,
          isolated: draft.isolated,
        });
        notify(t("toast.profileCreated"), "success");
      }
      await reloadProfiles();
      setDraft(null);
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  }

  async function clone(id: string) {
    try {
      await api.cloneProfile(id);
      await reloadProfiles();
      notify(t("toast.profileCreated"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function remove(profile: Profile) {
    const ok = await askConfirm({
      title: t("profiles.deleteProfile"),
      message: t("profiles.deleteConfirm", { name: profile.name }),
      confirmLabel: t("common.delete"),
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteProfile(profile.id, profile.isolated);
      await reloadProfiles();
      notify(t("toast.profileDeleted"), "success");
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{t("nav.profiles")}</div>
          <h1 className="page__title">{t("profiles.title")}</h1>
          <div className="page__subtitle">{t("profiles.subtitle")}</div>
        </div>
        <Button
          variant="primary"
          icon="plus"
          onClick={() => {
            const draftProfile = emptyDraft();
            draftProfile.mcVersion = releases[0]?.id ?? manifest?.latest.release ?? "";
            setDraft(draftProfile);
          }}
        >
          {t("profiles.new")}
        </Button>
      </div>

      {profiles.length === 0 ? (
        <Empty title={t("home.noProfile")} hint={t("profiles.subtitle")} />
      ) : (
        <div className="list">
          {profiles.map((profile) => (
            <div
              key={profile.id}
              className={`row${profile.id === activeProfileId ? " row--active" : ""}`}
            >
              <div className="avatar" style={{ width: 38, height: 38 }}>
                <Icon name={profile.isolated ? "moon" : "layers"} size={16} />
              </div>
              <div className="row__body">
                <div className="row__title">
                  {profile.name}
                  <Chip tone={profile.loader === "vanilla" ? "muted" : "hot"}>{profile.loader}</Chip>
                  {profile.id === activeProfileId && <Chip>{t("profiles.setActive")}</Chip>}
                </div>
                <div className="row__meta">
                  {profile.mcVersion}
                  {profile.loaderVersion ? ` · ${profile.loaderVersion}` : ""} ·{" "}
                  {profile.installedVersion ?? t("common.notInstalled")} ·{" "}
                  {profile.lastPlayed
                    ? `${t("home.lastPlayed")}: ${formatDate(profile.lastPlayed)}`
                    : t("home.neverPlayed")}
                </div>
              </div>
              <div className="row__actions">
                {profile.id !== activeProfileId && (
                  <Button size="sm" variant="ghost" onClick={() => void setActiveProfile(profile.id)}>
                    {t("profiles.setActive")}
                  </Button>
                )}
                <IconButton name="pencil" label={t("profiles.edit")} onClick={() => setDraft(profile)} />
                <IconButton name="copy" label={t("profiles.duplicate")} onClick={() => void clone(profile.id)} />
                <IconButton
                  name="trash"
                  label={t("common.delete")}
                  onClick={() => void remove(profile)}
                />
              </div>
            </div>
          ))}
        </div>
      )}

      {draft && (
        <Modal
          title={draft.id ? t("profiles.edit") : t("profiles.new")}
          onClose={() => setDraft(null)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setDraft(null)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                icon="save"
                loading={busy}
                disabled={!draft.name.trim() || !draft.mcVersion}
                onClick={() => void save()}
              >
                {t("common.save")}
              </Button>
            </>
          }
        >
          <div className="form-grid">
            <TextField
              label={t("profiles.name")}
              value={draft.name}
              onChange={(name) => setDraft({ ...draft, name })}
            />
            <SelectField
              label={t("profiles.icon")}
              value={draft.icon}
              onChange={(icon) => setDraft({ ...draft, icon })}
              options={ICONS}
            />
            <SelectField
              label={t("profiles.mcVersion")}
              value={draft.mcVersion}
              onChange={(mcVersion) => setDraft({ ...draft, mcVersion, loaderVersion: null })}
              options={releases.map((version) => ({ value: version.id, label: version.id }))}
            />
            <SelectField
              label={t("versions.loader")}
              value={draft.loader}
              onChange={(loader) => setDraft({ ...draft, loader, loaderVersion: null })}
              options={LOADERS}
            />
            {draft.loader !== "vanilla" && (
              <SelectField
                label={t("versions.loaderVersion")}
                value={draft.loaderVersion ?? ""}
                onChange={(loaderVersion) => setDraft({ ...draft, loaderVersion })}
                options={
                  loaderList.length === 0
                    ? [{ value: "", label: t("versions.noLoaderBuilds") }]
                    : loaderList.map((entry) => ({ value: entry.version, label: entry.version }))
                }
              />
            )}
            <SelectField
              label={t("nav.accounts")}
              value={draft.accountId ?? ""}
              onChange={(accountId) => setDraft({ ...draft, accountId: accountId || null })}
              options={[
                { value: "", label: t("settings.auto") },
                ...accounts.map((account) => ({ value: account.id, label: account.name })),
              ]}
            />
          </div>

          <Toggle
            title={t("profiles.isolated")}
            description={t("profiles.isolatedHint")}
            checked={draft.isolated}
            onChange={(isolated) => setDraft({ ...draft, isolated })}
          />

          <div className="form-grid">
            <TextField
              label={`${t("settings.minRam")} (MB)`}
              type="number"
              value={String(draft.minRamMb)}
              onChange={(value) => setDraft({ ...draft, minRamMb: Number(value) || 0 })}
              hint={t("profiles.inheritHint")}
            />
            <TextField
              label={`${t("settings.maxRam")} (MB)`}
              type="number"
              value={String(draft.maxRamMb)}
              onChange={(value) => setDraft({ ...draft, maxRamMb: Number(value) || 0 })}
              hint={t("profiles.inheritHint")}
            />
          </div>

          <TextField
            label={t("settings.jvmArgs")}
            value={draft.jvmArgs}
            onChange={(jvmArgs) => setDraft({ ...draft, jvmArgs })}
            hint={t("profiles.inheritHint")}
          />
          <TextField
            label={t("settings.extraArgs")}
            value={draft.extraArgs}
            onChange={(extraArgs) => setDraft({ ...draft, extraArgs })}
            hint={t("profiles.inheritHint")}
          />
        </Modal>
      )}
    </div>
  );
}
