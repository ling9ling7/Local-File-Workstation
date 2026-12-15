<script setup lang="ts">
import { computed, ref } from "vue";
import { save } from "@tauri-apps/plugin-dialog";
import { api, formatTime } from "../services/api";
import { displayFileName } from "../services/pick";
import { useAppStore } from "../stores/app";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const store = useAppStore();
const groups = computed(() => ({
  running: store.tasks.filter((t) => t.status === "running"),
  queued: store.tasks.filter((t) => t.status === "queued" || t.status === "created"),
  done: store.tasks.filter((t) => t.status === "completed"),
  failed: store.tasks.filter((t) => t.status === "failed"),
  cancelled: store.tasks.filter((t) => t.status === "cancelled"),
}));
const filter = ref<"all" | "running" | "queued" | "completed" | "failed" | "cancelled">("all");
const shown = computed(() =>
  filter.value === "all" ? store.tasks : store.tasks.filter((t) => t.status === filter.value),
);

async function act(fn: () => Promise<unknown>) {
  try { await fn(); await store.refreshAll(); } catch (e) { errBox.value = String(e); }
}
const errBox = ref<string | null>(null);
const infoBox = ref<string | null>(null);

async function exportReport() {
  const out = await save({ defaultPath: "error-report.json", filters: [{ name: "JSON", extensions: ["json"] }] });
  if (!out) return;
  try {
    await api.exportErrorReport(out);
    infoBox.value = "错误报告已导出：" + out;
    errBox.value = null;
  } catch (e) { errBox.value = String(e); }
}

async function recover() {
  try {
    const n = await api.recoverTasks();
    infoBox.value = n > 0 ? `已恢复 ${n} 个未完成任务（任务中心可重试）` : "没有需要恢复的未完成任务";
    await store.refreshAll();
  } catch (e) { errBox.value = String(e); }
}

function statusClass(s: string): string {
  if (s === "completed") return "ok";
  if (s === "failed") return "bad";
  if (s === "cancelled") return "warn";
  if (s === "running") return "accent";
  return "";
}
</script>

<template>
  <PageHeader title="任务中心" description="任务状态持久化到本地数据库 · 支持取消、重试与错误报告导出">
    <template #actions>
      <button type="button" class="btn" @click="store.refreshAll()"><FluentIcon name="retry" :size="15" />刷新</button>
      <button type="button" class="btn" @click="recover">恢复未完成</button>
      <button type="button" class="btn btn-primary" @click="exportReport">
        <FluentIcon name="download" :size="15" />导出错误报告
      </button>
    </template>
  </PageHeader>

  <div v-if="errBox" class="infobar error" role="alert">{{ errBox }}</div>
  <div v-if="infoBox" class="infobar success">{{ infoBox }}</div>
  <div v-if="store.error" class="infobar error" role="alert">{{ store.error }}</div>

  <div class="row wrap" style="margin-bottom: var(--space-3)">
    <button class="tag" :class="{ accent: filter === 'all' }" @click="filter = 'all'">全部 {{ store.tasks.length }}</button>
    <button class="tag" :class="{ accent: filter === 'running' }" @click="filter = 'running'">运行中 {{ groups.running.length }}</button>
    <button class="tag" :class="{ accent: filter === 'queued' }" @click="filter = 'queued'">排队 {{ groups.queued.length }}</button>
    <button class="tag ok" :class="{ accent: filter === 'completed' }" @click="filter = 'completed'">完成 {{ groups.done.length }}</button>
    <button class="tag bad" :class="{ accent: filter === 'failed' }" @click="filter = 'failed'">失败 {{ groups.failed.length }}</button>
    <button class="tag warn" :class="{ accent: filter === 'cancelled' }" @click="filter = 'cancelled'">取消 {{ groups.cancelled.length }}</button>
    <span class="spacer" />
    <span v-if="store.loading" class="spin-text">加载中…</span>
  </div>

  <div v-if="!shown.length" class="empty">暂无任务 — 去任意工具页开始第一次处理。</div>
  <div v-else class="panel" style="padding: 0; overflow: hidden">
    <table class="tasks">
      <thead><tr><th style="width: 30%">输入 → 输出</th><th style="width: 12%">引擎 / 操作</th><th style="width: 9%">状态</th><th style="width: 13%">进度</th><th>错误</th><th style="width: 170px">操作</th></tr></thead>
      <tbody>
        <tr v-for="t in shown" :key="t.id">
          <td class="path-cell"><span :title="t.input_path">{{ displayFileName(t.input_path) }}</span><br /><small v-if="t.output_path" :title="t.output_path">→ {{ displayFileName(t.output_path) }}</small></td>
          <td>{{ t.engine }} / {{ t.operation }}</td>
          <td><span class="tag" :class="statusClass(t.status)">{{ t.status }}</span></td>
          <td>
            <progress class="progress-native" :value="Math.round((t.progress || 0) * 100)" max="100" aria-label="进度" />
            <small>{{ Math.round((t.progress || 0) * 100) }}%</small>
          </td>
          <td class="err-cell"><small>{{ t.error_message ?? "" }}</small></td>
          <td>
            <div class="row task-actions">
              <button type="button" class="btn" @click="act(() => api.cancelTask(t.id))"><FluentIcon name="cancel" :size="14" />取消</button>
              <button type="button" class="btn" @click="act(() => api.retryTask(t.id))"><FluentIcon name="retry" :size="14" />重试</button>
            </div>
          </td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>历史记录</h2>
  <div v-if="!store.history.length" class="empty">暂无历史</div>
  <div v-else class="panel" style="padding: 0; overflow: hidden">
    <table class="tasks">
      <tbody>
        <tr v-for="h in store.history" :key="h.id">
          <td class="path-cell" :title="h.input_path">{{ displayFileName(h.input_path) }}</td>
          <td><span class="tag" :class="statusClass(h.status)">{{ h.status }}</span></td>
          <td class="muted">{{ formatTime(h.finished_at ?? h.created_at) }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.path-cell { max-width: 340px; overflow: hidden; text-overflow: ellipsis; }
.err-cell { min-width: 200px; overflow-wrap: anywhere; }
.task-actions .btn { flex: none; white-space: nowrap; }
button.tag { cursor: pointer; background: var(--bg-subtle); }
button.tag.accent { background: var(--accent-subtle); border-color: var(--accent); color: var(--accent); }
</style>
