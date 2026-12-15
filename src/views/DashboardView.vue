<script setup lang="ts">
import { computed, ref } from "vue";
import { RouterLink, useRouter } from "vue-router";
import { open } from "@tauri-apps/plugin-dialog";
import { CATEGORIES, categoryToolPath, formatTime } from "../services/api";
import { displayFileName, normalizePicked } from "../services/pick";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";
import { useAppStore } from "../stores/app";

const store = useAppStore();
const router = useRouter();
const q = ref("");
const filtered = computed(() =>
  CATEGORIES.filter((c) => !q.value || c.title.includes(q.value) || c.desc.includes(q.value)),
);
const recent = computed(() => store.history.slice(0, 6));
const engineOk = computed(() => store.engines.filter((e) => e.available));

async function quickImport() {
  const sel = await open({ multiple: true });
  if (!sel) return;
  const paths = normalizePicked(sel);
  if (!paths.length) return;
  // 选中的文件直接带进工作流页，用户不用再选一遍
  store.setPendingFiles(paths);
  void router.push("/tools/workflow");
}
</script>

<template>
  <PageHeader title="首页" description="完全离线 · 不上传文件">
    <template #actions>
      <span v-if="engineOk.length" class="tag ok">
        <FluentIcon name="check-circle" :size="13" /> {{ engineOk.map((e) => e.name).join(" · ") }} 可用
      </span>
      <span v-else class="tag warn">暂无可用引擎</span>
    </template>
  </PageHeader>

  <div v-if="store.error" class="infobar error" role="alert">{{ store.error }}</div>

  <!-- 快速导入 -->
  <section class="panel import-panel">
    <div>
      <h3>快速处理文件</h3>
      <p class="muted" style="margin: 4px 0 0">选择文件后自动识别类型，进入工作流完成转换与校验。</p>
    </div>
    <button type="button" class="btn btn-primary" @click="quickImport">
      <FluentIcon name="add" :size="16" /> 选择文件
    </button>
  </section>

  <div class="row" style="margin: var(--space-5) 0 var(--space-3)">
    <label style="flex: 1; max-width: 420px; display:flex; align-items:center; gap:8px;">
      <FluentIcon name="search" :size="16" />
      <input class="input-native" type="text" v-model="q" placeholder="搜索工具分类，如 图片、PDF、JSON…" style="flex:1;" />
    </label>
  </div>

  <!-- 分类入口：紧凑行列表（非大卡片堆砌） -->
  <div class="panel cat-list" role="list">
    <RouterLink
      v-for="c in filtered"
      :key="c.id"
      :to="categoryToolPath(c.id)"
      class="cat-row"
      role="listitem"
    >
      <span class="cat-icon"><FluentIcon :name="(c.id === 'other' ? 'other' : c.id) as never" :size="20" /></span>
      <span class="cat-main">
        <span class="cat-title">{{ c.title }}</span>
        <span class="cat-desc">{{ c.desc }}</span>
      </span>
      <span class="cat-tools">
        <span v-for="t in c.tools" :key="t.name" class="cat-tool-chip">{{ t.desc }}</span>
      </span>
      <FluentIcon name="chevron-left" :size="16" class="cat-arrow" />
    </RouterLink>
    <div v-if="!filtered.length" class="empty" style="border: 0">没有找到匹配的分类，换个关键词试试。</div>
  </div>

  <h2>最近任务</h2>
  <div v-if="!recent.length" class="empty">还没有处理记录 — 选择上方任意文件开始第一次转换。</div>
  <div v-else class="panel" style="padding: 0; overflow: hidden">
    <table class="tasks">
      <thead><tr><th>输入</th><th>操作</th><th>引擎</th><th>状态</th><th>时间</th></tr></thead>
      <tbody>
        <tr v-for="t in recent" :key="t.id">
          <td class="path-cell" :title="t.input_path">{{ displayFileName(t.input_path) }}</td>
          <td>{{ t.operation }}</td>
          <td>{{ t.engine }}</td>
          <td>
            <span class="tag" :class="t.status === 'completed' ? 'ok' : t.status === 'failed' ? 'bad' : t.status === 'cancelled' ? 'warn' : 'accent'">{{ t.status }}</span>
          </td>
          <td class="muted">{{ formatTime(t.created_at) }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.import-panel { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); }
.cat-list { padding: var(--space-1); }
.cat-row { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-m); color: var(--text-primary); min-height: 52px; }
.cat-row:hover { background: var(--bg-hover); }
.cat-row:active { background: var(--bg-pressed); }
.cat-icon { width: 36px; height: 36px; flex: none; display: inline-flex; align-items: center; justify-content: center;
  border-radius: var(--radius-m); background: var(--bg-subtle); border: 1px solid var(--border-subtle); color: var(--accent); }
.cat-main { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.cat-title { font-weight: var(--weight-semibold); }
.cat-desc { font-size: var(--text-caption); color: var(--text-tertiary); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cat-tools { display: flex; gap: 6px; flex-wrap: wrap; justify-content: flex-end; }
.cat-tool-chip { font-size: var(--text-caption); color: var(--text-secondary); border: 1px solid var(--border-subtle);
  border-radius: var(--radius-s); padding: 2px 8px; background: var(--bg-subtle); white-space: nowrap;
  max-width: 300px; overflow: hidden; text-overflow: ellipsis; }
.cat-arrow { color: var(--text-tertiary); transform: rotate(180deg); flex: none; }
.path-cell { max-width: 360px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
/* 窄屏：关键词 chip 与描述是同一信息，隐藏 chip 让描述完整显示，标题禁止竖排 */
@media (max-width: 720px) {
  .cat-tools { display: none; }
  .cat-title { white-space: nowrap; }
}
</style>
