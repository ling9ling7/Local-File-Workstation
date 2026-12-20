<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, type DetectedFile, type QuickBatch } from "../services/api";
import { normalizePicked } from "../services/pick";
import { askConfirm } from "../services/confirm-dialog";
import { useAppStore } from "../stores/app";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const store = useAppStore();

type RowStatus = "pending" | "running" | "done" | "failed" | "unsupported";

interface QuickRow {
  path: string;
  name: string;
  detected: DetectedFile;
  groupKey: string;
  status: RowStatus;
  outputPath: string | null;
  error: string | null;
}

interface GroupTarget { value: string; label: string }

interface GroupDef {
  title: string;
  targets: GroupTarget[];
  unsupportedReason: string | null;
}

function fmtTargets(list: string[]): GroupTarget[] {
  return list.map((v) => ({ value: v, label: v.toUpperCase() }));
}

/** 分组定义：key 既决定目标格式集，也用作最近使用格式设置键（quick:last:<key>）。
 *  document 按源格式分子组：md/html/htm → document:mdhtml；docx/epub → document:docxepub。
 *  targets 为空且 unsupportedReason 非空的组整组不可转换，只列明原因。 */
const GROUP_DEFS: Record<string, GroupDef> = {
  image: { title: "图片", targets: fmtTargets(["jpg", "png", "webp", "gif", "bmp", "tiff"]), unsupportedReason: null },
  audio: { title: "音频", targets: fmtTargets(["mp3", "aac", "ogg", "opus", "wav", "flac"]), unsupportedReason: null },
  ncm: {
    title: "网易云音乐（NCM 解密）",
    targets: [
      { value: "original", label: "解密为原始格式" },
      { value: "mp3", label: "MP3" },
      { value: "flac", label: "FLAC" },
      { value: "wav", label: "WAV" },
    ],
    unsupportedReason: null,
  },
  musicdecrypt: {
    title: "加密音乐解密",
    targets: [
      { value: "original", label: "解密为原始格式" },
      { value: "mp3", label: "MP3" },
      { value: "flac", label: "FLAC" },
      { value: "wav", label: "WAV" },
    ],
    unsupportedReason: null,
  },
  video: { title: "视频", targets: fmtTargets(["mp4", "mkv", "mov", "webm", "avi"]), unsupportedReason: null },
  data: { title: "数据", targets: fmtTargets(["json", "xml", "csv", "tsv", "yaml"]), unsupportedReason: null },
  "document:mdhtml": {
    title: "文档（Markdown / HTML）",
    targets: [
      { value: "html", label: "HTML" },
      { value: "md", label: "MARKDOWN" },
      { value: "txt", label: "TXT" },
    ],
    unsupportedReason: null,
  },
  "document:docxepub": {
    title: "文档（Word / EPUB，只提取文本）",
    targets: [{ value: "txt", label: "提取为 TXT" }],
    unsupportedReason: null,
  },
  "document:unsupported": {
    title: "文档（其他格式）",
    targets: [],
    unsupportedReason: "没有可用的转换目标：纯文本（TXT）没有对应转换路径，其他文档格式不在快速转换支持范围内。",
  },
  pdf: {
    title: "PDF",
    targets: [
      { value: "txt", label: "提取文本（TXT）" },
      { value: "pdf", label: "压缩 PDF" },
    ],
    unsupportedReason: null,
  },
  archive: {
    title: "压缩包",
    targets: [{ value: "extract", label: "解压" }],
    unsupportedReason: null,
  },
  font: { title: "字体", targets: [], unsupportedReason: "字体只显示信息，不提供格式转换。" },
  other: { title: "其他", targets: [], unsupportedReason: "无法识别为可转换的文件格式。" },
};

/** 只有这五类有“允许覆盖”语义（后端引擎参数透传）；其余靠自动编号防覆盖。 */
const OVERWRITE_GROUP_KEYS = new Set(["image", "audio", "video", "data", "ncm", "musicdecrypt"]);

interface GroupState {
  target: string;
  quality: number;
  bitrate: number;
  crf: number;
}

const rows = ref<QuickRow[]>([]);
const batchErrors = ref<string[]>([]);
const err = ref<string | null>(null);
const msg = ref<string | null>(null);
const busy = ref(false);
const stopRequested = ref(false);
const allowOverwrite = ref(false);
const outputMode = ref<"same" | "folder">("same");

const groupState = reactive<Record<string, GroupState>>({});
const touchedGroups = new Set<string>();

function stateFor(key: string): GroupState {
  let s = groupState[key];
  if (!s) {
    const def = GROUP_DEFS[key];
    s = {
      target: def?.targets[0]?.value ?? "",
      quality: 100,
      bitrate: key === "ncm" || key === "musicdecrypt" ? 320 : 128,
      crf: 23,
    };
    groupState[key] = s;
    void loadLastTarget(key);
  }
  return s;
}

/** 预选该组最近一次成功用过的目标格式（用户未手动改过时才覆盖默认值）。 */
async function loadLastTarget(key: string) {
  try {
    const v = await api.getSetting(`quick:last:${key}`);
    const def = GROUP_DEFS[key];
    if (v && def && def.targets.some((t) => t.value === v) && !touchedGroups.has(key)) {
      const s = groupState[key];
      if (s) s.target = v;
    }
  } catch {
    // 预选读取失败不阻塞使用，保留默认目标
  }
}

function ensureGroupStates() {
  for (const r of rows.value) stateFor(r.groupKey);
}

function pickTarget(key: string, value: string) {
  touchedGroups.add(key);
  stateFor(key).target = value;
}

function targetLabel(key: string): string {
  const s = stateFor(key);
  return GROUP_DEFS[key]?.targets.find((t) => t.value === s.target)?.label ?? s.target.toUpperCase();
}

const groups = computed(() => {
  const order: string[] = [];
  const byKey = new Map<string, QuickRow[]>();
  for (const r of rows.value) {
    let list = byKey.get(r.groupKey);
    if (!list) {
      list = [];
      byKey.set(r.groupKey, list);
      order.push(r.groupKey);
    }
    list.push(r);
  }
  return order.map((key) => ({ key, def: GROUP_DEFS[key], rows: byKey.get(key) as QuickRow[] }));
});

const pendingCount = computed(() => rows.value.filter((r) => r.status === "pending").length);
const hasOverwriteCapable = computed(() =>
  rows.value.some((r) => r.status === "pending" && OVERWRITE_GROUP_KEYS.has(r.groupKey)),
);

function baseName(p: string): string {
  const parts = p.split(/[\\/]/);
  return parts[parts.length - 1] || p;
}

function sourceExtOf(d: DetectedFile): string {
  if (d.extension) return d.extension.toLowerCase();
  const name = baseName(d.path);
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/** QQ / 酷狗 / 酷我加密扩展名（含十六进制形式）；含 .kgm.flac / .vpr.flac 双扩展名见下方判定。 */
const QQ_MUSIC_EXTS = new Set([
  "qmc0", "qmc1", "qmc2", "qmc3", "qmc4", "qmc6", "qmc8", "qmcflac", "qmcogg",
  "mflac", "mflac0", "mgg", "mgg0", "mgg1", "mggl", "mmp4", "tkm",
  "bkcmp3", "bkcm4a", "bkcflac", "bkcwav", "bkcape", "bkcogg", "bkcwma",
  "666c6163", "6d7033", "6f6767", "6d3461", "776176",
]);
const KUGOU_EXTS = new Set(["kgm", "kgma", "vpr", "kgg"]);
const KUWO_EXTS = new Set(["kwm"]);
const MUSIC_DECRYPT_EXTS = new Set([...QQ_MUSIC_EXTS, ...KUGOU_EXTS, ...KUWO_EXTS]);

function isMusicDecryptDetected(d: DetectedFile): boolean {
  const lower = d.path.toLowerCase();
  if (lower.endsWith(".kgm.flac") || lower.endsWith(".vpr.flac")) return true;
  // 后端签名识别的 QQ 尾标也回 mflac，detected_format 直接命中即算加密音乐。
  if (MUSIC_DECRYPT_EXTS.has(d.detected_format.toLowerCase())) return true;
  return MUSIC_DECRYPT_EXTS.has(sourceExtOf(d));
}

function groupKeyFor(d: DetectedFile): string {
  if (d.detected_format === "ncm") return "ncm";
  // 加密音乐先行分到 musicdecrypt，混合批次里与普通音频分开成组（后端按源类型解析 original）。
  if (d.category === "audio" && isMusicDecryptDetected(d)) return "musicdecrypt";
  switch (d.category) {
    case "document": {
      const e = sourceExtOf(d);
      if (e === "md" || e === "html" || e === "htm") return "document:mdhtml";
      if (e === "docx" || e === "epub") return "document:docxepub";
      return "document:unsupported";
    }
    case "font": return "font";
    case "other": return "other";
    default: return d.category;
  }
}

async function buildRows(paths: string[]): Promise<QuickRow[]> {
  if (!paths.length) return [];
  const detected = await api.detectFiles(paths);
  return detected.map((d) => {
    const key = groupKeyFor(d);
    const def = GROUP_DEFS[key];
    return {
      path: d.path,
      name: baseName(d.path),
      detected: d,
      groupKey: key,
      status: def && def.unsupportedReason ? "unsupported" : "pending",
      outputPath: null,
      error: null,
    } satisfies QuickRow;
  });
}

/** 新批次整表替换（右键一次 = 新上下文），与挂载时的 take_quick_files 幂等。 */
async function applyBatch(batch: QuickBatch) {
  batchErrors.value = batch.errors;
  if (busy.value) stopRequested.value = true;
  msg.value = null;
  try {
    rows.value = await buildRows(batch.files);
    ensureGroupStates();
  } catch (e) {
    err.value = String(e);
  }
}

/** “添加文件”按钮是唯一追加路径，按路径去重后并入现有列表。 */
async function appendPaths(paths: string[]) {
  const existing = new Set(rows.value.map((r) => r.path));
  const fresh = paths.filter((p) => !existing.has(p));
  if (!fresh.length) return;
  try {
    const newRows = await buildRows(fresh);
    rows.value = [...rows.value, ...newRows];
    ensureGroupStates();
  } catch (e) {
    err.value = String(e);
  }
}

async function pickFiles() {
  const sel = await open({ multiple: true });
  if (!sel) return;
  err.value = null;
  await appendPaths(normalizePicked(sel));
}

function removeRow(path: string) {
  if (busy.value) return;
  rows.value = rows.value.filter(
    (r) => !(r.path === path && (r.status === "pending" || r.status === "unsupported")),
  );
}

function paramsFor(row: QuickRow): Record<string, unknown> {
  const s = stateFor(row.groupKey);
  if (
    row.groupKey === "ncm" ||
    row.groupKey === "musicdecrypt" ||
    row.detected.detected_format === "ncm"
  ) {
    // 解密为原始格式不转码，不传码率；target_ext="original" 由 runAll 透传后端。
    return s.target === "original" ? {} : { bitrate_kbps: s.bitrate };
  }
  switch (row.detected.category) {
    case "image": return s.target === "jpg" ? { quality: s.quality } : {};
    case "audio": return s.target === "original" ? {} : { bitrate_kbps: s.bitrate };
    case "video": return { crf: s.crf };
    default: return {};
  }
}

function effectiveAllow(row: QuickRow): boolean {
  return allowOverwrite.value && OVERWRITE_GROUP_KEYS.has(row.groupKey);
}

function stopRemaining() {
  stopRequested.value = true;
}

async function runAll() {
  if (busy.value) return;
  const queue = rows.value.filter((r) => r.status === "pending");
  if (!queue.length) return;
  err.value = null;
  msg.value = null;

  let outDir: string | null = null;
  if (outputMode.value === "folder") {
    const dirRaw = await open({ directory: true, multiple: false });
    if (!dirRaw) return;
    const dir = typeof dirRaw === "string" ? dirRaw : normalizePicked(dirRaw)[0] ?? null;
    if (!dir) return;
    if (dir.startsWith("content://")) {
      // Android 目录选择给的是树 URI，不能当普通路径拼接，退回同目录输出
      err.value = "所选目录无法作为输出文件夹，请改选“原文件所在目录”或换一个普通文件夹。";
      return;
    }
    const stripped = dir.replace(/[\\/]+$/, "");
    // 盘符根目录脱尾斜杠会变成 D:（盘符相对路径），须恢复分隔符
    outDir = /^[A-Za-z]:$/.test(stripped) ? `${stripped}\\` : stripped;
  }

  busy.value = true;
  stopRequested.value = false;
  await api.quickSetBusy(true).catch(() => {});
  let ok = 0;
  let failed = 0;
  let stopped = 0;
  try {
    for (const row of queue) {
      if (stopRequested.value) {
        stopped++;
        continue;
      }
      row.status = "running";
      const s = stateFor(row.groupKey);
      try {
        const done = await api.quickConvertRun(row.path, s.target, paramsFor(row), outDir, effectiveAllow(row));
        if (done.status === "completed") {
          row.status = "done";
          row.outputPath = done.output_path;
          ok++;
          await api.setSetting(`quick:last:${row.groupKey}`, s.target).catch(() => {});
        } else {
          row.status = "failed";
          row.error = done.error_message ?? `转换未完成（状态：${done.status}）`;
          failed++;
        }
      } catch (e) {
        row.status = "failed";
        row.error = String(e);
        failed++;
      }
    }
    const parts = [`完成 ${ok}/${queue.length} 个文件`];
    if (failed) parts.push(`失败 ${failed} 个`);
    if (stopped) parts.push(`已停止剩余 ${stopped} 个`);
    msg.value = parts.join("，");
  } finally {
    busy.value = false;
    await api.quickSetBusy(false).catch(() => {});
  }
}

function parentDir(p: string): string {
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  if (i <= 0) return p;
  const dir = p.slice(0, i);
  // 切片落在盘符根（D:\file 的父目录）时保留分隔符，避免得到盘符相对路径 D:
  return /^[A-Za-z]:$/.test(dir) ? `${dir}\\` : dir;
}

async function openOutputFolder(row: QuickRow) {
  if (!row.outputPath) return;
  // 解压的输出本身就是文件夹，直接打开它；其余打开所在目录
  const target = stateFor(row.groupKey).target === "extract" ? row.outputPath : parentDir(row.outputPath);
  try {
    await openPath(target);
  } catch (e) {
    err.value = String(e);
  }
}

async function confirmClose() {
  if (await askConfirm("转换正在进行，确定要关闭吗？关闭后未完成的转换将被中断。", "关闭确认")) {
    await api.quickForceClose().catch(() => {});
  }
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.tagName === "INPUT" ||
    target.tagName === "SELECT" ||
    target.tagName === "TEXTAREA" ||
    target.isContentEditable
  );
}

async function closeViaWindow() {
  try {
    await getCurrentWindow().close();
  } catch {
    // 非 Tauri 环境（如纯浏览器预览）忽略
  }
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") {
    if (isEditableTarget(e.target)) {
      (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    void closeViaWindow();
    return;
  }
  if (e.key !== "Enter" || e.repeat || e.ctrlKey || e.metaKey || e.altKey) return;
  if (isEditableTarget(e.target) || busy.value) return;
  e.preventDefault();
  void runAll();
}

let unlistenFiles: UnlistenFn | null = null;
let unlistenClose: UnlistenFn | null = null;

onMounted(async () => {
  window.addEventListener("keydown", onKeydown);
  // 先挂事件监听再兜底取数，避免二次唤起批次到达时错过
  try {
    unlistenFiles = await listen<QuickBatch>("quick-convert:files", (e) => {
      void applyBatch(e.payload);
    });
  } catch {
    // 非 Tauri 环境（如纯浏览器预览）忽略
  }
  try {
    unlistenClose = await listen("quick-convert:confirm-close", () => {
      void confirmClose();
    });
  } catch {
    // 非 Tauri 环境忽略
  }
  try {
    const batch = await api.takeQuickFiles();
    if (batch.files.length || batch.errors.length) await applyBatch(batch);
  } catch (e) {
    err.value = String(e);
  }
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeydown);
  unlistenFiles?.();
  unlistenClose?.();
  if (busy.value) void api.quickSetBusy(false).catch(() => {});
});
</script>

<template>
  <PageHeader title="快速转换" description="按识别结果分组选目标格式，转换走现有引擎并写入任务记录" />

  <div v-if="err" class="infobar error" role="alert">{{ err }}</div>
  <div v-if="batchErrors.length" class="infobar warning" role="alert">
    <div v-for="(e, i) in batchErrors" :key="i">{{ e }}</div>
  </div>
  <div v-if="msg" class="infobar success">{{ msg }}</div>

  <div class="toolbar-row">
    <button type="button" class="btn" :disabled="busy" @click="pickFiles">
      <FluentIcon name="folder" :size="15" /> 添加文件
    </button>
    <span class="muted">
      共 {{ rows.length }} 个文件<template v-if="pendingCount"> · 待转换 {{ pendingCount }} 个</template>
    </span>
  </div>

  <div v-if="!rows.length" class="panel muted empty-hint">
    还没有文件。在资源管理器中右键文件选择「使用 FileWorkstation 快速转换...」，或点上方「添加文件」手动加入。
  </div>

  <section v-for="g in groups" :key="g.key" class="panel group-panel" :class="{ unsupported: !!g.def.unsupportedReason }">
    <h3>{{ g.def.title }} <span class="muted">（{{ g.rows.length }} 个）</span></h3>

    <div v-if="g.def.unsupportedReason" class="infobar warning">{{ g.def.unsupportedReason }}</div>

    <template v-else>
      <div class="field-block">
        <label class="f">目标格式（当前：{{ targetLabel(g.key) }}）</label>
        <div class="fmt-group" role="radiogroup" :aria-label="`${g.def.title}目标格式`">
          <button
            v-for="t in g.def.targets"
            :key="t.value"
            type="button"
            class="fmt-btn"
            :class="{ 'is-selected': stateFor(g.key).target === t.value }"
            :aria-checked="stateFor(g.key).target === t.value"
            role="radio"
            :disabled="busy"
            @click="pickTarget(g.key, t.value)"
          >{{ stateFor(g.key).target === t.value ? '✓ ' : '' }}{{ t.label }}</button>
        </div>
      </div>

      <div v-if="g.key === 'image'" class="field-block">
        <label class="f">质量 {{ stateFor(g.key).quality }}（仅 JPG 有效，其他格式会自动忽略）</label>
        <div class="quality-row">
          <input
            class="slider-native" type="range" v-model.number="stateFor(g.key).quality"
            min="1" max="100" step="1" aria-label="JPG 质量"
            :disabled="busy || stateFor(g.key).target !== 'jpg'"
          />
          <input
            class="num-input" type="number" min="1" max="100" v-model.number="stateFor(g.key).quality"
            aria-label="JPG 质量数值" :disabled="busy || stateFor(g.key).target !== 'jpg'"
          />
          <span class="muted">数值越高越清晰、文件越大；90 是照片常用值</span>
        </div>
      </div>

      <div v-else-if="g.key === 'audio' || g.key === 'ncm' || g.key === 'musicdecrypt'" class="field-block">
        <label class="f" v-if="stateFor(g.key).target === 'original'">解密为原始格式，不转码，不需要比特率</label>
        <template v-else>
          <label class="f">比特率 {{ stateFor(g.key).bitrate }} kbps（{{ stateFor(g.key).target !== 'mp3' ? '仅 MP3 有效，其他格式会自动忽略' : '越高越清晰、文件越大；128 是常用值' }}）</label>
          <div class="quality-row">
            <input class="slider-native" type="range" v-model.number="stateFor(g.key).bitrate" min="32" max="320" step="32" aria-label="比特率" :disabled="busy || stateFor(g.key).target !== 'mp3'" />
            <input class="num-input" type="number" min="32" max="320" step="32" v-model.number="stateFor(g.key).bitrate" aria-label="比特率数值" :disabled="busy || stateFor(g.key).target !== 'mp3'" />
            <span class="muted">kbps</span>
          </div>
        </template>
      </div>

      <div v-else-if="g.key === 'video'" class="field-block">
        <label class="f">质量 CRF {{ stateFor(g.key).crf }}（越小越清晰、文件越大；23 为均衡值）</label>
        <div class="quality-row">
          <input class="slider-native" type="range" v-model.number="stateFor(g.key).crf" min="12" max="40" step="1" aria-label="CRF 质量" :disabled="busy" />
          <input class="num-input" type="number" min="12" max="40" v-model.number="stateFor(g.key).crf" aria-label="CRF 数值" :disabled="busy" />
        </div>
      </div>
    </template>

    <table class="tasks file-table" style="margin-top: var(--space-3)">
      <colgroup><col style="width: 34%" /><col style="width: 12%" /><col style="width: 12%" /><col style="width: 26%" /><col style="width: 16%" /></colgroup>
      <thead><tr><th>文件</th><th>识别</th><th>大小</th><th>状态</th><th>操作</th></tr></thead>
      <tbody>
        <tr v-for="row in g.rows" :key="row.path">
          <td>
            <div class="file-name">{{ row.name }}</div>
            <div class="muted file-path">{{ row.path }}</div>
          </td>
          <td>{{ row.detected.detected_format.toUpperCase() }}</td>
          <td>{{ store.fmtBytes(row.detected.size_bytes) }}</td>
          <td>
            <span v-if="row.status === 'pending'" class="muted">待转换</span>
            <span v-else-if="row.status === 'running'">转换中…</span>
            <template v-else-if="row.status === 'done'">
              <span class="status-ok"><FluentIcon name="check-circle" :size="14" /> 已完成</span>
              <div v-if="row.outputPath" class="muted out-path">{{ row.outputPath }}</div>
            </template>
            <template v-else-if="row.status === 'failed'">
              <span class="status-bad"><FluentIcon name="error-circle" :size="14" /> 失败</span>
              <div v-if="row.error" class="row-error">{{ row.error }}</div>
            </template>
            <span v-else class="muted">不支持转换</span>
          </td>
          <td>
            <button
              v-if="row.status === 'pending' || row.status === 'unsupported'"
              type="button" class="btn" :disabled="busy" @click="removeRow(row.path)"
            >移除</button>
            <button
              v-else-if="row.status === 'done' && row.outputPath"
              type="button" class="btn" @click="openOutputFolder(row)"
            ><FluentIcon name="folder" :size="14" /> 打开所在文件夹</button>
          </td>
        </tr>
      </tbody>
    </table>
  </section>

  <section v-if="rows.length" class="panel">
    <h3>输出</h3>
    <div class="field-block">
      <label class="f">输出位置</label>
      <div class="fmt-group" role="radiogroup" aria-label="输出位置">
        <button
          type="button" class="fmt-btn" :class="{ 'is-selected': outputMode === 'same' }"
          :aria-checked="outputMode === 'same'" role="radio" :disabled="busy" @click="outputMode = 'same'"
        >{{ outputMode === 'same' ? '✓ ' : '' }}原文件所在目录</button>
        <button
          type="button" class="fmt-btn" :class="{ 'is-selected': outputMode === 'folder' }"
          :aria-checked="outputMode === 'folder'" role="radio" :disabled="busy" @click="outputMode = 'folder'"
        >{{ outputMode === 'folder' ? '✓ ' : '' }}统一输出文件夹</button>
      </div>
      <span class="muted">{{ outputMode === 'folder' ? '点开始时选一次文件夹，本批文件全部输出到那里' : '输出到每个源文件所在目录，文件名带 _converted 后缀' }}</span>
    </div>

    <div v-if="hasOverwriteCapable" style="margin-top: var(--space-3)">
      <label class="check-row">
        <input
          type="checkbox" :checked="allowOverwrite" :disabled="busy"
          @change="(e: Event) => (allowOverwrite = (e.target as HTMLInputElement).checked)"
        />
        允许覆盖同名输出文件（仅图片 / 音频 / 视频 / 数据 / 网易云音乐生效；关闭时自动编号 _1、_2…）
      </label>
    </div>

    <p class="muted summary-line">
      <template v-if="pendingCount">即将转换 {{ pendingCount }} 个文件</template>
      <template v-else>没有待转换的文件</template>
    </p>

    <div class="row" style="margin-top: var(--space-4); justify-content: flex-end">
      <button v-if="busy" type="button" class="btn" @click="stopRemaining">
        <FluentIcon name="cancel" :size="15" /> 停止剩余
      </button>
      <button type="button" class="btn btn-primary" title="回车开始" :disabled="busy || !pendingCount" @click="runAll">
        <FluentIcon name="play" :size="15" />{{ busy ? "转换中…" : "开始转换" }}
      </button>
    </div>
    <small>运行中点窗口关闭会先确认；单个任务的取消请到任务中心操作。「停止剩余」只停止还没开始的文件。</small>
  </section>
</template>

<style scoped>
.toolbar-row { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; margin-bottom: var(--space-4); }
.file-table { table-layout: fixed; }
.file-table th { white-space: nowrap; }
.file-table td { overflow-wrap: anywhere; vertical-align: top; }
.empty-hint { line-height: 1.6; }
.group-panel { margin-top: var(--space-4); }
.group-panel.unsupported { opacity: .75; }
.file-name { font-weight: var(--weight-semibold); }
.file-path { font-size: 12px; word-break: break-all; }
.out-path { font-size: 12px; word-break: break-all; margin-top: 2px; }
.row-error { color: var(--danger, #c42b1c); font-size: 12px; word-break: break-all; margin-top: 2px; }
.status-ok { display: inline-flex; align-items: center; gap: 4px; color: var(--success, #0f7b0f); font-weight: var(--weight-semibold); }
.status-bad { display: inline-flex; align-items: center; gap: 4px; color: var(--danger, #c42b1c); font-weight: var(--weight-semibold); }
</style>
