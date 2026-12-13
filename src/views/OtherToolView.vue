<script setup lang="ts">
import { ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type DetectedFile } from "../services/api";
import { normalizePicked } from "../services/pick";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const detected = ref<DetectedFile[]>([]);
const hashes = ref<{ path: string; algo: string; hex: string; size_bytes: number }[]>([]);
const algo = ref<string>("");
const err = ref<string | null>(null);
const busy = ref(false);

async function pick() {
  const sel = await open({ multiple: true });
  if (!sel) return;
  const paths = normalizePicked(sel);
  busy.value = true;
  err.value = null;
  try {
    detected.value = await api.detectFiles(paths);
    hashes.value = await api.hashFiles(paths, algo.value || undefined);
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <RouterLink to="/category/other" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回其他工具</RouterLink>
  <PageHeader title="文件识别与哈希" description="签名优先识别 + 流式哈希（大文件不进内存）· 完全离线" style="margin-top: var(--space-2)" />

  <fluent-message-bar v-if="err" intent="error">{{ err }}</fluent-message-bar>

  <div class="row wrap" style="margin-bottom: var(--space-4)">
    <fluent-select v-model="algo" label="算法" aria-label="哈希算法">
      <fluent-option value="">全部五种</fluent-option>
      <fluent-option value="md5">MD5</fluent-option>
      <fluent-option value="sha1">SHA-1</fluent-option>
      <fluent-option value="sha256">SHA-256</fluent-option>
      <fluent-option value="sha512">SHA-512</fluent-option>
      <fluent-option value="blake3">BLAKE3</fluent-option>
    </fluent-select>
    <fluent-button appearance="accent" :disabled="busy" @click="pick">
      <FluentIcon name="folder" :size="15" slot="start" />{{ busy ? "计算中…" : "选择文件" }}
    </fluent-button>
    <fluent-spinner v-if="busy" size="small" aria-label="计算中" />
  </div>

  <template v-if="detected.length">
    <h2>识别结果</h2>
    <div class="panel" style="padding: 0; overflow: hidden">
      <table class="tasks">
        <thead><tr><th>文件</th><th>格式</th><th>分类</th><th>依据</th><th>可信度</th><th>大小</th></tr></thead>
        <tbody>
          <tr v-for="f in detected" :key="f.path">
            <td class="path-cell">{{ f.path }}</td><td>{{ f.detected_format }}</td><td>{{ f.category }}</td>
            <td>{{ f.basis }}</td><td>{{ f.confidence }}</td><td>{{ f.size_bytes }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <h2>哈希</h2>
    <div class="panel" style="padding: 0; overflow: hidden">
      <table class="tasks">
        <thead><tr><th>文件</th><th>算法</th><th>哈希值</th></tr></thead>
        <tbody>
          <tr v-for="h in hashes" :key="h.path + h.algo">
            <td class="path-cell">{{ h.path }}</td><td>{{ h.algo }}</td>
            <td class="mono">{{ h.hex }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </template>
  <div v-else class="empty">选择任意文件，这里用签名识别格式并算哈希，不上传、不联网。</div>
</template>

<style scoped>
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.path-cell { max-width: 300px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.mono { font-family: var(--font-mono); word-break: break-all; font-size: 12px; }
</style>
