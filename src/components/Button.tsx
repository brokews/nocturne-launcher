import type { ButtonHTMLAttributes, ReactNode } from "react";
import { sound } from "../lib/sound";
import { Icon, type IconName } from "./Icons";

type Variant = "default" | "primary" | "ghost" | "danger";

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: "sm" | "md" | "icon";
  icon?: IconName;
  loading?: boolean;
  children?: ReactNode;
}

export function Button({
  variant = "default",
  size = "md",
  icon,
  loading = false,
  children,
  className,
  onClick,
  disabled,
  ...rest
}: ButtonProps) {
  const classes = [
    "btn",
    variant !== "default" ? `btn--${variant}` : "",
    size === "sm" ? "btn--sm" : "",
    size === "icon" ? "btn--icon" : "",
    className ?? "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <button
      type="button"
      className={classes}
      disabled={disabled || loading}
      onClick={(event) => {
        sound.play("click");
        onClick?.(event);
      }}
      {...rest}
    >
      {loading ? <span className="btn__spinner" /> : icon ? <Icon name={icon} size={15} /> : null}
      {children}
    </button>
  );
}

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  name: IconName;
  label: string;
  variant?: Variant;
}

export function IconButton({ name, label, variant = "ghost", onClick, ...rest }: IconButtonProps) {
  return (
    <button
      type="button"
      className={`btn btn--${variant} btn--icon`}
      title={label}
      aria-label={label}
      onClick={(event) => {
        sound.play("click");
        onClick?.(event);
      }}
      {...rest}
    >
      <Icon name={name} size={15} />
    </button>
  );
}
