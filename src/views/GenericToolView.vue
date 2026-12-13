<script setup lang="ts">
import { computed, ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../services/api";

const props = defineProps<{ kind: "data" | "archive" | "font" | "document" | "workflow" }>();
const busy = ref(false);
const err = ref<string | null>(null);
const msg = ref<string | null>(null);
const files = ref<string[]>([]);
const entries = ref<{ name: string; size: number; is_dir: boolean }[]>([]);
const font = ref<Record<string, unknown> | null>(null);
const report = ref<Record<string, unknown> | null>(null);
const targetFmt = ref("yaml");
const packKind = ref("zip");

const titles: Record<string, { t: string; d: string; engine: string }> = {
  data: { t: "数据转换", d: "JSON / XML / CSV / TSV / YAML 互转 + 校验格式化", engine: "serde_json · yaml_serde · quick-xml · csv" },
  archive: { t: "压缩包", d: "ZIP / TAR / TAR.GZ 创建、查看、解压（防路径穿越与压缩炸弹）", engine: "zip-rs · tar-rs · flate2" },
  font: { t: "字体识别", d: "TTF/OTF/TTC 真解析；WOFF/WOFF2 只识别格式（容器不解析，不伪造字体名）", engine: "ttf-parser" },
  document: { t: "文档转换", d: "MD↔HTML↔TXT、DOCX/EPUB 文本提取（DOC/XLS/PPT 需 LibreOffice，暂不支持）", engine: "pulldown-cmark · htmd · OOXML" },
  workflow: { t: "工作流", d: "识别 → 哈希 → 转换 → 校验 → 报告（批量同规则）", engine: "Core workflow runner" },
};
const meta = computed(() => titles[props.kind]);

async function pick(multiple = true) {
  const sel = await open({ multiple });
  if (!sel) return;
  files.value = (Array.isArray(sel) ? sel : [sel]).map(String);
  err.value = null;
  if (props.kind === "font" && files.value[0]) {
    try { font.value = await api.fontInfo(files.value[0]); } catch (e) { err.value = String(e); }
  }
  if (props.kind === "archive" && files.value[0]) {
    try { entries.value = await api.archiveList(files.value[0]); } catch (e) { err.value = String(e); }
  }
}

async function runConvert() {
  if (!files.value[0]) return;
  const out = await save({ defaultPath: "output." + targetFmt.value });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  try {
    let m = "";
    if (props.kind === "data") m = await api.dataConvert(files.value[0], out);
    else if (props.kind === "document") m = await api.docConvert(files.value[0], out);
    else if (props.kind === "workflow") {
      report.value = await api.workflowRun(files.value[0], out, targetFmt.value);
      m = "工作流完成（见报告）";
    }
    msg.value = m;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runValidate() {
  if (!files.value[0]) return;
  const out = await save({ defaultPath: "formatted.json" });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  try { msg.value = await api.dataValidate(files.value[0], out); }
  catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runExtract() {
  if (!files.value[0]) return;
  const dir = await open({ directory: true, multiple: false });
  if (!dir) return;
  busy.value = true; err.value = null; msg.value = null;
  try {
    const n = await api.archiveExtract(files.value[0], String(dir));
    msg.value = `解压完成：${n} 个文件 → ${dir}`;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runCreate() {
  if (!files.value.length) return;
  const out = await save({ defaultPath: packKind.value === "zip" ? "archive.zip" : packKind.value === "tgz" ? "archive.tar.gz" : "archive.tar" });
  if (!out) return;
  const base = files.value[0].slice(0, Math.max(files.value[0].lastIndexOf("\\"), files.value[0].lastIndexOf("/")) ) || ".";
  busy.value = true; err.value = null; msg.value = null;
  try {
    const n = await api.archiveCreate(files.value, out, base, packKind.value);
    msg.value = `打包完成：${n} 个条目 → ${out}`;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function runIdentify() {
  if (!files.value[0]) return;
  busy.value = true; err.value = null; msg.value = null;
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
</script>

<template>
  <RouterLink :to="`/category/${kind}`">← 返回{{ meta.t }}</RouterLink>
  <h1 style="margin-top: 10px">{{ meta.t }}</h1>
  <p class="muted">{{ meta.d }} · 真实引擎：<span class="tag ok">{{ meta.engine }}</span></p>
  <div v-if="err" class="err">{{ err }}</div>
  <div v-if="msg" class="panel" style="border-color: var(--accent2); margin-bottom: 12px">{{ msg }}</div>

  <div class="panel">
    <template v-if="kind === 'workflow'">
      <div class="row wrap" style="margin-bottom: 10px">
        <span class="muted">预设：</span>
        <button class="tag" @click="targetFmt = 'jpg'">图片→JPG</button>
        <button class="tag" @click="targetFmt = 'mp3'">音频→MP3</button>
        <button class="tag" @click="targetFmt = 'yaml'">数据→YAML</button>
        <button class="tag" @click="targetFmt = 'txt'">文档→TXT</button>
        <button class="tag" @click="targetFmt = 'zip'">打包→ZIP</button>
      </div>
    </template>
    <button class="btn" @click="pick(kind === 'archive' || kind === 'workflow')">选择文件</button>
    <div v-for="f in files" :key="f" class="muted" style="margin-top: 6px">{{ f }}</div>

    <template v-if="kind === 'archive'">
      <div class="row" style="margin-top: 12px">
        <select v-model="packKind" class="input" style="max-width: 160px">
          <option value="zip">ZIP</option><option value="tar">TAR</option><option value="tgz">TAR.GZ</option>
        </select>
        <button class="btn" :disabled="busy || !files.length" @click="runCreate">打包选中文件</button>
        <button class="btn-ghost btn" :disabled="busy || !files.length" @click="runExtract">解压到文件夹</button>
      </div>
      <table v-if="entries.length" class="tasks" style="margin-top: 12px">
        <thead><tr><th>条目</th><th>大小</th><th>目录</th></tr></thead>
        <tbody><tr v-for="e in entries" :key="e.name"><td>{{ e.name }}</td><td>{{ e.size }}</td><td>{{ e.is_dir ? "是" : "" }}</td></tr></tbody>
      </table>
    </template>

    <template v-else-if="kind === 'font'">
      <pre v-if="font" style="white-space: pre-wrap; background: var(--panel2); padding: 10px; border-radius: 8px; margin-top: 12px">{{ JSON.stringify(font, null, 2) }}</pre>
    </template>

    <template v-else>
      <label class="f">目标格式</label>
      <select v-model="targetFmt" class="input" style="max-width: 220px">
        <option v-for="f in fmtOptions[kind] ?? []" :key="f" :value="f">{{ f.toUpperCase() }}</option>
      </select>
      <div class="row" style="margin-top: 12px">
        <button class="btn" :disabled="busy || !files.length" @click="runConvert">开始转换</button>
        <button v-if="kind === 'data'" class="btn-ghost btn" :disabled="busy || !files.length" @click="runValidate">校验并格式化</button>
        <button v-if="kind === 'workflow'" class="btn-ghost btn" :disabled="busy || !files.length" @click="runIdentify">仅识别+哈希</button>
      </div>
      <pre v-if="report" style="white-space: pre-wrap; background: var(--panel2); padding: 10px; border-radius: 8px; margin-top: 12px; font-size: 12px">{{ JSON.stringify(report, null, 2) }}</pre>
    </template>
  </div>
</template>
