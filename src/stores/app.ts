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

  return { info, engines, tasks, history, error, loading, refreshAll, pendingFiles, setPendingFiles, takePendingFiles, fmtBytes };
});
