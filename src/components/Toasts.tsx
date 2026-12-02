import { useStore } from "../state/store";
import { Icon } from "./Icons";

export function Toasts() {
  const { toasts, dismissToast } = useStore();
  if (toasts.length === 0) return null;
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className={`toast${toast.kind === "error" ? " toast--error" : toast.kind === "success" ? " toast--success" : ""}`}
          onClick={() => dismissToast(toast.id)}
        >
          <span className="toast__icon">
            <Icon
              name={toast.kind === "error" ? "alert" : toast.kind === "success" ? "check" : "info"}
              size={15}
            />
          </span>
          <span>{toast.message}</span>
        </div>
      ))}
    </div>
  );
}
