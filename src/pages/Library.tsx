import { useCallback, useEffect, useMemo, useState } from "react";
import { Button, IconButton } from "../components/Button";
import { SearchBox, Tabs } from "../components/Field";
import { Icon } from "../components/Icons";
import { Chip, Empty, Panel } from "../components/Panel";
import { errorMessage, formatBytes } from "../lib/format";
import { api, isDesktop, pickFiles } from "../lib/ipc";
import { useStore } from "../state/store";
import type { ContentKind, ContentKindResult, ModrinthHit } from "../lib/types";

type LibraryMode = "content" | "modpacks";

const PACK_CATEGORIES = [
  { id: "all", label: "library.packCategory.all" },
  { id: "horror", label: "library.packCategory.horror", search: "horror" },
  { id: "adventure", label: "library.packCategory.adventure", facet: "adventure" },
  { id: "lightweight", label: "library.packCategory.lightweight", facet: "lightweight" },
  { id: "magic", label: "library.packCategory.magic", facet: "magic" },
  { id: "technology", label: "library.packCategory.technology", facet: "technology" },
  { id: "kitchen-sink", label: "library.packCategory.kitchenSink", facet: "kitchen-sink" },
  { id: "challenging", label: "library.packCategory.challenging", facet: "challenging" },
  { id: "combat", label: "library.packCategory.combat", facet: "combat" },
  { id: "multiplayer", label: "library.packCategory.multiplayer", facet: "multiplayer" },
  { id: "optimization", label: "library.packCategory.optimization", facet: "optimization" },
  { id: "quests", label: "library.packCategory.quests", facet: "quests" },
];

const PROJECT_TYPE: Record<ContentKind, "mod" | "resourcepack" | "shader"> = {
  mods: "mod",
  resourcepacks: "resourcepack",
  shaderpacks: "shader",
};

export function LibraryPage() {
  const { t, activeProfile, notify, askConfirm, reloadProfiles, setActiveProfile } = useStore();
  const modsSupported = ["fabric", "quilt", "forge", "neoforge"].includes(activeProfile?.loader ?? "");
  const [mode, setMode] = useState<LibraryMode>("content");
  const [kind, setKind] = useState<ContentKind>("mods");
  const [packCategory, setPackCategory] = useState("all");
  const [source, setSource] = useState<"installed" | "discover">("installed");
  const [content, setContent] = useState<ContentKindResult | null>(null);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<ModrinthHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [installing, setInstalling] = useState<string | null>(null);

  const profileId = activeProfile?.id;

  const loadInstalled = useCallback(async () => {
    if (!profileId) {
      setContent(null);
      return;
    }
    try {
      setContent(await api.scanContent(profileId, kind));
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }, [profileId, kind, notify]);

  useEffect(() => {
    void loadInstalled();
  }, [loadInstalled]);

  const search = useCallback(async () => {
    if (!activeProfile) return;
    setSearching(true);
    try {
      const selectedCategory = PACK_CATEGORIES.find((category) => category.id === packCategory);
      const searchTerm =
        mode === "modpacks" && selectedCategory?.search
          ? `${selectedCategory.search} ${query}`.trim()
          : query;
      const response = await api.modrinthSearch(
        searchTerm,
        mode === "modpacks" ? "modpack" : PROJECT_TYPE[kind],
        activeProfile.mcVersion || null,
        activeProfile.loader === "vanilla" ? null : activeProfile.loader,
        24,
        0,
        mode === "modpacks" ? selectedCategory?.facet ?? null : null,
      );
      setResults(response.hits);
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setSearching(false);
    }
  }, [activeProfile, kind, mode, packCategory, query, notify]);

  useEffect(() => {
    if (mode === "content" && source !== "discover") return;
    const timer = window.setTimeout(() => {
      void search();
    }, 380);
    return () => window.clearTimeout(timer);
  }, [mode, source, search]);

  async function installMod(projectId: string, title: string) {
    if (!profileId) return;
    if (kind === "mods" && !modsSupported) {
      notify(t("library.modsNeedLoader"), "error");
      return;
    }
    setInstalling(projectId);
    try {
      const result = await api.modrinthInstall(profileId, projectId, kind);
      notify(t("library.installedToast", { name: title }), "success");
      if (result.skippedDependencies.length > 0) {
        notify(`${t("library.incompatible")}: ${result.skippedDependencies.join(", ")}`, "error");
      }
      await loadInstalled();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setInstalling(null);
    }
  }

  async function installPack(hit: ModrinthHit) {
    if (!activeProfile) return;
    if (!isDesktop) {
      notify(t("library.desktopOnly"), "error");
      return;
    }
    setInstalling(hit.projectId);
    let createdProfileId: string | null = null;
    try {
      const details = await api.modrinthPackDetails(
        hit.projectId,
        activeProfile.mcVersion,
        activeProfile.loader === "vanilla" ? null : activeProfile.loader,
      );
      const approved = await askConfirm({
        title: t("library.packConfirmTitle", { name: details.name }),
        message: t("library.packConfirmMessage", {
          version: details.minecraftVersion,
          loader: details.loader,
        }),
        confirmLabel: t("versions.install"),
      });
      if (!approved) return;

      const profile = await api.createProfile({
        name: details.name,
        mcVersion: details.minecraftVersion,
        loader: details.loader,
        loaderVersion: details.loaderVersion,
        icon: "moon",
        isolated: true,
      });
      createdProfileId = profile.id;
      await api.installGame(
        details.minecraftVersion,
        details.loader,
        details.loaderVersion,
        profile.id,
      );
      const installed = await api.modrinthInstallPack(profile.id, hit.projectId, details.versionId);
      await reloadProfiles();
      await setActiveProfile(profile.id);
      notify(t("library.packInstalledToast", { name: installed.name }), "success");
    } catch (cause) {
      if (createdProfileId) {
        try {
          await api.deleteProfile(createdProfileId, true);
          await reloadProfiles();
        } catch {
          // Keep the original installation error visible.
        }
      }
      notify(errorMessage(cause), "error");
    } finally {
      setInstalling(null);
    }
  }

  async function toggle(fileName: string, enabled: boolean) {
    if (!profileId) return;
    try {
      await api.setContentEnabled(profileId, kind, fileName, enabled);
      await loadInstalled();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function remove(fileName: string, name: string) {
    if (!profileId) return;
    const ok = await askConfirm({
      title: t("common.delete"),
      message: t("library.deleteConfirm", { name }),
      confirmLabel: t("common.delete"),
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteContent(profileId, kind, fileName);
      notify(t("toast.deleted"), "success");
      await loadInstalled();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function importFiles() {
    if (!profileId) return;
    if (kind === "mods" && !modsSupported) {
      notify(t("library.modsNeedLoader"), "error");
      return;
    }
    try {
      const files = await pickFiles(kind === "mods" ? ["jar"] : ["zip", "jar"], true);
      if (files.length === 0) return;
      const copied = await api.importContent(profileId, kind, files);
      notify(`${t("common.done")}: ${copied.length}`, "success");
      await loadInstalled();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  const kindTabs = useMemo(
    () => [
      { value: "mods" as ContentKind, label: t("library.mods") },
      { value: "resourcepacks" as ContentKind, label: t("library.resourcepacks") },
      { value: "shaderpacks" as ContentKind, label: t("library.shaderpacks") },
    ],
    [t],
  );

  if (!activeProfile) {
    return (
      <div className="page">
        <Empty title={t("home.noProfile")} hint={t("profiles.subtitle")} />
      </div>
    );
  }

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{activeProfile.name}</div>
          <h1 className="page__title">{t("library.title")}</h1>
          <div className="page__subtitle">{t("library.subtitle")}</div>
        </div>
        {mode === "content" && (
          <div style={{ display: "flex", gap: 8 }}>
            <Button variant="ghost" icon="folder" onClick={() => void api.openPath(kind, activeProfile.id)}>
              {t("library.openFolder")}
            </Button>
            <Button
              variant="primary"
              icon="upload"
              disabled={kind === "mods" && !modsSupported}
              onClick={() => void importFiles()}
            >
              {t("library.import")}
            </Button>
          </div>
        )}
      </div>

      <div className="toolbar">
        <Tabs
          value={mode}
          onChange={setMode}
          items={[
            { value: "content", label: t("library.contentTab") },
            { value: "modpacks", label: t("library.modpacks") },
          ]}
        />
        {mode === "content" && <Tabs value={kind} items={kindTabs} onChange={setKind} />}
        <div className="toolbar__spacer" />
        <Chip>
          {activeProfile.mcVersion} · {activeProfile.loader}
        </Chip>
        {mode === "content" && (
          <Tabs
            value={source}
            onChange={setSource}
            items={[
              { value: "installed", label: t("library.installedTab") },
              { value: "discover", label: t("library.discoverTab") },
            ]}
          />
        )}
      </div>

      {mode === "content" && kind === "mods" && !modsSupported && (
        <Panel className="panel--flat" style={{ marginBottom: 16 }}>
          <div className="field__hint">{t("library.modsNeedLoader")}</div>
        </Panel>
      )}

      {mode === "content" && source === "installed" ? (
        !content || content.items.length === 0 ? (
          <Empty title={t("library.noItems")} hint={content?.directory} />
        ) : (
          <div className="list">
            {content.items.map((item) => (
              <div key={item.fileName} className="row">
                <div className="row__body">
                  <div className="row__title">
                    {item.name}
                    {item.version && <Chip tone="muted">{item.version}</Chip>}
                    {!item.enabled && <Chip tone="muted">{t("common.disabled")}</Chip>}
                  </div>
                  <div className="row__meta">
                    {item.authors || item.fileName} · {formatBytes(item.size)}
                    {item.description ? ` · ${item.description.slice(0, 90)}` : ""}
                  </div>
                </div>
                <div className="row__actions">
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={item.enabled ? "x" : "check"}
                    onClick={() => void toggle(item.fileName, !item.enabled)}
                  >
                    {item.enabled ? t("common.disabled") : t("common.enabled")}
                  </Button>
                  <IconButton
                    name="trash"
                    label={t("common.delete")}
                    onClick={() => void remove(item.fileName, item.name)}
                  />
                </div>
              </div>
            ))}
          </div>
        )
      ) : (
        <>
          {mode === "modpacks" && (
            <div className="pack-category-list" role="tablist" aria-label={t("library.modpacks")}>
              {PACK_CATEGORIES.map((category) => (
                <button
                  key={category.id}
                  type="button"
                  role="tab"
                  aria-selected={packCategory === category.id}
                  className={`pack-category${packCategory === category.id ? " is-active" : ""}`}
                  onClick={() => setPackCategory(category.id)}
                >
                  {t(category.label)}
                </button>
              ))}
            </div>
          )}
          <div className="toolbar">
            <SearchBox
              value={query}
              onChange={setQuery}
              placeholder={t(mode === "modpacks" ? "library.packSearchPlaceholder" : "library.searchPlaceholder")}
            />
            <Button variant="ghost" icon="refresh" loading={searching} onClick={() => void search()}>
              {t("common.search")}
            </Button>
          </div>
          {mode === "modpacks" && <div className="field__hint">{t("library.packInstallHint")}</div>}
          {results.length === 0 ? (
            <Empty title={searching ? t("common.loading") : t("library.noItems")} />
          ) : (
            <div className="tiles">
              {results.map((hit) => (
                <article key={hit.projectId} className="tile">
                  <div style={{ display: "flex", gap: 12, alignItems: "center" }}>
                    <div className="tile__icon">
                      {hit.iconUrl ? (
                        <img src={hit.iconUrl} alt="" loading="lazy" />
                      ) : (
                        <Icon name="sparkle" size={18} />
                      )}
                    </div>
                    <div style={{ minWidth: 0 }}>
                      <div className="tile__title">{hit.title}</div>
                      <div className="row__meta">
                        {hit.author ? t("library.by", { author: hit.author }) : ""}
                      </div>
                    </div>
                  </div>
                  <div className="tile__desc">{hit.description}</div>
                  <div className="tile__foot">
                    <span className="row__meta">
                      {t("library.downloads", { count: hit.downloads.toLocaleString() })}
                    </span>
                    <Button
                      size="sm"
                      variant="primary"
                      icon="download"
                      loading={installing === hit.projectId}
                      disabled={mode === "content" && kind === "mods" && !modsSupported}
                      onClick={() =>
                        void (mode === "modpacks"
                          ? installPack(hit)
                          : installMod(hit.projectId, hit.title))
                      }
                    >
                      {t("versions.install")}
                    </Button>
                  </div>
                </article>
              ))}
            </div>
          )}
        </>
      )}

      {mode === "content" && (
        <Panel className="panel--flat" style={{ marginTop: 18 }} title={t("library.openFolder")}>
        <div className="field__hint">{content?.directory ?? "—"}</div>
        <div style={{ display: "flex", gap: 8, marginTop: 10, flexWrap: "wrap" }}>
          <Button size="sm" variant="ghost" onClick={() => void api.openPath("mods", activeProfile.id)}>
            mods
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => void api.openPath("resourcepacks", activeProfile.id)}
          >
            resourcepacks
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => void api.openPath("shaderpacks", activeProfile.id)}
          >
            shaderpacks
          </Button>
          <Button size="sm" variant="ghost" onClick={() => void api.openPath("saves", activeProfile.id)}>
            saves
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => void api.openPath("screenshots", activeProfile.id)}
          >
            screenshots
          </Button>
        </div>
        </Panel>
      )}
    </div>
  );
}
