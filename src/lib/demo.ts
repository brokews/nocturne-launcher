// Preview data for when the interface is opened in a plain browser (no Tauri
// host). It exists so the design can be reviewed without the desktop app; every
// action that would touch the system reports that it needs the desktop build.

import type { Bootstrap, Profile, Settings, VersionManifest } from "./types";

const now = new Date().toISOString();

export const demoSettings: Settings = {
  schema: 2,
  language: "auto",
  launchWithWindows: false,
  minimizeOnLaunch: true,
  notifications: true,
  confirmDestructive: true,
  minecraftDir: null,
  javaPath: null,
  minRamMb: 1024,
  maxRamMb: 4096,
  jvmArgs:
    "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:MaxGCPauseMillis=50",
  extraGameArgs: "",
  concurrentDownloads: 6,
  downloadRetries: 3,
  activeProfile: "demo",
  activeAccount: "demo",
  msClientId: null,
  updaterManifestUrl: null,
  appearance: {
    theme: "dark",
    accent: "violet",
    panelOpacity: 72,
    glassBlur: 14,
    density: "cozy",
    background: { kind: "builtin", path: null, fit: "cover", dim: 42, blur: 0, scale: 1 },
    effects: { particles: true, fog: true, glow: true, animations: true, intensity: 0.8 },
  },
  sounds: { enabled: true, volume: 0.45 },
  backups: { enabled: true, dir: null, keep: 5, onLaunch: false, intervalHours: 24, includeSaves: true },
  reducedEffects: false,
};

const demoProfile: Profile = {
  id: "demo",
  name: "Preview",
  icon: "moon",
  background: null,
  mcVersion: "1.21.4",
  loader: "fabric",
  loaderVersion: "0.16.9",
  installedVersion: null,
  isolated: true,
  javaPath: null,
  minRamMb: 0,
  maxRamMb: 0,
  jvmArgs: "",
  extraArgs: "",
  accountId: "demo",
  createdAt: now,
  lastPlayed: null,
};

export const demoBootstrap: Bootstrap = {
  settings: demoSettings,
  profiles: { profiles: [demoProfile], active: "demo" },
  accounts: [
    {
      id: "demo",
      kind: "offline",
      name: "Previewer",
      uuid: "00000000000000000000000000000000",
      avatar: "#5d2130",
      skinModel: "classic",
      ownsMinecraft: null,
      signedIn: false,
      addedAt: now,
      lastUsed: null,
    },
  ],
  activeAccount: "demo",
  system: {
    os: "windows",
    arch: "x86_64",
    totalRamMb: 16384,
    availableRamMb: 9216,
    cpuThreads: 12,
    appVersion: "0.1.0",
    recommendedMaxRamMb: 8192,
    recommendedMinRamMb: 1024,
  },
  paths: {
    appData: "%APPDATA%\\app.nocturne.launcher",
    minecraft: "%APPDATA%\\.minecraft",
    profiles: "%APPDATA%\\app.nocturne.launcher\\profiles.json",
    logs: "%APPDATA%\\app.nocturne.launcher\\logs",
    backups: "%APPDATA%\\app.nocturne.launcher\\backups",
    skins: "%APPDATA%\\app.nocturne.launcher\\skins",
  },
  liveLog: [],
};

const demoVersions = [
  "1.21.4",
  "1.21.3",
  "1.21.1",
  "1.20.6",
  "1.20.4",
  "1.20.1",
  "1.19.4",
  "1.18.2",
  "1.16.5",
  "1.12.2",
  "1.8.9",
];

export const demoManifest: VersionManifest = {
  latest: { release: "1.21.4", snapshot: "25w03a" },
  versions: demoVersions.map((id, index) => ({
    id,
    type: id.includes("w") ? "snapshot" : "release",
    url: "",
    sha1: null,
    releaseTime: new Date(Date.now() - index * 86400000 * 40).toISOString(),
    time: null,
  })),
};

const refusal = (command: string) =>
  new Error(
    `"${command}" needs the NOCTURNE desktop application (Rust backend). This browser preview shows the interface only.`,
  );

export async function demoInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  switch (command) {
    case "bootstrap":
      return demoBootstrap as unknown as T;
    case "version_manifest":
      return demoManifest as unknown as T;
    case "installed_versions":
      return [] as unknown as T;
    case "detect_java":
      return [] as unknown as T;
    case "list_backups":
      return [] as unknown as T;
    case "list_logs":
      return [] as unknown as T;
    case "live_log":
      return [] as unknown as T;
    case "game_status":
      return { running: false, session: null } as unknown as T;
    case "list_profiles":
      return demoBootstrap.profiles as unknown as T;
    case "list_accounts":
      return [demoBootstrap.accounts, demoBootstrap.activeAccount] as unknown as T;
    case "get_settings":
      return demoSettings as unknown as T;
    case "get_paths":
      return demoBootstrap.paths as unknown as T;
    case "system_info":
      return demoBootstrap.system as unknown as T;
    case "scan_content":
      return {
        kind: (args?.kind as string) ?? "mods",
        directory: "(preview)",
        items: [],
      } as unknown as T;
    case "modrinth_search":
      return { hits: [], offset: 0, limit: 24, totalHits: 0 } as unknown as T;
    case "analyze_text":
      return [] as unknown as T;
    case "check_update":
      return {
        configured: false,
        currentVersion: "0.1.0",
        latestVersion: null,
        updateAvailable: false,
        notes: null,
        size: null,
        message: "Updates are disabled in the browser preview.",
      } as unknown as T;
    default:
      throw refusal(command);
  }
}
