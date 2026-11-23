import { useEffect } from "react";
import type { Theme } from "../api";

const systemDark = window.matchMedia("(prefers-color-scheme: dark)");

/** Sets the colors of the UI. `tokens.css` reads `data-theme` on `<html>`. */
export function applyTheme(theme: Theme) {
  const dark = theme === "system" ? systemDark.matches : theme === "dark";
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

/** Applies the theme, and follows the operating system while the theme is "system". */
export function useTheme(theme: Theme) {
  useEffect(() => {
    applyTheme(theme);
    if (theme !== "system") return;
    const follow = () => applyTheme("system");
    systemDark.addEventListener("change", follow);
    return () => systemDark.removeEventListener("change", follow);
  }, [theme]);
}
