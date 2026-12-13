<script setup lang="ts">
import { ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../services/api";

const inputs = ref<string[]>([]);
const info = ref<{ pages: number; version: string; title: string | null; author: string | null } | null>(null);
const pagesText = ref("");
const busy = ref(false);
const err = ref<string | null>(null);
const msg = ref<string | null>(null);

async function pick() {
  const sel = await open({ multiple: true, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!sel) return;
  inputs.value = (Array.isArray(sel) ? sel : [sel]).map(String);
  err.value = null;
  if (inputs.value[0]) {
    try { info.value = await api.pdfInfo(inputs.value[0]); } catch (e) { err.value = String(e); }
  }
}

async function merge() {
  const out = await save({ defaultPath: "merged.pdf", filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  try {
    const n = await api.pdfMerge(inputs.value, out);
    msg.value = `合并完成：共 ${n} 页 → ${out}`;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function extract() {
  if (!inputs.value[0]) return;
  const pages = pagesText.value.split(",").map((s) => Number(s.trim())).filter((n) => !Number.isNaN(n) && n > 0);
  const out = await save({ defaultPath: "extracted.pdf", filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!out) return;
  busy.value = true; err.value = null; msg.value = null;
  try {
    const n = await api.pdfExtract(inputs.value[0], out, pages);
    msg.value = `提取完成：${n} 页 → ${out}（页码留空=全部，这里是 ${pages.length ? pages.join(",") : "全部"}）`;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}

async function split() {
  if (!inputs.value[0]) return;
  const dir = await open({ directory: true, multiple: false });
  if (!dir) return;
  busy.value = true; err.value = null; msg.value = null;
  try {
    const files = await api.pdfSplit(inputs.value[0], String(dir));
    msg.value = `拆分完成：${files.length} 个文件已写入 ${dir}`;
  } catch (e) { err.value = String(e); } finally { busy.value = false; }
}
</script>

<template>
  <RouterLink to="/category/pdf">← PDF 分类</RouterLink>
  <h1 style="margin-top: 10px">PDF 处理</h1>
  <p class="muted">真实引擎：<span class="tag ok">lopdf（纯 Rust · MIT）</span> 信息 / 合并 / 按页提取 / 逐页拆分</p>
  <div v-if="err" class="err">{{ err }}</div>
  <div v-if="msg" class="panel" style="border-color: var(--accent2); margin-bottom: 12px">{{ msg }}</div>

  <div class="panel">
    <button class="btn" @click="pick">选择 PDF 文件（可多选用于合并）</button>
    <div v-for="f in inputs" :key="f" class="muted" style="margin-top: 6px">{{ f }}</div>
    <div v-if="info" style="margin-top: 10px">
      <span class="tag ok">共 {{ info.pages }} 页</span>
      <span class="tag">版本 {{ info.version }}</span>
      <span v-if="info.title" class="tag">标题 {{ info.title }}</span>
      <span v-if="info.author" class="tag">作者 {{ info.author }}</span>
    </div>

    <div class="row" style="margin-top: 16px">
      <button class="btn" :disabled="busy || !inputs.length" @click="merge">合并为一个 PDF</button>
    </div>

    <label class="f">提取页码（多个用逗号分隔，如 1,3；留空=全部页）</label>
    <input v-model="pagesText" class="input" style="max-width: 320px" placeholder="1,3" />
    <div class="row" style="margin-top: 10px">
      <button class="btn-ghost btn" :disabled="busy || !inputs.length" @click="extract">提取所选页</button>
      <button class="btn-ghost btn" :disabled="busy || !inputs.length" @click="split">逐页拆分到文件夹</button>
    </div>
  </div>
</template>
