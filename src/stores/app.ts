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

  return { info, engines, tasks, history, error, loading, refreshAll };
});
