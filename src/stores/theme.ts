import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { applyFluentThemeVars } from "../services/fluent";

export type ThemeMode = "light" | "dark" | "system";

const KEY = "fw-theme-mode";

function load(): ThemeMode {
  try {
    const v = localStorage.getItem(KEY);
    return v === "light" || v === "dark" || v === "system" ? v : "system";
  } catch {
    return "system";
  }
}

/** 三主题：Light / Dark / System（跟随系统）。System 时监听系统变化并同步 Fluent 变量。 */
export const useThemeStore = defineStore("theme", () => {
  const mode = ref<ThemeMode>(load());

  function effective(): "light" | "dark" {
    if (mode.value !== "system") return mode.value;
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }

  function apply() {
    document.documentElement.dataset.theme = mode.value;
    // 给 Fluent 组件注入与应用一致的变量（下一帧等 CSS 变量生效）
    requestAnimationFrame(() => applyFluentThemeVars());
    try { localStorage.setItem(KEY, mode.value); } catch { /* 无痕模式忽略 */ }
  }

  watch(mode, apply, { immediate: true });
  const mq = window.matchMedia("(prefers-color-scheme: dark)");
  mq.addEventListener?.("change", () => { if (mode.value === "system") apply(); });

  return { mode, apply, effective };
});
