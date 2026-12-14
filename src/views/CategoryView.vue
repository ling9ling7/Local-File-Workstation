<script setup lang="ts">
import { computed, ref } from "vue";
import { RouterLink } from "vue-router";
import { CATEGORIES } from "../services/api";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";
import StatusTag from "../components/StatusTag.vue";

const props = defineProps<{ id: string }>();
const cat = computed(() => CATEGORIES.find((c) => c.id === props.id) ?? CATEGORIES[0]);
const q = ref("");
const tools = computed(() =>
  cat.value.tools.filter((t) => !q.value || t.name.includes(q.value)),
);

function toolPath(name: string): string | null {
  if (cat.value.id === "image") return "/tools/image";
  if (cat.value.id === "audio") return "/tools/audio";
  if (cat.value.id === "video") return "/tools/video";
  if (cat.value.id === "pdf") return "/tools/pdf";
  if (cat.value.id === "other") return "/tools/other";
  if (["data", "archive", "font", "document"].includes(cat.value.id)) return `/tools/${cat.value.id}`;
  void name;
  return null;
}

function note(state: string): string {
  if (state === "engine_missing") return "引擎尚未随包接入，不会联网下载，也不会伪装可用。";
  if (state === "license") return "涉及专有分发条件，本期不集成。";
  if (state === "implemented") return "点击进入工具页面。";
  return "规划中，接口已预留。";
}
</script>

<template>
  <RouterLink to="/" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回首页</RouterLink>
  <PageHeader :title="cat.title" :description="cat.desc" style="margin-top: var(--space-2)">
    <template #actions>
      <label style="display:flex; align-items:center; gap:6px;">
        <FluentIcon name="search" :size="15" />
        <input class="input-native" type="text" v-model="q" placeholder="搜索工具…" style="width: 220px" />
      </label>
    </template>
  </PageHeader>

  <div class="panel tool-list" role="list">
    <template v-for="t in tools" :key="t.name">
      <RouterLink
        v-if="t.state === 'implemented' && toolPath(t.name)"
        :to="toolPath(t.name)!"
        class="tool-row"
        role="listitem"
      >
        <span class="tool-main">
          <span class="tool-name">{{ t.name }}</span>
          <span class="tool-note">{{ note(t.state) }}</span>
        </span>
        <StatusTag :state="t.state" />
      </RouterLink>
      <div v-else class="tool-row is-disabled" role="listitem">
        <span class="tool-main">
          <span class="tool-name">{{ t.name }}</span>
          <span class="tool-note">{{ note(t.state) }}</span>
        </span>
        <StatusTag :state="t.state" />
      </div>
    </template>
    <div v-if="!tools.length" class="empty" style="border: 0">没有匹配的工具。</div>
  </div>
  <small>状态以真实引擎为准：已实现 = 有自动化测试证据；未实现不会伪装可用。</small>
</template>

<style scoped>
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.tool-list { padding: var(--space-1); }
.tool-row { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-3);
  border-radius: var(--radius-m); color: var(--text-primary); min-height: 52px; }
a.tool-row:hover { background: var(--bg-hover); }
a.tool-row:active { background: var(--bg-pressed); }
.tool-row.is-disabled { opacity: 0.75; }
.tool-main { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.tool-name { font-weight: var(--weight-semibold); }
.tool-note { font-size: var(--text-caption); color: var(--text-tertiary); }
</style>
