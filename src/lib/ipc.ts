// The single bridge between the interface and the Rust backend. Every method
// here maps to one #[tauri::command]; nothing is simulated.

import { convertFileSrc, invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { demoInvoke } from "./demo";
import type {
  AccountView,
  BackupEntry,
  Background,
  Bootstrap,
  ContentKind,
  ContentKindResult,
  DeviceCode,
  Diagnosis,
  GameStatus,
  InstallResult,
  InstalledFromModrinth,
  InstalledModrinthPack,
  InstalledVersion,
  JavaInfo,
  LoaderVersion,
  LogFile,
  ModrinthPackDetails,
  ModrinthVersion,
  PathsView,
  Profile,
  ProfileStore,
  Progress,
  SearchResponse,
  Settings,
  SkinInfo,
  SystemInfo,
  UpdateStatus,
  VerifyReport,
  VersionManifest,
} from "./types";

export const isDesktop =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in (window as unknown as Record<string, unknown>);

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isDesktop) {
    return demoInvoke<T>(command, args);
  }
  return tauriInvoke<T>(command, args);
}

export function assetUrl(path: string | null | undefined, version?: number): string | undefined {
  if (!path) return undefined;
  if (!isDesktop) return undefined;
  const base = convertFileSrc(path);
  return version ? `${base}?v=${version}` : base;
}

export const api = {
  bootstrap: () => call<Bootstrap>("bootstrap"),
  systemInfo: () => call<SystemInfo>("system_info"),
  getPaths: () => call<PathsView>("get_paths"),
  getSettings: () => call<Settings>("get_settings"),
  updateSettings: (settings: Settings) => call<Settings>("update_settings", { settings }),
  resetSettings: () => call<Settings>("reset_settings"),

  listProfiles: () => call<ProfileStore>("list_profiles"),
  createProfile: (input: {
    name: string;
    mcVersion: string;
    loader: string;
    loaderVersion?: string | null;
    icon?: string;
    isolated?: boolean;
  }) => call<Profile>("create_profile", { input }),
  updateProfile: (profile: Profile) => call<Profile>("update_profile", { profile }),
  deleteProfile: (id: string, deleteFiles: boolean) =>
    call<void>("delete_profile", { id, deleteFiles }),
  cloneProfile: (id: string) => call<Profile>("clone_profile", { id }),
  setActiveProfile: (id: string) => call<void>("set_active_profile", { id }),

  listAccounts: () => call<[AccountView[], string | null]>("list_accounts"),
  addOfflineAccount: (name: string) => call<AccountView>("add_offline_account", { name }),
  addElybyAccount: (username: string, password: string, totp: string) =>
    call<AccountView>("add_elyby_account", { username, password, totp }),
  deleteAccount: (id: string) => call<void>("delete_account", { id }),
  setActiveAccount: (id: string) => call<void>("set_active_account", { id }),
  beginMicrosoftLogin: () => call<DeviceCode>("begin_microsoft_login"),
  completeMicrosoftLogin: (deviceCode: string, interval: number, expiresIn: number) =>
    call<AccountView>("complete_microsoft_login", { deviceCode, interval, expiresIn }),
  refreshAccount: (id: string) => call<AccountView>("refresh_account", { id }),

  versionManifest: () => call<VersionManifest>("version_manifest"),
  installedVersions: () => call<InstalledVersion[]>("installed_versions"),
  loaderVersions: (loader: string, mcVersion: string) =>
    call<LoaderVersion[]>("loader_versions", { loader, mcVersion }),
  installGame: (
    versionId: string,
    loader: string,
    loaderVersion: string | null,
    profileId: string | null,
  ) => call<InstallResult>("install_game", { versionId, loader, loaderVersion, profileId }),
  verifyGame: (versionId: string) => call<VerifyReport>("verify_game", { versionId }),
  repairGame: (versionId: string) => call<InstallResult>("repair_game", { versionId }),
  deleteVersion: (versionId: string) => call<void>("delete_version", { versionId }),
  launchGame: (profileId: string | null, serverAddress?: string | null) =>
    call<number>("launch_game", { profileId, serverAddress: serverAddress ?? null }),
  launchQuick: (versionId: string, accountId?: string | null) =>
    call<number>("launch_quick", { versionId, accountId: accountId ?? null }),
  stopGame: () => call<void>("stop_game"),
  gameStatus: () => call<GameStatus>("game_status"),
  cancelTask: (taskId: string) => call<void>("cancel_task", { taskId }),

  detectJava: () => call<JavaInfo[]>("detect_java"),
  probeJava: (path: string) => call<JavaInfo>("probe_java", { path }),
  installJava: (major: number) => call<JavaInfo>("install_java", { major }),
  javaRequirement: (mcVersion: string) => call<number>("java_requirement", { mcVersion }),

  scanContent: (profileId: string, kind: ContentKind) =>
    call<ContentKindResult>("scan_content", { profileId, kind }),
  setContentEnabled: (
    profileId: string,
    kind: ContentKind,
    fileName: string,
    enabled: boolean,
  ) => call<void>("set_content_enabled", { profileId, kind, fileName, enabled }),
  deleteContent: (profileId: string, kind: ContentKind, fileName: string) =>
    call<void>("delete_content", { profileId, kind, fileName }),
  importContent: (profileId: string, kind: ContentKind, sources: string[]) =>
    call<string[]>("import_content", { profileId, kind, sources }),

  modrinthSearch: (
    query: string,
    projectType: "mod" | "resourcepack" | "shader" | "modpack",
    mcVersion: string | null,
    loader: string | null,
    limit = 20,
    offset = 0,
    category: string | null = null,
  ) => call<SearchResponse>("modrinth_search", { query, projectType, mcVersion, loader, category, limit, offset }),
  modrinthVersions: (projectId: string, mcVersion: string | null, loader: string | null) =>
    call<ModrinthVersion[]>("modrinth_versions", { projectId, mcVersion, loader }),
  modrinthInstall: (profileId: string, projectId: string, kind: ContentKind) =>
    call<InstalledFromModrinth>("modrinth_install", { profileId, projectId, kind }),
  modrinthPackDetails: (projectId: string, mcVersion: string, loader: string | null) =>
    call<ModrinthPackDetails>("modrinth_pack_details", { projectId, mcVersion, loader }),
  modrinthInstallPack: (profileId: string, projectId: string, versionId: string) =>
    call<InstalledModrinthPack>("modrinth_install_pack", { profileId, projectId, versionId }),

  listBackups: () => call<BackupEntry[]>("list_backups"),
  createBackup: (profileId: string) => call<BackupEntry>("create_backup", { profileId }),
  restoreBackup: (fileName: string, profileId: string, overwrite = false) =>
    call<number>("restore_backup", { fileName, profileId, overwrite }),
  deleteBackup: (fileName: string) => call<void>("delete_backup", { fileName }),

  listLogs: () => call<LogFile[]>("list_logs"),
  readLog: (name: string) => call<string>("read_log", { name }),
  liveLog: () => call<string[]>("live_log"),
  clearLiveLog: () => call<void>("clear_live_log"),
  exportLog: (name: string, contents: string) => call<string>("export_log", { name, contents }),
  analyzeText: (text: string) => call<Diagnosis[]>("analyze_text", { text }),

  importBackground: (source: string) => call<Background>("import_background", { source }),
  resetBackground: () => call<Background>("reset_background"),

  getSkin: (accountId: string) => call<SkinInfo | null>("get_skin", { accountId }),
  importSkin: (accountId: string, source: string) =>
    call<SkinInfo>("import_skin", { accountId, source }),
  applySkin: (accountId: string, model: string) =>
    call<SkinInfo>("apply_skin", { accountId, model }),
  syncOfficialSkin: (accountId: string) =>
    call<SkinInfo | null>("sync_official_skin", { accountId }),

  checkUpdate: () => call<UpdateStatus>("check_update"),
  installUpdate: () => call<string>("install_update"),

  openPath: (target: string, profileId?: string | null) =>
    call<void>("open_path", { target, profileId: profileId ?? null }),
  openExternal: (url: string) => call<void>("open_external", { url }),
};

export function onProgress(handler: (progress: Progress) => void): () => void {
  if (!isDesktop) return () => undefined;
  let unlisten: UnlistenFn | undefined;
  let closed = false;
  listen<Progress>("nocturne://progress", (event) => handler(event.payload)).then((fn) => {
    if (closed) fn();
    else unlisten = fn;
  });
  return () => {
    closed = true;
    unlisten?.();
  };
}

export function onGameLog(
  handler: (lines: { stream: string; line: string }[]) => void,
): () => void {
  if (!isDesktop) return () => undefined;
  let unlisten: UnlistenFn | undefined;
  let closed = false;
  listen<{ stream: string; line: string }[]>("nocturne://game-log", (event) =>
    handler(event.payload),
  ).then((fn) => {
    if (closed) fn();
    else unlisten = fn;
  });
  return () => {
    closed = true;
    unlisten?.();
  };
}

export function onGameState(handler: (state: Record<string, unknown>) => void): () => void {
  if (!isDesktop) return () => undefined;
  let unlisten: UnlistenFn | undefined;
  let closed = false;
  listen<Record<string, unknown>>("nocturne://game-state", (event) => handler(event.payload)).then(
    (fn) => {
      if (closed) fn();
      else unlisten = fn;
    },
  );
  return () => {
    closed = true;
    unlisten?.();
  };
}

export async function pickFiles(extensions: string[], multiple = false): Promise<string[]> {
  if (!isDesktop) {
    throw new Error("Choosing files needs the NOCTURNE desktop application.");
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({
    multiple,
    directory: false,
    filters: [{ name: "Files", extensions }],
  });
  if (!result) return [];
  return Array.isArray(result) ? result : [result];
}

export async function pickDirectory(): Promise<string | null> {
  if (!isDesktop) {
    throw new Error("Choosing a folder needs the NOCTURNE desktop application.");
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ multiple: false, directory: true });
  return typeof result === "string" ? result : null;
}

export function windowControls() {
  if (!isDesktop) return null;
  return import("@tauri-apps/api/window").then((module) => module.getCurrentWindow());
}
