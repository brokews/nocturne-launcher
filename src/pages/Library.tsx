import { useCallback, useEffect, useMemo, useState } from "react";
import { Button, IconButton } from "../components/Button";
import { SearchBox, Tabs } from "../components/Field";
import { Icon } from "../components/Icons";
import { Chip, Empty, Panel } from "../components/Panel";
import { errorMessage, formatBytes } from "../lib/format";
import { api, pickFiles } from "../lib/ipc";
import { useStore } from "../state/store";
import type { ContentKind, ContentKindResult, ModrinthHit } from "../lib/types";

const PROJECT_TYPE: Record<ContentKind, "mod" | "resourcepack" | "shader"> = {
  mods: "mod",
  resourcepacks: "resourcepack",
  shaderpacks: "shader",
};

export function LibraryPage() {
  const { t, activeProfile, notify, askConfirm } = useStore();
  const [kind, setKind] = useState<ContentKind>("mods");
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
      const response = await api.modrinthSearch(
        query,
        PROJECT_TYPE[kind],
        activeProfile.mcVersion || null,
        activeProfile.loader === "vanilla" ? null : activeProfile.loader,
        24,
        0,
      );
      setResults(response.hits);
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setSearching(false);
    }
  }, [activeProfile, kind, query, notify]);

  useEffect(() => {
    if (source !== "discover") return;
    const timer = window.setTimeout(() => {
      void search();
    }, 380);
    return () => window.clearTimeout(timer);
  }, [source, search]);

  async function installMod(projectId: string, title: string) {
    if (!profileId) return;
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
        <div style={{ display: "flex", gap: 8 }}>
          <Button variant="ghost" icon="folder" onClick={() => void api.openPath(kind, activeProfile.id)}>
            {t("library.openFolder")}
          </Button>
          <Button variant="primary" icon="upload" onClick={() => void importFiles()}>
            {t("library.import")}
          </Button>
        </div>
      </div>

      <div className="toolbar">
        <Tabs value={kind} items={kindTabs} onChange={setKind} />
        <div className="toolbar__spacer" />
        <Chip>
          {activeProfile.mcVersion} · {activeProfile.loader}
        </Chip>
        <Tabs
          value={source}
          onChange={setSource}
          items={[
            { value: "installed", label: t("library.installedTab") },
            { value: "discover", label: t("library.discoverTab") },
          ]}
        />
      </div>

      {source === "installed" ? (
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
          <div className="toolbar">
            <SearchBox
              value={query}
              onChange={setQuery}
              placeholder={t("library.searchPlaceholder")}
            />
            <Button variant="ghost" icon="refresh" loading={searching} onClick={() => void search()}>
              {t("common.search")}
            </Button>
          </div>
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
                      onClick={() => void installMod(hit.projectId, hit.title)}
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
    </div>
  );
}
