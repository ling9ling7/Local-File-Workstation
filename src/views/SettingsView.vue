<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api, humanizeError, type ShellStatus } from "../services/api";
import { askConfirm } from "../services/confirm-dialog";
import { useAppStore } from "../stores/app";
import { useThemeStore, type ThemeMode } from "../stores/theme";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

type Tab = "appearance" | "processing" | "engines" | "tasks" | "data" | "windows" | "about";
const tab = ref<Tab>("appearance");
const store = useAppStore();
const theme = useThemeStore();
const concurrency = ref("2");
const msg = ref<string | null>(null);

function stateLabel(s: string): string {
  switch (s) {
    case "Tested": return "已测试";
    case "Implemented": return "已实现";
    case "PlatformUnsupported": return "平台不支持";
    case "EngineMissing": return "引擎缺失";
    case "LicenseRestricted": return "许可证限制";
    case "NotImplemented": return "未实现";
    default: return s;
  }
}

onMounted(async () => {
  const v = await api.getSetting("concurrency").catch(() => null);
  if (v) concurrency.value = v;
  void loadShell();
});

// Windows 资源管理器右键集成（仅桌面版；tab 常驻显示，不可用时在页内说明原因）
const shell = ref<ShellStatus | null>(null);
const shellBusy = ref(false);
const shellMsg = ref<string | null>(null);
const shellErr = ref<string | null>(null);

async function loadShell() {
  try {
    shell.value = await api.shellStatus();
  } catch (e) {
    shellErr.value = humanizeError(e);
  }
}

async function enableShell() {
  const repair = shell.value?.registered;
  const text = repair
    ? "将按当前 EXE 路径重新写入右键菜单注册表项（当前用户 HKCU，不需要管理员权限）。确定修复吗？"
    : "将向注册表当前用户（HKCU）写入右键菜单项：为图片、音频、视频、文档、PDF、压缩包与数据文件的扩展名添加「使用 FileWorkstation 快速转换...」。不需要管理员权限，可随时在此移除。确定启用吗？";
  if (!(await askConfirm(text, repair ? "修复注册" : "启用右键快速转换"))) return;
  shellBusy.value = true;
  shellMsg.value = null;
  shellErr.value = null;
  try {
    shell.value = await api.shellEnable();
    shellMsg.value = repair ? "右键菜单注册已修复。" : "已启用：现在可以在资源管理器中右键支持的文件使用快速转换。";
  } catch (e) {
    shellErr.value = humanizeError(e);
  } finally {
    shellBusy.value = false;
  }
}

async function disableShell() {
  if (!(await askConfirm("将移除右键快速转换菜单（仅删除本应用在 HKCU 的注册项，不影响其他程序的右键菜单）。确定移除吗？", "移除注册"))) return;
  shellBusy.value = true;
  shellMsg.value = null;
  shellErr.value = null;
  try {
    await api.shellDisable();
    await loadShell();
    shellMsg.value = "已移除右键快速转换菜单。";
  } catch (e) {
    shellErr.value = humanizeError(e);
  } finally {
    shellBusy.value = false;
  }
}

function selectTab(id: Tab) {
  tab.value = id;
  if (id === "windows") void loadShell();
}
async function saveConcurrency() {
  await api.setSetting("concurrency", concurrency.value);
  msg.value = "并发数已保存（下次启动生效，当前为 2）。";
}

const tabs: { id: Tab; label: string; icon: "sun" | "play" | "task" | "data" | "info" | "folder" | "system" }[] = [
  { id: "appearance", label: "外观", icon: "sun" },
  { id: "processing", label: "文件处理", icon: "play" },
  { id: "engines", label: "引擎管理", icon: "folder" },
  { id: "tasks", label: "任务管理", icon: "task" },
  { id: "data", label: "数据管理", icon: "data" },
  { id: "windows", label: "资源管理器集成", icon: "system" },
  { id: "about", label: "关于", icon: "info" },
];

function setTheme(m: ThemeMode) {
  theme.mode = m;
}
</script>

<template>
  <PageHeader title="设置" description="外观、处理、引擎与数据选项" />

  <div v-if="msg" class="infobar success">{{ msg }}</div>
  <div v-if="store.error" class="infobar error" role="alert">{{ store.error }}</div>

  <div class="settings-layout">
    <nav class="settings-nav" aria-label="设置分类">
      <button
        v-for="t in tabs"
        :key="t.id"
        class="settings-nav-item"
        :class="{ active: tab === t.id }"
        @click="selectTab(t.id)"
      >
        <FluentIcon :name="t.icon" :size="18" />
        <span>{{ t.label }}</span>
      </button>
    </nav>

    <section class="panel settings-content">
      <template v-if="tab === 'appearance'">
        <h3>主题</h3>
        <p class="muted">浅色 / 深色 / 跟随系统。切换即时生效，所有页面共享。</p>
        <div class="fmt-group" role="radiogroup" aria-label="主题" style="margin-top: var(--space-3)">
          <button type="button" class="fmt-btn" :class="{ 'is-selected': theme.mode === 'light' }" @click="setTheme('light')"><FluentIcon name="sun" :size="15" /> 浅色</button>
          <button type="button" class="fmt-btn" :class="{ 'is-selected': theme.mode === 'dark' }" @click="setTheme('dark')"><FluentIcon name="moon" :size="15" /> 深色</button>
          <button type="button" class="fmt-btn" :class="{ 'is-selected': theme.mode === 'system' }" @click="setTheme('system')"><FluentIcon name="system" :size="15" /> 跟随系统</button>
        </div>
        <p class="muted" style="margin-top: var(--space-3)">当前模式：{{ theme.mode === "system" ? `跟随系统（实际为 ${theme.effective()}）` : theme.mode }}</p>
      </template>

      <template v-else-if="tab === 'processing'">
        <h3>默认处理行为</h3>
        <label class="f">任务并发数</label>
        <div class="row">
          <input class="input-native" type="number" v-model="concurrency" style="width: 160px" aria-label="并发数" />
          <button type="button" class="btn btn-primary" @click="saveConcurrency">保存</button>
        </div>
      </template>

      <template v-else-if="tab === 'engines'">
        <h3>引擎管理</h3>
        <div v-for="e in store.engines" :key="e.name" class="engine-row">
          <span class="engine-name">{{ e.name }}</span>
          <span class="tag" :class="e.available ? 'ok' : 'bad'">{{ e.available ? "可用" : "不可用" }}</span>
          <span class="muted">v{{ e.version ?? "—" }} · {{ stateLabel(e.state) }}</span>
          <small>{{ e.note }}</small>
        </div>
        <p class="muted" style="margin-top: var(--space-3)">所有引擎随包分发，运行时不联网下载；缺失时请重新获取完整安装包。</p>
      </template>

      <template v-else-if="tab === 'tasks'">
        <h3>任务管理</h3>
        <p class="muted">任务状态保存在本地数据库。启动时未完成的任务会回到「已创建」，可在任务中心点重试；失败任务可一键导出错误报告。</p>
        <div class="row" style="margin-top: var(--space-3)">
          <RouterLink to="/tasks" class="btn btn-primary" style="text-decoration:none;">打开任务中心</RouterLink>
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

      <template v-else-if="tab === 'windows'">
        <h3>资源管理器右键集成</h3>
        <p class="muted">右键支持的文件，菜单里直接选目标格式即可转换（不弹窗口）；想改参数时选子菜单最后一项打开窗口。右键文件夹会打开窗口并载入里面的文件。注册写入当前用户（HKCU），不需要管理员权限，可随时在此移除。</p>

        <div v-if="shellErr" class="infobar error" role="alert" style="margin-top: var(--space-3)">{{ shellErr }}</div>
        <div v-if="shellMsg" class="infobar success" style="margin-top: var(--space-3)">{{ shellMsg }}</div>

        <template v-if="!shell">
          <p class="muted" style="margin-top: var(--space-3)">正在读取集成状态…</p>
        </template>
        <template v-else-if="!shell.available">
          <div class="infobar warning" style="margin-top: var(--space-3)">仅 Windows 桌面版提供此集成。当前平台：{{ store.info?.platform ?? "—" }}</div>
        </template>
        <template v-else-if="!shell.registered">
          <div class="row" style="margin-top: var(--space-3)">
            <span class="tag">未注册</span>
            <button type="button" class="btn btn-primary" :disabled="shellBusy" @click="enableShell">
              <FluentIcon name="add" :size="15" />{{ shellBusy ? "处理中…" : "启用右键快速转换" }}
            </button>
          </div>
        </template>
        <template v-else>
          <div v-if="!shell.path_valid" class="infobar warning" style="margin-top: var(--space-3)" role="alert">
            注册表里记录的 EXE 路径已失效（当前指向不是本程序当前路径）。如果你移动或重命名了 EXE，点「修复注册」以当前路径重新写入。
          </div>
          <table class="tasks" style="margin-top: var(--space-3)">
            <tbody>
              <tr>
                <td>状态</td>
                <td>
                  <span class="tag" :class="shell.path_valid ? 'ok' : 'bad'">{{ shell.path_valid ? "已注册 · 路径有效" : "已注册 · 路径无效" }}</span>
                </td>
              </tr>
              <tr><td>当前 EXE</td><td style="word-break: break-all">{{ shell.exe_path ?? "—" }}</td></tr>
            </tbody>
          </table>
          <div style="margin-top: var(--space-3)">
            <label class="f">已关联扩展名（{{ shell.extensions.length }}）</label>
            <div class="ext-chips">
              <span v-for="ext in shell.extensions" :key="ext" class="tag">.{{ ext }}</span>
            </div>
          </div>
          <div class="row wrap" style="margin-top: var(--space-4)">
            <button type="button" class="btn btn-primary" :disabled="shellBusy" @click="enableShell">
              <FluentIcon name="retry" :size="15" />{{ shellBusy ? "处理中…" : (!shell.path_valid || shell.extensions.length < 36 ? "修复注册" : "重新注册") }}
            </button>
            <button type="button" class="btn" :disabled="shellBusy" @click="disableShell">
              <FluentIcon name="close" :size="15" /> 移除注册
            </button>
          </div>
        </template>

        <p class="muted" style="margin-top: var(--space-3)">便携说明：注册表只保存启用时的 EXE 路径，移动或重命名 EXE 后回到这里点「修复注册」即可。</p>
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
.settings-nav-item.active svg { color: var(--accent); }
.settings-content { flex: 1; min-width: 0; }
.engine-row { display: flex; align-items: center; gap: var(--space-2); padding: var(--space-2) 0; border-bottom: 1px solid var(--border-subtle); flex-wrap: wrap; }
.engine-name { font-weight: var(--weight-semibold); min-width: 90px; }
.ext-chips { display: flex; flex-wrap: wrap; gap: var(--space-1); margin-top: var(--space-2); }
@media (max-width: 760px) { .settings-layout { flex-direction: column; } .settings-nav { width: 100%; flex-direction: row; flex-wrap: wrap; } .settings-content { width: 100%; } }
</style>
