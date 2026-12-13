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
      info.value = await api.appInfo();
      engines.value = await invokeEnginesFull();
      tasks.value = await api.listTasks(50);
      history.value = await api.listHistory(50);
    } catch (e) {
      error.value = String(e);
    } finally {
      loading.value = false;
    }
  }

  return { info, engines, tasks, history, error, loading, refreshAll };
});
