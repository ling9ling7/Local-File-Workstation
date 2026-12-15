import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { api, type AppInfo, type EngineInfo, type TaskRecord } from "../services/api";

async function invokeEnginesFull(): Promise<EngineInfo[]> {
  try { return await invoke<EngineInfo[]>("list_engines_full"); } catch { return api.listEngines(); }
}

export const useAppStore = defineStore("app", () => {
  const info = ref<AppInfo | null>(null);
  const engines = ref<EngineInfo[]>([]);
  const tasks = ref<TaskRecord[]>([]);
  const history = ref<TaskRecord[]>([]);
  const error = ref<string | null>(null);
  const loading = ref(false);
  // 首页快速导入选中的文件，带进工作流页预填（取走即清空）
  const pendingFiles = ref<string[]>([]);

  function setPendingFiles(paths: string[]) {
    pendingFiles.value = paths;
  }

  function takePendingFiles(): string[] {
    const p = pendingFiles.value;
    pendingFiles.value = [];
    return p;
  }

  function fmtBytes(n: number): string {
    if (n >= 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${n} B`;
  }

  // 轻量刷新：转换期间轮询任务/历史进度用，不探测引擎、不改 loading/error
  async function refreshTasks() {
    try {
      const [tasksV, historyV] = await Promise.all([api.listTasks(50), api.listHistory(50)]);
      tasks.value = tasksV;
      history.value = historyV;
    } catch {
      // 轮询失败静默：转换流程本身会报错，结束时 refreshAll 会兜底刷新
    }
  }

  async function refreshAll() {
    loading.value = true;
    error.value = null;
    try {
      // 并行加载：基础信息与任务立刻显示；引擎探测（可能起子进程）不阻塞首屏
      const [infoV, tasksV, historyV] = await Promise.all([
        api.appInfo(),
        api.listTasks(50),
        api.listHistory(50),
      ]);
      info.value = infoV;
      tasks.value = tasksV;
      history.value = historyV;
      engines.value = await invokeEnginesFull().catch(() => engines.value);
    } catch (e) {
      error.value = String(e);
    } finally {
      loading.value = false;
    }
  }

  return { info, engines, tasks, history, error, loading, refreshAll, refreshTasks, pendingFiles, setPendingFiles, takePendingFiles, fmtBytes };
});
