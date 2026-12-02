import markUrl from "../../assets/branding/nocturne-mark.svg";
import { sound } from "../lib/sound";
import { useStore } from "../state/store";
import { Icon, type IconName } from "./Icons";

export type PageId =
  | "home"
  | "versions"
  | "library"
  | "profiles"
  | "skins"
  | "accounts"
  | "backups"
  | "logs"
  | "settings";

const ITEMS: { id: PageId; icon: IconName; key: string }[] = [
  { id: "home", icon: "home", key: "nav.home" },
  { id: "versions", icon: "layers", key: "nav.versions" },
  { id: "library", icon: "book", key: "nav.library" },
  { id: "profiles", icon: "users", key: "nav.profiles" },
  { id: "skins", icon: "shirt", key: "nav.skins" },
  { id: "accounts", icon: "user", key: "nav.accounts" },
  { id: "backups", icon: "archive", key: "nav.backups" },
  { id: "logs", icon: "terminal", key: "nav.logs" },
  { id: "settings", icon: "gear", key: "nav.settings" },
];

export function Sidebar({
  page,
  onNavigate,
}: {
  page: PageId;
  onNavigate: (page: PageId) => void;
}) {
  const { t, activeAccount, accounts, installed } = useStore();

  return (
    <aside className="sidebar">
      <div className="sidebar__logo">
        <img src={markUrl} alt="NOCTURNE" draggable={false} />
        <div className="sidebar__wordmark">Nocturne</div>
        <div className="sidebar__tagline">{t("app.tagline")}</div>
      </div>

      <nav className="nav">
        {ITEMS.map((item) => (
          <button
            key={item.id}
            type="button"
            className={`nav__item${page === item.id ? " is-active" : ""}`}
            onClick={() => {
              sound.play("page");
              onNavigate(item.id);
            }}
            onMouseEnter={() => sound.play("hover")}
          >
            <Icon name={item.icon} />
            <span className="nav__label">{t(item.key)}</span>
            {item.id === "versions" && installed.length > 0 && (
              <span className="nav__badge">{installed.length}</span>
            )}
            {item.id === "accounts" && accounts.length > 0 && (
              <span className="nav__badge">{accounts.length}</span>
            )}
          </button>
        ))}
      </nav>

      <div className="sidebar__footer">
        <button
          type="button"
          className="account-chip"
          onClick={() => {
            sound.play("click");
            onNavigate("accounts");
          }}
          title={activeAccount ? activeAccount.name : t("accounts.addOffline")}
        >
          <span className="avatar" style={{ width: 34, height: 34 }}>
            {activeAccount?.avatar && activeAccount.avatar.startsWith("#") ? (
              <span
                className="avatar__initial"
                style={{ background: activeAccount.avatar, width: "100%", height: "100%", display: "grid", placeItems: "center" }}
              >
                {activeAccount.name.slice(0, 1).toUpperCase()}
              </span>
            ) : (
              <span className="avatar__initial">
                {activeAccount ? activeAccount.name.slice(0, 1).toUpperCase() : "?"}
              </span>
            )}
          </span>
          <span style={{ minWidth: 0 }}>
            <span className="account-chip__name" style={{ display: "block" }}>
              {activeAccount ? activeAccount.name : t("accounts.addOffline")}
            </span>
            <span className="account-chip__kind">
              {activeAccount
                ? activeAccount.kind === "microsoft"
                  ? t("accounts.microsoft")
                  : t("accounts.offline")
                : "—"}
            </span>
          </span>
        </button>
      </div>
    </aside>
  );
}
