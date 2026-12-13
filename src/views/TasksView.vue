<script setup lang="ts">
import { computed, ref } from "vue";
import { save } from "@tauri-apps/plugin-dialog";
import { api } from "../services/api";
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
      <fluent-button @click="store.refreshAll()"><FluentIcon name="retry" :size="15" slot="start" />刷新</fluent-button>
      <fluent-button @click="recover">恢复未完成</fluent-button>
      <fluent-button appearance="accent" @click="exportReport">
        <FluentIcon name="download" :size="15" slot="start" />导出错误报告
      </fluent-button>
    </template>
  </PageHeader>

  <fluent-message-bar v-if="errBox" intent="error">{{ errBox }}</fluent-message-bar>
  <fluent-message-bar v-if="infoBox" intent="success">{{ infoBox }}</fluent-message-bar>
  <fluent-message-bar v-if="store.error" intent="error">{{ store.error }}</fluent-message-bar>

  <div class="row wrap" style="margin-bottom: var(--space-3)">
    <button class="tag" :class="{ accent: filter === 'all' }" @click="filter = 'all'">全部 {{ store.tasks.length }}</button>
    <button class="tag" :class="{ accent: filter === 'running' }" @click="filter = 'running'">运行中 {{ groups.running.length }}</button>
    <button class="tag" :class="{ accent: filter === 'queued' }" @click="filter = 'queued'">排队 {{ groups.queued.length }}</button>
    <button class="tag ok" :class="{ accent: filter === 'completed' }" @click="filter = 'completed'">完成 {{ groups.done.length }}</button>
    <button class="tag bad" :class="{ accent: filter === 'failed' }" @click="filter = 'failed'">失败 {{ groups.failed.length }}</button>
    <button class="tag warn" :class="{ accent: filter === 'cancelled' }" @click="filter = 'cancelled'">取消 {{ groups.cancelled.length }}</button>
    <span class="spacer" />
    <fluent-spinner v-if="store.loading" size="small" aria-label="加载中" />
  </div>

  <div v-if="!shown.length" class="empty">暂无任务 — 去任意工具页开始第一次处理。</div>
  <div v-else class="panel" style="padding: 0; overflow: hidden">
    <table class="tasks">
      <thead><tr><th style="width: 34%">输入 → 输出</th><th>引擎 / 操作</th><th>状态</th><th style="width: 18%">进度</th><th>错误</th><th style="width: 150px">操作</th></tr></thead>
      <tbody>
        <tr v-for="t in shown" :key="t.id">
          <td class="path-cell">{{ t.input_path }}<br /><small>→ {{ t.output_path ?? "—" }}</small></td>
          <td>{{ t.engine }} / {{ t.operation }}</td>
          <td><span class="tag" :class="statusClass(t.status)">{{ t.status }}</span></td>
          <td>
            <fluent-progress-bar :value="Math.round((t.progress || 0) * 100)" max="100" style="width: 100%" />
            <small>{{ Math.round((t.progress || 0) * 100) }}%</small>
          </td>
          <td><small>{{ t.error_message ?? "" }}</small></td>
          <td>
            <div class="row">
              <fluent-button @click="act(() => api.cancelTask(t.id))"><FluentIcon name="cancel" :size="14" slot="start" />取消</fluent-button>
              <fluent-button @click="act(() => api.retryTask(t.id))"><FluentIcon name="retry" :size="14" slot="start" />重试</fluent-button>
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
          <td class="path-cell">{{ h.input_path }}</td>
          <td><span class="tag" :class="statusClass(h.status)">{{ h.status }}</span></td>
          <td class="muted">{{ h.finished_at ?? h.created_at }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.path-cell { max-width: 340px; overflow: hidden; text-overflow: ellipsis; }
button.tag { cursor: pointer; background: var(--bg-subtle); }
button.tag.accent { background: var(--accent-subtle); border-color: var(--accent); color: var(--accent); }
</style>
