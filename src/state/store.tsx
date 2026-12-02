import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { errorMessage } from "../lib/format";
import { detectLanguage, translator, type Lang } from "../lib/i18n";
import { api, onGameLog, onGameState, onProgress } from "../lib/ipc";
import { sound } from "../lib/sound";
import type {
  AccountView,
  GameStatus,
  InstalledVersion,
  PathsView,
  Profile,
  Progress,
  Settings,
  SystemInfo,
  VersionManifest,
} from "../lib/types";

export interface ToastItem {
  id: number;
  kind: "info" | "success" | "error";
  message: string;
}

export interface ConfirmRequest {
  title: string;
  message?: string;
  confirmLabel?: string;
  danger?: boolean;
}

const MAX_LOG_LINES = 4000;

interface Store {
  ready: boolean;
  error: string | null;
  settings: Settings | null;
  profiles: Profile[];
  activeProfileId: string | null;
  activeProfile: Profile | null;
  accounts: AccountView[];
  activeAccountId: string | null;
  activeAccount: AccountView | null;
  system: SystemInfo | null;
  paths: PathsView | null;
  manifest: VersionManifest | null;
  installed: InstalledVersion[];
  progress: Record<string, Progress>;
  runningTasks: Progress[];
  game: GameStatus;
  liveLog: string[];
  lang: Lang;
  t: (key: string, vars?: Record<string, string | number>) => string;
  toasts: ToastItem[];
  notify: (message: string, kind?: ToastItem["kind"]) => void;
  dismissToast: (id: number) => void;
  saveSettings: (patch: Partial<Settings>) => Promise<void>;
  reload: () => Promise<void>;
  reloadProfiles: () => Promise<void>;
  reloadAccounts: () => Promise<void>;
  reloadInstalled: () => Promise<void>;
  reloadManifest: (force?: boolean) => Promise<void>;
  setActiveProfile: (id: string) => Promise<void>;
  setActiveAccount: (id: string) => Promise<void>;
  refreshGame: () => Promise<void>;
  appendLog: (lines: string[]) => void;
  askConfirm: (request: ConfirmRequest) => Promise<boolean>;
  confirmRequest: (ConfirmRequest & { resolve: (value: boolean) => void }) | null;
  clearConfirm: () => void;
}

const StoreContext = createContext<Store | null>(null);

export function useStore(): Store {
  const store = useContext(StoreContext);
  if (!store) throw new Error("useStore must be used inside <StoreProvider>");
  return store;
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [activeProfileId, setActiveProfileId] = useState<string | null>(null);
  const [accounts, setAccounts] = useState<AccountView[]>([]);
  const [activeAccountId, setActiveAccountId] = useState<string | null>(null);
  const [system, setSystem] = useState<SystemInfo | null>(null);
  const [paths, setPaths] = useState<PathsView | null>(null);
  const [manifest, setManifest] = useState<VersionManifest | null>(null);
  const [installed, setInstalled] = useState<InstalledVersion[]>([]);
  const [progress, setProgress] = useState<Record<string, Progress>>({});
  const [game, setGame] = useState<GameStatus>({ running: false, session: null });
  const [liveLog, setLiveLog] = useState<string[]>([]);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [confirmRequest, setConfirmRequest] = useState<
    (ConfirmRequest & { resolve: (value: boolean) => void }) | null
  >(null);
  const toastCounter = useRef(0);
  const manifestLoaded = useRef(false);

  const lang: Lang = useMemo(
    () => detectLanguage(settings?.language ?? "auto"),
    [settings?.language],
  );
  const t = useMemo(() => translator(lang), [lang]);

  const notify = useCallback((message: string, kind: ToastItem["kind"] = "info") => {
    toastCounter.current += 1;
    const id = toastCounter.current;
    setToasts((current) => [...current.slice(-4), { id, kind, message }]);
    if (kind === "error") sound.play("error");
    else if (kind === "success") sound.play("success");
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, kind === "error" ? 9000 : 4200);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);

  const appendLog = useCallback((lines: string[]) => {
    setLiveLog((current) => {
      const next = current.concat(lines);
      return next.length > MAX_LOG_LINES ? next.slice(next.length - MAX_LOG_LINES) : next;
    });
  }, []);

  const applyBootstrap = useCallback(
    (data: Awaited<ReturnType<typeof api.bootstrap>>) => {
      setSettings(data.settings);
      setProfiles(data.profiles.profiles);
      setActiveProfileId(data.profiles.active);
      setAccounts(data.accounts);
      setActiveAccountId(data.activeAccount);
      setSystem(data.system);
      setPaths(data.paths);
      setLiveLog(data.liveLog);
      setReady(true);
    },
    [],
  );

  const reload = useCallback(async () => {
    try {
      const data = await api.bootstrap();
      applyBootstrap(data);
      setError(null);
    } catch (cause) {
      setError(errorMessage(cause));
      setReady(true);
    }
  }, [applyBootstrap]);

  const reloadProfiles = useCallback(async () => {
    const store = await api.listProfiles();
    setProfiles(store.profiles);
    setActiveProfileId(store.active);
  }, []);

  const reloadAccounts = useCallback(async () => {
    const [list, active] = await api.listAccounts();
    setAccounts(list);
    setActiveAccountId(active);
  }, []);

  const reloadInstalled = useCallback(async () => {
    try {
      setInstalled(await api.installedVersions());
    } catch {
      setInstalled([]);
    }
  }, []);

  const reloadManifest = useCallback(async (force = false) => {
    if (manifestLoaded.current && !force) return;
    try {
      setManifest(await api.versionManifest());
      manifestLoaded.current = true;
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }, [notify]);

  const refreshGame = useCallback(async () => {
    try {
      setGame(await api.gameStatus());
    } catch {
      setGame({ running: false, session: null });
    }
  }, []);

  const saveSettings = useCallback(
    async (patch: Partial<Settings>) => {
      const merged = { ...(settings ?? ({} as Settings)), ...patch };
      try {
        const saved = await api.updateSettings(merged);
        setSettings(saved);
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    },
    [settings, notify],
  );

  const setActiveProfile = useCallback(
    async (id: string) => {
      try {
        await api.setActiveProfile(id);
        setActiveProfileId(id);
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    },
    [notify],
  );

  const setActiveAccount = useCallback(
    async (id: string) => {
      try {
        await api.setActiveAccount(id);
        setActiveAccountId(id);
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    },
    [notify],
  );

  const askConfirm = useCallback(
    (request: ConfirmRequest) =>
      new Promise<boolean>((resolve) => {
        setConfirmRequest({ ...request, resolve });
      }),
    [],
  );

  const clearConfirm = useCallback(() => {
    setConfirmRequest(null);
  }, []);

  // Initial load.
  useEffect(() => {
    void reload();
  }, [reload]);

  // Sound settings follow the stored preferences.
  useEffect(() => {
    if (!settings) return;
    sound.configure(settings.sounds.enabled, settings.sounds.volume);
  }, [settings]);

  // Backend events.
  useEffect(() => {
    const stopProgress = onProgress((payload) => {
      setProgress((current) => {
        const next = { ...current };
        if (payload.done) {
          delete next[payload.taskId];
          if (payload.failed && payload.message) {
            window.setTimeout(() => undefined, 0);
          }
        } else {
          next[payload.taskId] = payload;
        }
        return next;
      });
    });
    const stopLog = onGameLog((lines) => {
      appendLog(lines.map((entry) => `[${entry.stream}] ${entry.line}`));
    });
    const stopState = onGameState((payload) => {
      if (payload.state === "stopped") {
        setGame({ running: false, session: null });
      } else if (payload.state === "running") {
        void refreshGame();
      }
    });
    return () => {
      stopProgress();
      stopLog();
      stopState();
    };
  }, [appendLog, refreshGame]);

  // Poll game state occasionally while it is running, so a crash is noticed.
  useEffect(() => {
    if (!game.running) return;
    const timer = window.setInterval(() => {
      void refreshGame();
    }, 4000);
    return () => window.clearInterval(timer);
  }, [game.running, refreshGame]);

  const activeProfile = useMemo(
    () => profiles.find((profile) => profile.id === activeProfileId) ?? profiles[0] ?? null,
    [profiles, activeProfileId],
  );
  const activeAccount = useMemo(
    () => accounts.find((account) => account.id === activeAccountId) ?? accounts[0] ?? null,
    [accounts, activeAccountId],
  );
  const runningTasks = useMemo(() => Object.values(progress), [progress]);

  const value: Store = {
    ready,
    error,
    settings,
    profiles,
    activeProfileId,
    activeProfile,
    accounts,
    activeAccountId,
    activeAccount,
    system,
    paths,
    manifest,
    installed,
    progress,
    runningTasks,
    game,
    liveLog,
    lang,
    t,
    toasts,
    notify,
    dismissToast,
    saveSettings,
    reload,
    reloadProfiles,
    reloadAccounts,
    reloadInstalled,
    reloadManifest,
    setActiveProfile,
    setActiveAccount,
    refreshGame,
    appendLog,
    askConfirm,
    confirmRequest,
    clearConfirm,
  };

  return <StoreContext.Provider value={value}>{children}</StoreContext.Provider>;
}
