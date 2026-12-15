<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api } from "../services/api";
import { displayFileName, isAndroidUA, normalizePicked } from "../services/pick";
import { toastSuccess } from "../services/toast";
import { useAppStore } from "../stores/app";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const props = defineProps<{ kind: "data" | "archive" | "font" | "document" | "workflow" }>();
const store = useAppStore();
const busy = ref(false);
const err = ref<string | null>(null);
const msg = ref<string | null>(null);
const lastOutputPath = ref<string | null>(null);
const lastOutputIsDir = ref(false);
const files = ref<string[]>([]);
const entries = ref<{ name: string; size: number; is_dir: boolean }[]>([]);
const font = ref<Record<string, unknown> | null>(null);
const report = ref<Record<string, unknown> | null>(null);
// 默认目标格式按页面类型给（同一组件被多个路由复用，切换时重置，不串成上一个页面的选择）
function defaultFmt(kind: string): string {
  if (kind === "data") return "json";
  if (kind === "document") return "txt";
  return "jpg";
}
const targetFmt = ref(defaultFmt(props.kind));
watch(() => props.kind, (k) => { targetFmt.value = defaultFmt(k); });
const packKind = ref("zip");

function defaultSaveName(srcName: string, suffix: string, ext: string): string {
  const fallback = "output";
  const raw = srcName && !srcName.startsWith("content://") ? srcName : fallback;
  const base0 = raw.replace(/\\/g, "/").split("/").pop() || fallback;
  const dot = base0.lastIndexOf(".");
  const stem = (dot > 0 ? base0.slice(0, dot) : base0) || fallback;
  const suf = suffix ? (suffix.startsWith("_") ? suffix : `_${suffix}`) : "";
  const cleanExt = ext.replace(/^\./, "");
  return cleanExt ? `${stem}${suf}.${cleanExt}` : `${stem}${suf}`;
}

let unlistenDragDrop: (() => void) | undefined;

onMounted(async () => {
  if (props.kind === "workflow") {
    const pending = store.takePendingFiles();
    if (pending.length) {
      files.value = pending;
      msg.value = `已带入 ${pending.length} 个文件，选择目标格式后点开始转换`;
    }
  }
  try {
    unlistenDragDrop = await getCurrentWindow().onDragDropEvent((event) => {
      if (event.payload.type === "drop") void appendDropped(event.payload.paths);
    });
  } catch {
    // 非 Tauri 环境（如浏览器调试）无窗口拖放事件，忽略
  }
});

onUnmounted(() => {
  unlistenDragDrop?.();
});

function parentDir(p: string): string {
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  if (i <= 0) return p;
  const dir = p.slice(0, i);
  // 切片落在盘符根（D:\file 的父目录）时保留分隔符，避免得到盘符相对路径 D:
  return /^[A-Za-z]:$/.test(dir) ? `${dir}\\` : dir;
}

async function openOutputFolder() {
  if (!lastOutputPath.value) return;
  const target = lastOutputIsDir.value ? lastOutputPath.value : parentDir(lastOutputPath.value);
  try {
    await openPath(target);
  } catch (e) {
    err.value = String(e);
  }
}

async function refreshFirstFile() {
  if (props.kind === "document" && files.value[0] && /\.(docx|epub)$/i.test(files.value[0])) {
    targetFmt.value = "txt";
  }
  if (props.kind === "font" && files.value[0]) {
    try { font.value = await api.fontInfo(files.value[0]); } catch (e) { err.value = String(e); }
  }
  if (props.kind === "archive" && files.value[0]) {
    try { entries.value = await api.archiveList(files.value[0]); } catch (e) { err.value = String(e); }
  }
}

async function appendDropped(paths: string[]) {
  const merged = [...new Set([...files.value, ...paths.filter((p) => p.length > 0)])];
  if (merged.length === files.value.length) return;
  files.value = merged;
  err.value = null;
  lastOutputPath.value = null;
  lastOutputIsDir.value = false;
  await refreshFirstFile();
}

const titles: Record<string, { t: string; d: string; engine: string }> = {
  data: { t: "数据转换", d: "JSON / XML / CSV / TSV / YAML 互转 + 校验格式化", engine: "serde_json · yaml_serde · quick-xml · csv" },
  archive: { t: "压缩包", d: "ZIP / TAR / TAR.GZ 创建、查看、解压（防路径穿越与压缩炸弹）", engine: "zip-rs · tar-rs · flate2" },
  font: { t: "字体识别", d: "TTF/OTF/TTC 真解析；WOFF/WOFF2 只识别格式（容器不解析，不伪造字体名）", engine: "ttf-parser" },
  document: { t: "文档处理", d: "MD↔HTML↔TXT 互转、DOCX/EPUB 提取为 TXT", engine: "pulldown-cmark · htmd · OOXML" },
  workflow: { t: "工作流", d: "识别 → 哈希 → 转换 → 校验 → 报告（批量同规则）", engine: "Core workflow runner" },
};
const meta = computed(() => titles[props.kind]);

async function pick(multiple = true) {
  const sel = await open({ multiple });
  if (!sel) return;
  files.value = normalizePicked(sel);
  err.value = null;
  lastOutputPath.value = null;
  lastOutputIsDir.value = false;
  await refreshFirstFile();
}

async function runConvert() {
  if (!files.value[0]) return;
  const out = await save({ defaultPath: defaultSaveName(files.value[0], "converted", targetFmt.value) });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    let m = "";
    if (props.kind === "data") m = await api.dataConvert(files.value[0], out);
    else if (props.kind === "document") m = await api.docConvert(files.value[0], out);
    else if (props.kind === "workflow") {
      report.value = await api.workflowRun(files.value[0], out, targetFmt.value);
      m = "工作流完成（见下方报告）";
    }
    msg.value = m;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runValidate() {
  if (!files.value[0]) return;
  const out = await save({ defaultPath: defaultSaveName(files.value[0], "formatted", "json") });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    msg.value = await api.dataValidate(files.value[0], out);
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  }
  catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runExtract() {
  if (!files.value[0]) return;
  const sub = displayFileName(files.value[0]).replace(/\.[^.]*$/, "") || "解压文件";
  const dir = isAndroidUA
    ? `${await api.defaultOutputDir()}/${sub}`
    : await open({ directory: true, multiple: false });
  if (!dir) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const n = await api.archiveExtract(files.value[0], String(dir));
    msg.value = isAndroidUA ? `解压完成：${n} 个文件，已保存到相册` : `解压完成：${n} 个文件 → ${dir}`;
    toastSuccess(isAndroidUA ? "解压完成，已保存到相册" : `解压完成：${n} 个文件`);
    lastOutputPath.value = String(dir); lastOutputIsDir.value = true;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runCreate() {
  if (!files.value.length) return;
  const out = await save({ defaultPath: packKind.value === "zip" ? "archive.zip" : packKind.value === "tgz" ? "archive.tar.gz" : "archive.tar" });
  if (!out) return;
  const base = files.value[0].slice(0, Math.max(files.value[0].lastIndexOf("\\"), files.value[0].lastIndexOf("/"))) || ".";
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const n = await api.archiveCreate(files.value, out, base, packKind.value);
    msg.value = `打包完成：${n} 个条目 → ${out}`;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runIdentify() {
  if (!files.value[0]) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    report.value = await api.workflowRun(files.value[0], null, null);
    msg.value = "识别完成（见报告）";
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

const fmtOptions: Record<string, string[]> = {
  data: ["json", "yaml", "xml", "csv", "tsv"],
  document: ["html", "md", "txt"],
  workflow: ["jpg", "png", "json", "yaml", "mp3", "pdf"],
  archive: [], font: [],
};

const presets = [
  { label: "图片 → JPG", fmt: "jpg" },
  { label: "音频 → MP3", fmt: "mp3" },
  { label: "数据 → YAML", fmt: "yaml" },
  { label: "文档 → TXT", fmt: "txt" },
  { label: "打包 → ZIP", fmt: "zip" },
];
</script>

<template>
  <RouterLink to="/" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回首页</RouterLink>
  <PageHeader :title="meta.t" :description="`${meta.d} · ${meta.engine}`" style="margin-top: var(--space-2)" />

  <div v-if="err" class="infobar error" role="alert">{{ err }}</div>
  <div v-if="msg" class="infobar success"><span style="flex: 1; min-width: 0">{{ msg }}</span><button v-if="lastOutputPath" type="button" class="btn" @click="openOutputFolder"><FluentIcon name="folder" :size="14" /> 打开所在文件夹</button></div>

  <div class="panel">
    <template v-if="kind === 'workflow'">
      <div class="row wrap" style="margin-bottom: var(--space-3)">
        <span class="muted">常用预设：</span>
        <button v-for="p in presets" :key="p.fmt" type="button" class="fmt-btn" :class="{ 'is-selected': targetFmt === p.fmt }" @click="targetFmt = p.fmt">{{ targetFmt === p.fmt ? '✓ ' : '' }}{{ p.label }}</button>
      </div>
    </template>

    <button type="button" class="btn btn-primary" @click="pick(kind === 'archive' || kind === 'workflow')">
      <FluentIcon name="folder" :size="15" /> 选择文件
    </button>
    <div v-for="f in files" :key="f" class="muted path-line">{{ f }}</div>

    <template v-if="kind === 'archive'">
      <div class="row wrap" style="margin-top: var(--space-4)">
        <div class="fmt-group" role="radiogroup" aria-label="打包格式">
          <button type="button" class="fmt-btn" :class="{ 'is-selected': packKind === 'zip' }" @click="packKind = 'zip'">{{ packKind === 'zip' ? '✓ ' : '' }}ZIP</button>
          <button type="button" class="fmt-btn" :class="{ 'is-selected': packKind === 'tar' }" @click="packKind = 'tar'">{{ packKind === 'tar' ? '✓ ' : '' }}TAR</button>
          <button type="button" class="fmt-btn" :class="{ 'is-selected': packKind === 'tgz' }" @click="packKind = 'tgz'">{{ packKind === 'tgz' ? '✓ ' : '' }}TAR.GZ</button>
        </div>
        <button type="button" class="btn btn-primary" :disabled="busy || !files.length" @click="runCreate">打包选中文件</button>
        <button type="button" class="btn" :disabled="busy || !files.length" @click="runExtract">解压到文件夹</button>
      </div>
      <div v-if="entries.length" class="panel" style="padding: 0; overflow: hidden; margin-top: var(--space-3)">
        <table class="tasks">
          <thead><tr><th>条目</th><th>大小</th><th>目录</th></tr></thead>
          <tbody><tr v-for="e in entries" :key="e.name"><td>{{ e.name }}</td><td>{{ e.size }}</td><td>{{ e.is_dir ? "是" : "" }}</td></tr></tbody>
        </table>
      </div>
    </template>

    <template v-else-if="kind === 'font'">
      <pre v-if="font" class="json" style="margin-top: var(--space-3)">{{ JSON.stringify(font, null, 2) }}</pre>
      <p v-else class="muted" style="margin-top: var(--space-3)">选择 .ttf / .otf / .ttc（真解析）或 .woff/.woff2（仅识别格式）。</p>
    </template>

    <template v-else>
      <div class="field-block">
        <label class="f">目标格式（点一个即可，当前：{{ targetFmt.toUpperCase() }}）</label>
        <div class="fmt-group" role="radiogroup" aria-label="目标格式">
          <button
            v-for="f in fmtOptions[kind] ?? []"
            :key="f"
            type="button"
            class="fmt-btn"
            :class="{ 'is-selected': targetFmt === f }"
            :aria-checked="targetFmt === f"
            role="radio"
            @click="targetFmt = f"
          >{{ targetFmt === f ? '✓ ' : '' }}{{ f.toUpperCase() }}</button>
        </div>
      </div>
      <p v-if="kind === 'document'" class="muted" style="margin-top: var(--space-2)">DOCX/EPUB 会自动提取为 TXT 文本。</p>
      <div class="row wrap" style="margin-top: var(--space-4); justify-content: flex-end">
        <span v-if="!files.length" class="muted">先选择文件，再点开始转换</span>
        <button type="button" class="btn btn-primary" :disabled="busy || !files.length" @click="runConvert">
          <FluentIcon name="play" :size="15" />{{ busy ? "处理中…" : "开始转换" }}
        </button>
        <button v-if="kind === 'data'" type="button" class="btn" :disabled="busy || !files.length" @click="runValidate">校验并格式化</button>
        <button v-if="kind === 'workflow'" type="button" class="btn" :disabled="busy || !files.length" @click="runIdentify">仅识别 + 哈希</button>
        <span v-if="busy" class="spin-text">处理中…</span>
      </div>
      <details v-if="report" class="adv-details" open style="margin-top: var(--space-3)">
        <summary>执行报告</summary>
        <div class="adv-body">
          <pre class="json">{{ JSON.stringify(report, null, 2) }}</pre>
        </div>
      </details>
    </template>
  </div>
</template>

<style scoped>
.adv-details { border-top: 1px solid var(--border-subtle); padding-top: var(--space-2); }
.adv-details summary { cursor: pointer; font-weight: var(--weight-semibold); padding: var(--space-2) 0; list-style-position: inside; }
.adv-details summary:hover { color: var(--accent); }
.adv-body { padding: var(--space-2) 0 var(--space-1); }
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.path-line { margin-top: 6px; word-break: break-all; }
</style>
