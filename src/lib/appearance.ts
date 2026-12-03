// Appearance presets and the CSS custom properties they turn into.
//
// The interface keeps its colours in CSS variables, so a theme change is a
// change of variables rather than of components. The accent is stored as an
// "r g b" triplet, which is what lets a single value carry its own alpha:
// `rgb(var(--accent-rgb) / 0.42)`.

import type { CSSProperties } from "react";
import type { Appearance } from "./types";

export interface AccentPreset {
  id: string;
  labelKey: string;
  /** Accent, its darker sibling, a light tint and a deep shadow tone. */
  base: string;
  strong: string;
  soft: string;
  deep: string;
}

export const ACCENTS: AccentPreset[] = [
  {
    id: "violet",
    labelKey: "appearance.accent.violet",
    base: "138 84 247",
    strong: "106 56 226",
    soft: "186 160 255",
    deep: "46 26 92",
  },
  {
    id: "blue",
    labelKey: "appearance.accent.blue",
    base: "59 130 246",
    strong: "37 99 235",
    soft: "147 197 253",
    deep: "23 44 92",
  },
  {
    id: "teal",
    labelKey: "appearance.accent.teal",
    base: "45 212 191",
    strong: "13 148 136",
    soft: "153 246 228",
    deep: "16 62 58",
  },
  {
    id: "crimson",
    labelKey: "appearance.accent.crimson",
    base: "244 63 94",
    strong: "190 30 58",
    soft: "253 164 175",
    deep: "74 16 32",
  },
];

/** Values the "restore appearance" button writes back. */
export const DEFAULT_APPEARANCE = {
  theme: "dark",
  accent: "violet",
  panelOpacity: 72,
  glassBlur: 14,
  density: "cozy",
} as const;

export function accentPreset(id: string | undefined | null): AccentPreset {
  return ACCENTS.find((preset) => preset.id === id) ?? ACCENTS[0];
}

/**
 * Turns the stored appearance into the custom properties the stylesheet reads.
 * Values are clamped again here so a hand-edited settings file cannot produce
 * an unreadable interface.
 */
export function appearanceStyle(appearance: Appearance | undefined | null): CSSProperties {
  const accent = accentPreset(appearance?.accent);
  const blur = Math.round(Math.min(40, Math.max(0, appearance?.glassBlur ?? 14)));
  const opacity = Math.min(95, Math.max(30, appearance?.panelOpacity ?? 72)) / 100;
  return {
    "--accent-rgb": accent.base,
    "--accent-strong-rgb": accent.strong,
    "--accent-soft-rgb": accent.soft,
    "--accent-deep-rgb": accent.deep,
    "--panel-alpha": opacity.toFixed(2),
    "--panel-alpha-soft": Math.max(0.2, opacity - 0.06).toFixed(2),
    "--glass-blur": `${blur}px`,
  } as CSSProperties;
}
