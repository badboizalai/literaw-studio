// REQ-U01-16: only root attributes change, so no reload or remount. "auto" is resolved by tokens.css.
export type Theme = "dark" | "light" | "auto";
export type FontScale = 1 | 1.25 | 1.5;

export function applyTheme(theme: Theme = "dark", fontScale: FontScale = 1) {
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.style.setProperty("--font-scale", String(fontScale));
}
