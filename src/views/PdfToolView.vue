<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api } from "../services/api";
import { displayFileName, isAndroidUA, normalizePicked, normalizeSaved } from "../services/pick";
import { toastSuccess } from "../services/toast";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const inputs = ref<string[]>([]);
const info = ref<{ pages: number; version: string; title: string | null; author: string | null } | null>(null);
const pagesText = ref("");
const rotateDeg = ref("90");
const rotatePageText = ref("");
const reorderText = ref("");
const rotateOptions = [
  { value: "0", label: "0°" },
  { value: "90", label: "顺时针 90°" },
  { value: "180", label: "180°" },
  { value: "270", label: "顺时针 270°" },
];

function fmtKb(bytes: number): string {
  return bytes >= 1024 * 1024
    ? `${(bytes / 1024 / 1024).toFixed(2)} MB`
    : `${(bytes / 1024).toFixed(1)} KB`;
}

async function saveOut(defaultPath: string, ext: string): Promise<string | null> {
  const out = await save({ defaultPath, filters: [{ name: ext.toUpperCase(), extensions: [ext] }] });
  return normalizeSaved(out);
}

async function rotate() {
  if (!inputs.value[0]) return;
  const pageText = rotatePageText.value.trim();
  const page = pageText ? Number(pageText) : null;
  if (page != null && (Number.isNaN(page) || page < 1)) { err.value = "旋转页码应为正整数，或留空表示全部页"; return; }
  const out = await saveOut("rotated.pdf", "pdf");
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const n = await api.pdfRotate(inputs.value[0], out, page, Number(rotateDeg.value));
    msg.value = `旋转完成：${n} 页设为 ${rotateDeg.value}° → ${out}`;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function reorder() {
  if (!inputs.value[0]) return;
  const order = reorderText.value.split(",").map((s) => Number(s.trim())).filter((n) => !Number.isNaN(n) && n > 0);
  if (!order.length) { err.value = "先填写重排顺序，如 3,1,2（必须是全部页码的完整排列）"; return; }
  const out = await saveOut("reordered.pdf", "pdf");
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const n = await api.pdfReorder(inputs.value[0], out, order);
    msg.value = `重排完成：共 ${n} 页，顺序 ${order.join(",")} → ${out}`;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function extractText() {
  if (!inputs.value[0]) return;
  const out = await saveOut("extracted.txt", "txt");
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const n = await api.pdfExtractText(inputs.value[0], out);
    msg.value = `文本提取完成：${n} 字节 → ${out}`;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function compress() {
  if (!inputs.value[0]) return;
  const out = await saveOut("compressed.pdf", "pdf");
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const r = await api.pdfCompress(inputs.value[0], out);
    msg.value = `压缩完成：${r.pages} 页，${fmtKb(r.before_bytes)} → ${fmtKb(r.after_bytes)} → ${out}（结构压缩：流压缩+清理无引用对象，不重编码图片）`;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}
const busy = ref(false);
const err = ref<string | null>(null);
const msg = ref<string | null>(null);
const lastOutputPath = ref<string | null>(null);
const lastOutputIsDir = ref(false);

async function refreshInfo() {
  if (inputs.value[0]) {
    try { info.value = await api.pdfInfo(inputs.value[0]); } catch (e) { err.value = String(e); }
  }
}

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

async function pick() {
  const sel = await open({ multiple: true, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!sel) return;
  inputs.value = normalizePicked(sel);
  err.value = null;
  lastOutputPath.value = null;
  lastOutputIsDir.value = false;
  await refreshInfo();
}

async function appendDropped(paths: string[]) {
  const pdfs = paths.filter((p) => /\.pdf$/i.test(p));
  const merged = [...new Set([...inputs.value, ...pdfs])];
  if (merged.length === inputs.value.length) return;
  inputs.value = merged;
  err.value = null;
  lastOutputPath.value = null;
  lastOutputIsDir.value = false;
  await refreshInfo();
}

let unlistenDragDrop: (() => void) | undefined;

onMounted(async () => {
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

async function merge() {
  const out = await save({ defaultPath: "merged.pdf", filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const n = await api.pdfMerge(inputs.value, out);
    msg.value = `合并完成：共 ${n} 页 → ${out}`;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function extract() {
  if (!inputs.value[0]) return;
  const pages = pagesText.value.split(",").map((s) => Number(s.trim())).filter((n) => !Number.isNaN(n) && n > 0);
  const out = await save({ defaultPath: "extracted.pdf", filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const n = await api.pdfExtract(inputs.value[0], out, pages);
    msg.value = `提取完成：${n} 页 → ${out}（页码留空=全部，这里是 ${pages.length ? pages.join(",") : "全部"}）`;
    lastOutputPath.value = out; lastOutputIsDir.value = false;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function split() {
  if (!inputs.value[0]) return;
  const sub = displayFileName(inputs.value[0]).replace(/\.[^.]*$/, "") || "拆分文件";
  const dir = isAndroidUA
    ? `${await api.defaultOutputDir()}/${sub}`
    : await open({ directory: true, multiple: false });
  if (!dir) return;
  busy.value = true; err.value = null; msg.value = null;
  lastOutputPath.value = null; lastOutputIsDir.value = false;
  try {
    const files = await api.pdfSplit(inputs.value[0], String(dir));
    msg.value = isAndroidUA ? `拆分完成：${files.length} 个文件，已保存到相册` : `拆分完成：${files.length} 个文件已写入 ${dir}`;
    toastSuccess(isAndroidUA ? "拆分完成，已保存到相册" : `拆分完成：${files.length} 个文件`);
    lastOutputPath.value = String(dir); lastOutputIsDir.value = true;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}
</script>

<template>
  <RouterLink to="/" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回首页</RouterLink>
  <PageHeader title="PDF 处理" description="信息 / 合并 / 提取 / 拆分 / 旋转 / 重排 / 文本提取 / 压缩 — lopdf 纯 Rust 引擎" style="margin-top: var(--space-2)" />

  <div v-if="err" class="infobar error" role="alert">{{ err }}</div>
  <div v-if="msg" class="infobar success"><span style="flex: 1; min-width: 0">{{ msg }}</span><button v-if="lastOutputPath" type="button" class="btn" @click="openOutputFolder"><FluentIcon name="folder" :size="14" /> 打开所在文件夹</button></div>

  <div class="panel">
    <button type="button" class="btn btn-primary" @click="pick">
      <FluentIcon name="folder" :size="15" /> 选择 PDF（可多选合并）
    </button>
    <div v-for="f in inputs" :key="f" class="muted path-line">{{ f }}</div>
    <div v-if="info" class="row wrap" style="margin-top: var(--space-3)">
      <span class="tag accent">共 {{ info.pages }} 页</span>
      <span class="tag">版本 {{ info.version }}</span>
      <span v-if="info.title" class="tag">标题 {{ info.title }}</span>
      <span v-if="info.author" class="tag">作者 {{ info.author }}</span>
    </div>
  </div>

  <div class="panel" style="margin-top: var(--space-4)">
    <h3>合并</h3>
    <span v-if="!inputs.length" class="muted">先选择 PDF，再合并</span>
    <button type="button" class="btn" :disabled="busy || !inputs.length" @click="merge">合并为一个 PDF</button>
  </div>

  <div class="panel" style="margin-top: var(--space-4)">
    <h3>提取页面</h3>
    <label class="field-block">页码（多个用逗号分隔，留空=全部）<input class="input-native" type="text" v-model="pagesText" placeholder="如 1,3" style="width:100%;max-width:320px" /></label>
    <div class="row wrap" style="margin-top: var(--space-3)">
      <button type="button" class="btn btn-primary" :disabled="busy || !inputs.length" @click="extract">提取所选页</button>
      <button type="button" class="btn" :disabled="busy || !inputs.length" @click="split">逐页拆分到文件夹</button>
    </div>
  </div>

  <div class="panel" style="margin-top: var(--space-4)">
    <h3>页面旋转</h3>
    <div class="field-block">
      <label class="f">旋转角度（点一个即可，当前：{{ rotateDeg }}°）</label>
      <div class="fmt-group" role="radiogroup" aria-label="旋转角度">
        <button
          v-for="r in rotateOptions"
          :key="r.value"
          type="button"
          class="fmt-btn"
          :class="{ 'is-selected': rotateDeg === r.value }"
          :aria-checked="rotateDeg === r.value"
          role="radio"
          @click="rotateDeg = r.value"
        >{{ rotateDeg === r.value ? '✓ ' : '' }}{{ r.label }}</button>
      </div>
    </div>
    <label class="field-block">页码（留空=全部页）<input class="input-native" type="number" min="1" v-model="rotatePageText" placeholder="留空表示全部页" style="width:200px" /></label>
    <div class="row wrap" style="margin-top: var(--space-3)">
      <button type="button" class="btn btn-primary" :disabled="busy || !inputs.length" @click="rotate">旋转并另存 PDF</button>
    </div>
  </div>

  <div class="panel" style="margin-top: var(--space-4)">
    <h3>页面重排</h3>
    <label class="field-block">新顺序（逗号分隔，必须是全部页码的完整排列，不缺页、不重复{{ info ? `，共 ${info.pages} 页` : '' }}）<input class="input-native" type="text" v-model="reorderText" placeholder="如 3,1,2" style="width:100%;max-width:320px" /></label>
    <div class="row wrap" style="margin-top: var(--space-3)">
      <button type="button" class="btn btn-primary" :disabled="busy || !inputs.length || !reorderText.trim()" @click="reorder">按新顺序另存 PDF</button>
    </div>
  </div>

  <div class="panel" style="margin-top: var(--space-4)">
    <h3>文本提取与压缩</h3>
    <div class="row wrap" style="margin-top: var(--space-3)">
      <button type="button" class="btn btn-primary" :disabled="busy || !inputs.length" @click="extractText">提取全部文本（.txt）</button>
      <button type="button" class="btn" :disabled="busy || !inputs.length" @click="compress">压缩并另存 PDF</button>
    </div>
    <p class="muted" style="margin-top: var(--space-2)">扫描版 PDF 提取不到文本会报错；压缩不重编码图片。</p>
  </div>
</template>

<style scoped>
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.path-line { margin-top: 6px; word-break: break-all; }
</style>
