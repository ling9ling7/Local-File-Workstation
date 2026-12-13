<script setup lang="ts">
import { computed } from "vue";
import { save } from "@tauri-apps/plugin-dialog";
import { api } from "../services/api";
import { useAppStore } from "../stores/app";

const store = useAppStore();
const groups = computed(() => ({
  running: store.tasks.filter((t) => t.status === "running"),
  queued: store.tasks.filter((t) => t.status === "queued" || t.status === "created"),
  done: store.tasks.filter((t) => t.status === "completed"),
  failed: store.tasks.filter((t) => t.status === "failed"),
  cancelled: store.tasks.filter((t) => t.status === "cancelled"),
}));

async function exportReport() {
  const out = await save({ defaultPath: "error-report.json", filters: [{ name: "JSON", extensions: ["json"] }] });
  if (!out) return;
  try { await api.exportErrorReport(out); alert("错误报告已导出：" + out); } catch (e) { alert(String(e)); }
}

async function act(fn: () => Promise<unknown>) {
  try { await fn(); await store.refreshAll(); } catch (e) { alert(String(e)); }
}
</script>

<template>
  <h1>任务中心</h1>
  <p class="muted">任务状态持久化到本地 SQLite · 支持取消与重试</p>
  <div v-if="store.error" class="err">{{ store.error }}</div>

  <div class="row" style="margin: 12px 0">
    <button class="btn-ghost btn" @click="store.refreshAll()">刷新</button>
    <button class="btn-ghost btn" @click="exportReport">导出错误报告</button>
    <span class="tag">运行中 {{ groups.running.length }}</span>
    <span class="tag">排队 {{ groups.queued.length }}</span>
    <span class="tag ok">完成 {{ groups.done.length }}</span>
    <span class="tag bad">失败 {{ groups.failed.length }}</span>
    <span class="tag warn">取消 {{ groups.cancelled.length }}</span>
  </div>

  <div v-if="store.tasks.length === 0" class="empty">暂无任务</div>
  <table v-else class="tasks">
    <thead><tr><th>输入 → 输出</th><th>引擎/操作</th><th>状态</th><th>进度</th><th>错误</th><th>操作</th></tr></thead>
    <tbody>
      <tr v-for="t in store.tasks" :key="t.id">
        <td>{{ t.input_path }}<br /><small>→ {{ t.output_path ?? "—" }}</small></td>
        <td>{{ t.engine }} / {{ t.operation }}</td>
        <td><span class="tag" :class="t.status === 'completed' ? 'ok' : t.status === 'failed' ? 'bad' : t.status === 'cancelled' ? 'warn' : ''">{{ t.status }}</span></td>
        <td><progress class="bar" :value="t.progress" max="1" /></td>
        <td><small>{{ t.error_message ?? "" }}</small></td>
        <td class="row">
          <button class="btn-ghost btn" @click="act(() => api.cancelTask(t.id))">取消</button>
          <button class="btn-ghost btn" @click="act(() => api.retryTask(t.id))">重试</button>
        </td>
      </tr>
    </tbody>
  </table>

  <h2>历史记录</h2>
  <div v-if="store.history.length === 0" class="empty">暂无历史</div>
  <table v-else class="tasks">
    <tbody>
      <tr v-for="h in store.history" :key="h.id">
        <td>{{ h.input_path }}</td><td>{{ h.status }}</td><td>{{ h.finished_at ?? h.created_at }}</td>
      </tr>
    </tbody>
  </table>
</template>
