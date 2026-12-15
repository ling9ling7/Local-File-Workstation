<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { RouterLink, useRoute } from "vue-router";
import FluentIcon, { type IconName } from "./FluentIcon.vue";
import { useAppStore } from "../stores/app";

export interface NavItem { label: string; to: string; icon: IconName; }
export interface NavGroup { title?: string; items: NavItem[]; }

const props = defineProps<{ groups: NavGroup[] }>();
const route = useRoute();
const store = useAppStore();
const collapsed = ref(false);

function isActive(to: string): boolean {
  if (to === "/") return route.path === "/";
  return route.path === to || route.path.startsWith(to + "/") || route.path.startsWith(to + "?");
}

/** 窄窗口自动折叠（<960px）。用户手动切换优先，直到跨过 breakpoint。 */
const autoCollapsed = ref(false);
function onResize() {
  const narrow = window.innerWidth < 960;
  if (narrow && !autoCollapsed.value) { collapsed.value = true; autoCollapsed.value = true; }
  else if (!narrow && autoCollapsed.value) { collapsed.value = false; autoCollapsed.value = false; }
}
watch(() => window.innerWidth, onResize, { immediate: false });
if (typeof window !== "undefined") {
  window.addEventListener("resize", onResize);
  onResize();
}

const widthClass = computed(() => (collapsed.value ? "nav-compact" : "nav-expanded"));
</script>

<template>
  <aside class="navview" :class="widthClass" aria-label="主导航">
    <div class="nav-scroll">
      <template v-for="(g, gi) in groups" :key="gi">
        <div v-if="g.title && !collapsed" class="nav-group-title">{{ g.title }}</div>
        <div v-else-if="g.title && collapsed && gi > 0" class="nav-separator" aria-hidden="true" />
        <RouterLink
          v-for="item in g.items"
          :key="item.to + item.label"
          :to="item.to"
          class="nav-item"
          :class="{ active: isActive(item.to) }"
          :title="collapsed ? item.label : undefined"
        >
          <span class="nav-indicator" aria-hidden="true" />
          <FluentIcon :name="item.icon" :size="20" />
          <span v-if="!collapsed" class="nav-label">{{ item.label }}</span>
        </RouterLink>
      </template>
    </div>
    <div class="nav-footer">
      <RouterLink
        to="/settings"
        class="nav-item"
        :class="{ active: isActive('/settings') }"
        :title="collapsed ? '设置' : undefined"
      >
        <span class="nav-indicator" aria-hidden="true" />
        <FluentIcon name="settings" :size="20" />
        <span v-if="!collapsed" class="nav-label">设置</span>
      </RouterLink>
      <button class="nav-item nav-toggle" :title="collapsed ? '展开导航' : '收起导航'" @click="collapsed = !collapsed; autoCollapsed = false">
        <FluentIcon name="menu" :size="20" />
        <span v-if="!collapsed" class="nav-label">收起</span>
      </button>
      <small v-if="!collapsed && store.info" class="nav-meta">
        {{ store.info.platform }} · v{{ store.info.version }}<br />
        {{ store.info.portable ? "便携模式" : "独立模式" }}
      </small>
    </div>
  </aside>
</template>

<style scoped>
.navview {
  width: var(--nav-w); flex: none; display: flex; flex-direction: column;
  background: var(--bg-layer); border-right: 1px solid var(--border-subtle);
  transition: width var(--motion-med) var(--ease-out);
}
.navview.nav-compact { width: var(--nav-w-compact); }
.nav-scroll { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; padding: var(--space-2); display: flex; flex-direction: column; gap: 2px; }
.nav-group-title { font-size: var(--text-caption); color: var(--text-tertiary); padding: var(--space-3) var(--space-3) var(--space-1); }
.nav-separator { height: 1px; background: var(--border-subtle); margin: var(--space-2) var(--space-3); }
.nav-item {
  position: relative; display: flex; align-items: center; gap: var(--space-3);
  min-height: 36px; padding: 0 var(--space-3); border-radius: var(--radius-m);
  color: var(--text-primary); background: transparent; border: 0; width: 100%; text-align: left;
  font-size: var(--text-body); cursor: pointer; text-decoration: none;
  transition: background var(--motion-fast) var(--ease-out);
}
.nav-compact .nav-item { justify-content: center; padding: 0; }
.nav-item:hover { background: var(--bg-hover); }
.nav-item:active { background: var(--bg-pressed); }
.nav-item.active { background: var(--bg-selected); font-weight: var(--weight-semibold); }
.nav-item.active svg { color: var(--accent); }
.nav-indicator {
  position: absolute; left: 0; top: 50%; transform: translateY(-50%);
  width: 3px; height: 0; border-radius: 2px; background: var(--accent);
  transition: height var(--motion-fast) var(--ease-out);
}
.nav-item.active .nav-indicator { height: 16px; }
.nav-label { white-space: nowrap; overflow: hidden; }
.nav-footer { border-top: 1px solid var(--border-subtle); padding: var(--space-2); display: flex; flex-direction: column; gap: var(--space-1); }
.nav-toggle { color: var(--text-secondary); }
.nav-meta { padding: 0 var(--space-3) var(--space-1); line-height: 1.5; }
</style>
