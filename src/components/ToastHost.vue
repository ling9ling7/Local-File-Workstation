<script setup lang="ts">
import { onBeforeUnmount, ref } from "vue";
import { onToast, type ToastItem } from "../services/toast";
import { isAndroidUA } from "../services/pick";
import FluentIcon from "./FluentIcon.vue";

const items = ref<ToastItem[]>([]);
const timers = new Map<number, ReturnType<typeof setTimeout>>();

function remove(id: number) {
  items.value = items.value.filter((t) => t.id !== id);
  const tm = timers.get(id);
  if (tm) { clearTimeout(tm); timers.delete(id); }
}

const off = onToast((t) => {
  items.value = [...items.value.slice(-2), t];
  timers.set(t.id, setTimeout(() => remove(t.id), 3600));
});
onBeforeUnmount(() => { off(); timers.forEach(clearTimeout); });
</script>

<template>
  <div class="toast-host" :class="{ 'is-android': isAndroidUA }" aria-live="polite">
    <div v-for="t in items" :key="t.id" class="toast-item" :class="t.kind">
      <FluentIcon :name="t.kind === 'success' ? 'check-circle' : 'other'" :size="16" />
      <span>{{ t.text }}</span>
    </div>
  </div>
</template>

<style scoped>
.toast-host { position: fixed; left: 50%; transform: translateX(-50%); bottom: 24px; z-index: 120;
  display: flex; flex-direction: column; align-items: center; gap: 8px; pointer-events: none; width: max-content; max-width: calc(100vw - 32px); }
.toast-host.is-android { bottom: calc(var(--mobile-nav-h, 56px) + var(--mobile-bottom-inset, 12px) + 16px); }
.toast-item { display: flex; align-items: center; gap: 8px; padding: 10px 16px; border-radius: var(--radius-m);
  background: var(--bg-layer); border: 1px solid var(--border-control); color: var(--text-primary);
  font-size: var(--text-body); box-shadow: 0 6px 24px rgba(0, 0, 0, 0.18); max-width: 100%; min-width: 0; box-sizing: border-box; }
.toast-item.success { color: var(--text-primary); }
.toast-item.success svg { color: var(--accent); }
.toast-item.error { border-color: var(--danger, #c42b1c); }
.toast-item.error svg { color: var(--danger, #c42b1c); }
.toast-item span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
.toast-item svg { flex: none; }
</style>
