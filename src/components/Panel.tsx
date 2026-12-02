import type { CSSProperties, ReactNode } from "react";

interface PanelProps {
  children: ReactNode;
  className?: string;
  pad?: boolean;
  flat?: boolean;
  title?: ReactNode;
  actions?: ReactNode;
  style?: CSSProperties;
}

export function Panel({
  children,
  className,
  pad = true,
  flat = false,
  title,
  actions,
  style,
}: PanelProps) {
  return (
    <section
      className={["panel", pad ? "panel--pad" : "", flat ? "panel--flat" : "", className ?? ""]
        .filter(Boolean)
        .join(" ")}
      style={style}
    >
      <span className="panel__corner tl" />
      <span className="panel__corner tr" />
      <span className="panel__corner bl" />
      <span className="panel__corner br" />
      {(title || actions) && (
        <header className="panel__head">
          {title ? <h2 className="panel__title">{title}</h2> : <span />}
          {actions}
        </header>
      )}
      {children}
    </section>
  );
}

export function Empty({ title, hint, action }: { title: string; hint?: string; action?: ReactNode }) {
  return (
    <div className="empty">
      <svg width="34" height="34" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.2">
        <path d="M12 3.5c5 0 8.5 4 8.5 9.5S17 21 12 21 3.5 17.5 3.5 13 7 3.5 12 3.5Z" opacity="0.4" />
        <path d="M9 10.5h6M9 14h4" opacity="0.6" />
      </svg>
      <div className="empty__title">{title}</div>
      {hint && <div style={{ fontSize: 12, maxWidth: 420 }}>{hint}</div>}
      {action}
    </div>
  );
}

export function ProgressBar({
  value,
  total,
  label,
  indeterminate = false,
}: {
  value: number;
  total: number;
  label?: ReactNode;
  indeterminate?: boolean;
}) {
  const percent = total > 0 ? Math.min(100, Math.round((value / total) * 100)) : 0;
  return (
    <div>
      <div className="progress">
        <div
          className={`progress__fill${indeterminate ? " progress__fill--indeterminate" : ""}`}
          style={{ width: `${indeterminate ? 35 : percent}%` }}
        />
      </div>
      {label && <div className="progress__label">{label}</div>}
    </div>
  );
}

export function SectionHead({ children }: { children: ReactNode }) {
  return (
    <div className="section-head">
      <h3>{children}</h3>
    </div>
  );
}

export function Chip({
  children,
  tone = "default",
}: {
  children: ReactNode;
  tone?: "default" | "hot" | "muted";
}) {
  const cls = tone === "hot" ? "chip chip--hot" : tone === "muted" ? "chip chip--muted" : "chip";
  return <span className={cls}>{children}</span>;
}
