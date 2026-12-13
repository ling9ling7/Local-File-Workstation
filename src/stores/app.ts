import { defineStore } from "pinia";
import { ref } from "vue";
import { api, type AppInfo, type EngineInfo, type TaskRecord } from "../services/api";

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
      engines.value = await api.listEngines();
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
