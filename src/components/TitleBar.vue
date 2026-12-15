<script setup lang="ts">
import { onMounted, ref } from "vue";
import FluentIcon from "./FluentIcon.vue";

/** 自定义标题栏：拖动区 + 最小化/最大化/关闭（decorations:false 时由前端提供）。
    窗口未就绪（浏览器预览）时按钮为空操作，不报错。 */
const maximized = ref(false);
const appName = ref("Local File Workstation");

async function win() {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    return getCurrentWindow();
  } catch {
    return null;
  }
}

async function refreshMax() {
  const w = await win();
  if (w) {
    try { maximized.value = await w.isMaximized(); } catch { /* ignore */ }
  }
}

onMounted(() => {
  void refreshMax();
  void (async () => {
    const w = await win();
    if (w && w.label === "quick-convert") appName.value = "快速转换";
  })();
});

async function onMin() { (await win())?.minimize().catch(() => {}); }
async function onToggleMax() {
  const w = await win();
  if (!w) return;
  await w.toggleMaximize().catch(() => {});
  void refreshMax();
}
async function onClose() { (await win())?.close().catch(() => {}); }
</script>

<template>
  <div class="titlebar" data-tauri-drag-region>
    <div class="titlebar-brand" data-tauri-drag-region>
      <span class="app-mark" aria-hidden="true">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none">
          <rect x="3" y="3" width="18" height="18" rx="4" fill="currentColor" opacity="0.12" />
          <path d="M7 15V9m5 6V9m5 6V9" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
        </svg>
      </span>
      <span class="app-name">{{ appName }}</span>
      <slot name="center" />
    </div>
    <div class="window-controls">
      <button class="win-btn" title="最小化" aria-label="最小化" @click="onMin"><FluentIcon name="min" :size="14" /></button>
      <button class="win-btn" :title="maximized ? '向下还原' : '最大化'" :aria-label="maximized ? '向下还原' : '最大化'" @click="onToggleMax">
        <FluentIcon :name="maximized ? 'restore' : 'max'" :size="13" />
      </button>
      <button class="win-btn win-close" title="关闭" aria-label="关闭" @click="onClose"><FluentIcon name="close" :size="15" /></button>
    </div>
  </div>
</template>

<style scoped>
.titlebar {
  height: var(--titlebar-h); flex: none; display: flex; align-items: stretch; justify-content: space-between;
  background: var(--bg-layer); border-bottom: 1px solid var(--border-subtle);
  user-select: none; -webkit-user-select: none;
}
.titlebar-brand { display: flex; align-items: center; gap: var(--space-2); padding: 0 var(--space-3); min-width: 0; }
.app-mark { color: var(--accent); display: inline-flex; }
.app-name { font-size: 13px; font-weight: var(--weight-semibold); white-space: nowrap; }
.window-controls { display: flex; align-items: stretch; }
.win-btn {
  width: 46px; display: inline-flex; align-items: center; justify-content: center;
  background: transparent; border: 0; color: var(--text-secondary); cursor: pointer;
  transition: background var(--motion-fast) var(--ease-out), color var(--motion-fast);
}
.win-btn:hover { background: var(--bg-hover); color: var(--text-primary); }
.win-btn:active { background: var(--bg-pressed); }
.win-close:hover { background: #e81123; color: #fff; }
.win-close:active { background: #bf0f1d; }
</style>
