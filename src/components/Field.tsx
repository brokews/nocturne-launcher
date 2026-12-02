import type { CSSProperties, ChangeEvent, ReactNode } from "react";
import { Icon } from "./Icons";

interface LabelProps {
  label?: string;
  hint?: ReactNode;
  style?: CSSProperties;
}

export function Field({ label, hint, children, style }: LabelProps & { children: ReactNode }) {
  return (
    <label className="field" style={style}>
      {label && <span className="field__label">{label}</span>}
      {children}
      {hint && <span className="field__hint">{hint}</span>}
    </label>
  );
}

interface TextFieldProps extends LabelProps {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  type?: string;
  disabled?: boolean;
}

export function TextField({
  value,
  onChange,
  placeholder,
  type,
  disabled,
  label,
  hint,
  style,
}: TextFieldProps) {
  return (
    <Field label={label} hint={hint} style={style}>
      <input
        className="input"
        type={type ?? "text"}
        value={value}
        placeholder={placeholder}
        disabled={disabled}
        onChange={(event: ChangeEvent<HTMLInputElement>) => onChange(event.target.value)}
      />
    </Field>
  );
}

interface SelectOption {
  value: string;
  label: string;
}

export function SelectField({
  value,
  options,
  onChange,
  disabled,
  label,
  hint,
  style,
}: LabelProps & {
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  return (
    <Field label={label} hint={hint} style={style}>
      <select
        className="select"
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </Field>
  );
}

export function Toggle({
  title,
  description,
  checked,
  onChange,
  disabled,
}: {
  title: string;
  description?: string;
  checked: boolean;
  onChange: (value: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <div className="toggle">
      <div className="toggle__text">
        <div className="toggle__title">{title}</div>
        {description && <div className="toggle__desc">{description}</div>}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={title}
        className={`switch${checked ? " is-on" : ""}`}
        disabled={disabled}
        onClick={() => onChange(!checked)}
      />
    </div>
  );
}

export function SliderRow({
  title,
  value,
  min,
  max,
  step = 1,
  suffix,
  onChange,
  hint,
}: {
  title: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  suffix?: string;
  onChange: (value: number) => void;
  hint?: string;
}) {
  const fill = max > min ? Math.max(0, Math.min(100, ((value - min) / (max - min)) * 100)) : 0;
  return (
    <div className="field" style={{ width: "100%" }}>
      <div style={{ display: "flex", justifyContent: "space-between", gap: 12 }}>
        <span className="field__label">{title}</span>
        <span style={{ fontFamily: "var(--font-mono)", fontSize: 12, color: "var(--silver-200)" }}>
          {value}
          {suffix ? ` ${suffix}` : ""}
        </span>
      </div>
      <input
        className="slider"
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ ["--fill"]: `${fill}%` } as CSSProperties}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      {hint && <span className="field__hint">{hint}</span>}
    </div>
  );
}

export function SearchBox({
  value,
  onChange,
  placeholder,
}: {
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
}) {
  return (
    <div className="search">
      <Icon name="search" size={14} />
      <input
        className="input"
        value={value}
        placeholder={placeholder}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}

export function Tabs<T extends string>({
  value,
  items,
  onChange,
}: {
  value: T;
  items: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="tabs" role="tablist">
      {items.map((item) => (
        <button
          key={item.value}
          type="button"
          role="tab"
          aria-selected={value === item.value}
          className={`tabs__item${value === item.value ? " is-active" : ""}`}
          onClick={() => onChange(item.value)}
        >
          {item.label}
        </button>
      ))}
    </div>
  );
}
