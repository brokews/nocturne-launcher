// Types mirroring the Rust command surface (serde camelCase).

export interface Background {
  kind: "builtin" | "image" | "gif" | string;
  path: string | null;
  fit: "cover" | "contain" | "fill" | string;
  dim: number;
  blur: number;
  scale: number;
}

export interface Effects {
  particles: boolean;
  fog: boolean;
  glow: boolean;
  animations: boolean;
  intensity: number;
}

export interface Appearance {
  theme: string;
  /** "violet" | "blue" | "teal" | "crimson" */
  accent: string;
  /** Panel translucency, 30-95 percent. */
  panelOpacity: number;
  /** Liquid Glass blur radius, 0-40 pixels. */
  glassBlur: number;
  /** "cozy" | "compact" */
  density: string;
  background: Background;
  effects: Effects;
}

export interface Sounds {
  enabled: boolean;
  volume: number;
}

export interface BackupSettings {
  enabled: boolean;
  dir: string | null;
  keep: number;
  onLaunch: boolean;
  intervalHours: number;
  includeSaves: boolean;
}

export interface Settings {
  schema: number;
  language: string;
  launchWithWindows: boolean;
  minimizeOnLaunch: boolean;
  notifications: boolean;
  confirmDestructive: boolean;
  minecraftDir: string | null;
  javaPath: string | null;
  minRamMb: number;
  maxRamMb: number;
  jvmArgs: string;
  extraGameArgs: string;
  concurrentDownloads: number;
  downloadRetries: number;
  activeProfile: string | null;
  activeAccount: string | null;
  msClientId: string | null;
  updaterManifestUrl: string | null;
  appearance: Appearance;
  sounds: Sounds;
  backups: BackupSettings;
  reducedEffects: boolean;
}

export interface Profile {
  id: string;
  name: string;
  icon: string;
  background: string | null;
  mcVersion: string;
  loader: string;
  loaderVersion: string | null;
  installedVersion: string | null;
  isolated: boolean;
  javaPath: string | null;
  minRamMb: number;
  maxRamMb: number;
  jvmArgs: string;
  extraArgs: string;
  accountId: string | null;
  createdAt: string;
  lastPlayed: string | null;
}

export interface ProfileStore {
  profiles: Profile[];
  active: string | null;
}

export interface AccountView {
  id: string;
  kind: "microsoft" | "elyby" | "offline" | string;
  name: string;
  uuid: string;
  avatar: string | null;
  skinModel: string;
  ownsMinecraft: boolean | null;
  signedIn: boolean;
  addedAt: string;
  lastUsed: string | null;
}

export interface SystemInfo {
  os: string;
  arch: string;
  totalRamMb: number;
  availableRamMb: number;
  cpuThreads: number;
  appVersion: string;
  recommendedMaxRamMb: number;
  recommendedMinRamMb: number;
}

export interface PathsView {
  appData: string;
  minecraft: string;
  profiles: string;
  logs: string;
  backups: string;
  skins: string;
}

export interface Bootstrap {
  settings: Settings;
  profiles: ProfileStore;
  accounts: AccountView[];
  activeAccount: string | null;
  system: SystemInfo;
  paths: PathsView;
  liveLog: string[];
}

export interface VersionSummary {
  id: string;
  type: string;
  url: string;
  sha1: string | null;
  releaseTime: string | null;
  time: string | null;
}

export interface VersionManifest {
  latest: { release: string; snapshot: string };
  versions: VersionSummary[];
}

export interface InstalledVersion {
  id: string;
  kind: string;
  mcVersion: string | null;
  loader: string | null;
  loaderVersion: string | null;
  /** True only when the game jar this version launches is really on disk. */
  complete: boolean;
  sizeBytes: number;
  modifiedAt: string | null;
}

export interface LoaderVersion {
  version: string;
  stable: boolean;
}

export interface JavaInfo {
  path: string;
  version: string;
  major: number;
  vendor: string;
  arch: string;
  source: string;
}

export interface InstallResult {
  versionId: string;
  files: number;
  nativesDir: string;
}

export interface VerifyReport {
  checked: number;
  broken: string[];
}

export interface Progress {
  taskId: string;
  kind: string;
  phase: string;
  message: string;
  current: number;
  total: number;
  bytes: number;
  totalBytes: number;
  done: boolean;
  failed: boolean;
}

export interface GameSession {
  profileId: string;
  profileName: string;
  pid: number;
  startedAt: number;
  logPath: string;
}

export interface GameStatus {
  running: boolean;
  session: GameSession | null;
}

export interface ModrinthHit {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  author: string | null;
  categories: string[];
  clientSide: string | null;
  serverSide: string | null;
  downloads: number;
  follows: number;
  iconUrl: string | null;
  projectType: string;
  versions: string[];
  gallery: string[];
}

export interface SearchResponse {
  hits: ModrinthHit[];
  offset: number;
  limit: number;
  totalHits: number;
}

export interface ModrinthFile {
  url: string;
  filename: string;
  primary: boolean;
  size: number;
  hashes: Record<string, string>;
}

export interface ModrinthVersion {
  id: string;
  projectId: string;
  name: string;
  versionNumber: string;
  versionType: string;
  gameVersions: string[];
  loaders: string[];
  downloads: number;
  datePublished: string;
  files: ModrinthFile[];
  dependencies: { versionId: string | null; projectId: string | null; fileName: string | null; dependencyType: string }[];
}

export interface InstalledFromModrinth {
  files: string[];
  skippedDependencies: string[];
}

export interface ModrinthPackDetails {
  versionId: string;
  name: string;
  summary: string | null;
  minecraftVersion: string;
  loader: string;
  loaderVersion: string | null;
}

export interface InstalledModrinthPack {
  name: string;
  filesCount: number;
}

export interface LocalMod {
  fileName: string;
  path: string;
  name: string;
  version: string;
  authors: string;
  description: string;
  enabled: boolean;
  size: number;
  loader: string;
  modId: string;
}

export interface ContentKindResult {
  kind: string;
  directory: string;
  items: LocalMod[];
}

export interface BackupEntry {
  fileName: string;
  path: string;
  size: number;
  createdAt: string | null;
  profileName: string;
}

export interface LogFile {
  name: string;
  size: number;
  modifiedAt: string | null;
}

export interface Diagnosis {
  rule: string;
  title: string;
  severity: "critical" | "warning" | "info" | string;
  matches: number;
  whatHappened: string;
  likelyCause: string;
  checks: string[];
  fixes: string[];
  confidence: "strong" | "likely" | "possible" | string;
}

export interface SkinInfo {
  path: string;
  width: number;
  height: number;
  model: string;
  updatedAt: string | null;
}

export interface DeviceCode {
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
  message: string;
  deviceCode: string;
}

export interface UpdateStatus {
  configured: boolean;
  currentVersion: string;
  latestVersion: string | null;
  updateAvailable: boolean;
  notes: string | null;
  size: number | null;
  message: string;
}

export type ContentKind = "mods" | "resourcepacks" | "shaderpacks";
