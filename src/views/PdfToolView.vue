<script setup lang="ts">
import { ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../services/api";
import { normalizePicked } from "../services/pick";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const inputs = ref<string[]>([]);
const info = ref<{ pages: number; version: string; title: string | null; author: string | null } | null>(null);
const pagesText = ref("");
const busy = ref(false);
const err = ref<string | null>(null);
const msg = ref<string | null>(null);

async function pick() {
  const sel = await open({ multiple: true, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!sel) return;
  inputs.value = normalizePicked(sel);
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
  <RouterLink to="/category/pdf" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回 PDF 分类</RouterLink>
  <PageHeader title="PDF 处理" description="信息 / 合并 / 按页提取 / 逐页拆分 — lopdf 纯 Rust 引擎" style="margin-top: var(--space-2)" />

  <fluent-message-bar v-if="err" intent="error">{{ err }}</fluent-message-bar>
  <fluent-message-bar v-if="msg" intent="success">{{ msg }}</fluent-message-bar>

  <div class="panel">
    <fluent-button appearance="accent" @click="pick">
      <FluentIcon name="folder" :size="15" slot="start" /> 选择 PDF（可多选合并）
    </fluent-button>
    <div v-for="f in inputs" :key="f" class="muted path-line">{{ f }}</div>
    <div v-if="info" class="row wrap" style="margin-top: var(--space-3)">
      <fluent-badge appearance="accent">共 {{ info.pages }} 页</fluent-badge>
      <fluent-badge>版本 {{ info.version }}</fluent-badge>
      <fluent-badge v-if="info.title">标题 {{ info.title }}</fluent-badge>
      <fluent-badge v-if="info.author">作者 {{ info.author }}</fluent-badge>
    </div>

    <h3 style="margin-top: var(--space-4)">合并</h3>
    <fluent-button :disabled="busy || !inputs.length" @click="merge">合并为一个 PDF</fluent-button>

    <h3 style="margin-top: var(--space-4)">提取页面</h3>
    <fluent-text-field v-model="pagesText" label="页码（多个用逗号分隔，留空=全部）" placeholder="如 1,3" style="width: 320px" />
    <div class="row wrap" style="margin-top: var(--space-3)">
      <fluent-button appearance="accent" :disabled="busy || !inputs.length" @click="extract">提取所选页</fluent-button>
      <fluent-button :disabled="busy || !inputs.length" @click="split">逐页拆分到文件夹</fluent-button>
    </div>
  </div>
</template>

<style scoped>
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.path-line { margin-top: 6px; word-break: break-all; }
</style>
