<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api } from "../services/api";
import { useAppStore } from "../stores/app";
import { useThemeStore, type ThemeMode } from "../stores/theme";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

type Tab = "appearance" | "processing" | "engines" | "tasks" | "data" | "about";
const tab = ref<Tab>("appearance");
const store = useAppStore();
const theme = useThemeStore();
const concurrency = ref("2");
const msg = ref<string | null>(null);

onMounted(async () => {
  const v = await api.getSetting("concurrency").catch(() => null);
  if (v) concurrency.value = v;
});
async function saveConcurrency() {
  await api.setSetting("concurrency", concurrency.value);
  msg.value = "并发数已保存（下次启动生效，当前为 2）。";
}

const tabs: { id: Tab; label: string; icon: "sun" | "play" | "task" | "data" | "info" | "folder" }[] = [
  { id: "appearance", label: "外观", icon: "sun" },
  { id: "processing", label: "文件处理", icon: "play" },
  { id: "engines", label: "引擎管理", icon: "folder" },
  { id: "tasks", label: "任务管理", icon: "task" },
  { id: "data", label: "数据管理", icon: "data" },
  { id: "about", label: "关于", icon: "info" },
];

function setTheme(m: ThemeMode) {
  theme.mode = m;
}
</script>

<template>
  <PageHeader title="设置" description="外观、处理、引擎与数据选项" />

  <fluent-message-bar v-if="msg" intent="success">{{ msg }}</fluent-message-bar>
  <fluent-message-bar v-if="store.error" intent="error">{{ store.error }}</fluent-message-bar>

  <div class="settings-layout">
    <nav class="settings-nav" aria-label="设置分类">
      <button
        v-for="t in tabs"
        :key="t.id"
        class="settings-nav-item"
        :class="{ active: tab === t.id }"
        @click="tab = t.id"
      >
        <FluentIcon :name="t.icon" :size="18" :filled="tab === t.id" />
        <span>{{ t.label }}</span>
      </button>
    </nav>

    <section class="panel settings-content">
      <template v-if="tab === 'appearance'">
        <h3>主题</h3>
        <p class="muted">浅色 / 深色 / 跟随系统。切换即时生效，所有页面共享。</p>
        <div class="row wrap" style="margin-top: var(--space-3)">
          <fluent-button :appearance="theme.mode === 'light' ? 'accent' : 'neutral'" @click="setTheme('light')">
            <FluentIcon name="sun" :size="15" slot="start" /> 浅色
          </fluent-button>
          <fluent-button :appearance="theme.mode === 'dark' ? 'accent' : 'neutral'" @click="setTheme('dark')">
            <FluentIcon name="moon" :size="15" slot="start" /> 深色
          </fluent-button>
          <fluent-button :appearance="theme.mode === 'system' ? 'accent' : 'neutral'" @click="setTheme('system')">
            <FluentIcon name="system" :size="15" slot="start" /> 跟随系统
          </fluent-button>
        </div>
        <p class="muted" style="margin-top: var(--space-3)">当前模式：{{ theme.mode === "system" ? `跟随系统（实际为 ${theme.effective()}）` : theme.mode }}</p>
      </template>

      <template v-else-if="tab === 'processing'">
        <h3>默认处理行为</h3>
        <p class="muted">并发、输出与临时文件策略。引擎能力以实际探测为准（见引擎管理）。</p>
        <label class="f">任务并发数</label>
        <div class="row">
          <fluent-text-field v-model="concurrency" style="width: 160px" inputmode="numeric" aria-label="并发数" />
          <fluent-button appearance="accent" @click="saveConcurrency">保存</fluent-button>
        </div>
        <small>当前版本为顺序执行调度，并发配置为后续并行调度预留（见 KNOWN_ISSUES）。</small>
      </template>

      <template v-else-if="tab === 'engines'">
        <h3>引擎管理</h3>
        <div v-for="e in store.engines" :key="e.name" class="engine-row">
          <span class="engine-name">{{ e.name }}</span>
          <span class="tag" :class="e.available ? 'ok' : 'bad'">{{ e.available ? "可用" : "不可用" }}</span>
          <span class="muted">v{{ e.version ?? "—" }} · {{ e.state }}</span>
          <small>{{ e.note }}</small>
        </div>
        <p class="muted" style="margin-top: var(--space-3)">所有引擎随包分发，运行时不联网下载；缺失时请重新获取完整安装包。</p>
      </template>

      <template v-else-if="tab === 'tasks'">
        <h3>任务管理</h3>
        <p class="muted">任务状态保存在本地数据库。启动时未完成的任务会回到「已创建」，可在任务中心点重试；失败任务可一键导出错误报告。</p>
        <div class="row" style="margin-top: var(--space-3)">
          <RouterLink to="/tasks"><fluent-button appearance="accent">打开任务中心</fluent-button></RouterLink>
        </div>
      </template>

      <template v-else-if="tab === 'data'">
        <h3>数据管理</h3>
        <table class="tasks">
          <tbody>
            <tr><td>数据目录</td><td>{{ store.info?.data_dir ?? "—" }}</td></tr>
            <tr><td>模式</td><td>{{ store.info?.portable ? "便携模式（EXE 同目录 FileWorkstation_Data）" : "独立模式（系统 AppData）" }}</td></tr>
            <tr><td>数据库</td><td>{{ store.info?.db_path ?? "—" }}</td></tr>
          </tbody>
        </table>
        <p class="muted" style="margin-top: var(--space-3)">便携模式：在 EXE 同目录新建 <code>FileWorkstation_Data</code> 后重启生效。发布仍只需分发单个 EXE。</p>
      </template>

      <template v-else>
        <h3>关于</h3>
        <p>Local File Workstation — 完全离线、免注册、不上传文件的本地文件处理工作站。Windows 单 EXE 便携版与 Android 版共享同一 Rust Core。</p>
        <table class="tasks">
          <tbody>
            <tr><td>应用</td><td>{{ store.info?.name }} v{{ store.info?.version }}</td></tr>
            <tr><td>平台</td><td>{{ store.info?.platform }}</td></tr>
          </tbody>
        </table>
        <h3 style="margin-top: var(--space-4)">许可证</h3>
        <p class="muted">image / lopdf / rusqlite 等为 MIT/Apache 系静态链接；FFmpeg 为 BtbN LGPL 构建（无 libx264）。完整清单见 ENGINE_LICENSE_AUDIT.md。</p>
      </template>
    </section>
  </div>
</template>

<style scoped>
.settings-layout { display: flex; gap: var(--space-4); align-items: flex-start; }
.settings-nav { width: 200px; flex: none; display: flex; flex-direction: column; gap: 2px; }
.settings-nav-item { display: flex; align-items: center; gap: var(--space-3); min-height: 38px; padding: 0 var(--space-3);
  border-radius: var(--radius-m); border: 0; background: transparent; color: var(--text-primary); cursor: pointer; text-align: left; }
.settings-nav-item:hover { background: var(--bg-hover); }
.settings-nav-item.active { background: var(--bg-selected); font-weight: var(--weight-semibold); }
.settings-content { flex: 1; min-width: 0; }
.engine-row { display: flex; align-items: center; gap: var(--space-2); padding: var(--space-2) 0; border-bottom: 1px solid var(--border-subtle); flex-wrap: wrap; }
.engine-name { font-weight: var(--weight-semibold); min-width: 90px; }
@media (max-width: 760px) { .settings-layout { flex-direction: column; } .settings-nav { width: 100%; flex-direction: row; flex-wrap: wrap; } }
</style>
