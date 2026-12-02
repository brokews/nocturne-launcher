import { motion } from "framer-motion";
import { useState } from "react";
import markUrl from "../assets/branding/nocturne-mark.svg";
import { Backdrop } from "./components/Backdrop";
import { ConfirmDialog } from "./components/Modal";
import { Sidebar, type PageId } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
import { Toasts } from "./components/Toasts";
import { Icon } from "./components/Icons";
import { Empty } from "./components/Panel";
import { AccountsPage } from "./pages/Accounts";
import { BackupsPage } from "./pages/Backups";
import { HomePage } from "./pages/Home";
import { LibraryPage } from "./pages/Library";
import { LogsPage } from "./pages/Logs";
import { ProfilesPage } from "./pages/Profiles";
import { SettingsPage } from "./pages/Settings";
import { SkinsPage } from "./pages/Skins";
import { VersionsPage } from "./pages/Versions";
import { useStore } from "./state/store";

export default function App() {
  const { ready, error, settings, confirmRequest, clearConfirm, t } = useStore();
  const [page, setPage] = useState<PageId>("home");

  const animations = settings ? settings.appearance.effects.animations && !settings.reducedEffects : false;
  const uiScale = settings?.appearance.uiScale ?? 1;
  const theme = settings?.appearance.theme ?? "nocturne";

  const renderPage = () => {
    switch (page) {
      case "home":
        return <HomePage onNavigate={setPage} />;
      case "versions":
        return <VersionsPage />;
      case "library":
        return <LibraryPage />;
      case "profiles":
        return <ProfilesPage />;
      case "skins":
        return <SkinsPage />;
      case "accounts":
        return <AccountsPage />;
      case "backups":
        return <BackupsPage />;
      case "logs":
        return <LogsPage />;
      case "settings":
        return <SettingsPage />;
      default:
        return null;
    }
  };

  if (!ready) {
    return (
      <div className="app" data-theme={theme}>
        <Backdrop />
        <div
          style={{
            gridRow: "1 / -1",
            display: "grid",
            placeItems: "center",
            gap: 14,
            textAlign: "center",
          }}
        >
          <img
            src={markUrl}
            alt=""
            width={64}
            height={64}
            style={{ filter: "drop-shadow(0 0 18px rgba(168,44,70,0.55))" }}
          />
          <div
            style={{
              fontFamily: "var(--font-display)",
              letterSpacing: "0.42em",
              fontSize: 16,
              color: "var(--silver-200)",
            }}
          >
            NOCTURNE
          </div>
          <span className="btn__spinner" style={{ width: 18, height: 18 }} />
        </div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="app" data-theme={theme}>
        <Backdrop />
        <div style={{ gridRow: "1 / -1", display: "grid", placeItems: "center", padding: 30 }}>
          <div style={{ maxWidth: 520 }}>
            <Empty
              title="NOCTURNE could not start"
              hint={error}
              action={
                <button className="btn btn--primary" type="button" onClick={() => window.location.reload()}>
                  <Icon name="refresh" size={15} />
                  Reload
                </button>
              }
            />
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="app" data-theme={theme}>
      <Backdrop />
      <TitleBar />
      <div className="body">
        <Sidebar page={page} onNavigate={setPage} />
        <main className={`main${page === "home" ? " main--home" : ""}`} style={{ zoom: uiScale }}>
          {animations ? (
            <motion.div
              key={page}
              initial={{ opacity: 0, y: 10 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.32, ease: [0.22, 0.9, 0.24, 1] }}
            >
              {renderPage()}
            </motion.div>
          ) : (
            renderPage()
          )}
        </main>
      </div>
      <StatusBar />
      <Toasts />
      {confirmRequest && (
        <ConfirmDialog
          title={confirmRequest.title}
          message={confirmRequest.message}
          confirmLabel={confirmRequest.confirmLabel ?? t("common.confirm")}
          cancelLabel={t("common.cancel")}
          danger={confirmRequest.danger}
          onResolve={(value) => {
            confirmRequest.resolve(value);
            clearConfirm();
          }}
        />
      )}
    </div>
  );
}
