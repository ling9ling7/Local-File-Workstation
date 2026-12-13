<script setup lang="ts">
import { ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type DetectedFile } from "../services/api";

const detected = ref<DetectedFile[]>([]);
const hashes = ref<{ path: string; algo: string; hex: string; size_bytes: number }[]>([]);
const algo = ref<string>("");
const err = ref<string | null>(null);
const busy = ref(false);

async function pick() {
  const sel = await open({ multiple: true });
  if (!sel) return;
  const paths = (Array.isArray(sel) ? sel : [sel]).map(String);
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
  <RouterLink to="/category/other">← 其他工具</RouterLink>
  <h1 style="margin-top: 10px">文件识别与哈希</h1>
  <p class="muted">签名优先识别 + 流式哈希（大文件不进内存）· 完全离线</p>
  <div v-if="err" class="err">{{ err }}</div>

  <div class="row" style="margin: 12px 0">
    <select v-model="algo" class="input" style="max-width: 200px">
      <option value="">全部算法（五种）</option>
      <option value="md5">MD5</option><option value="sha1">SHA-1</option>
      <option value="sha256">SHA-256</option><option value="sha512">SHA-512</option>
      <option value="blake3">BLAKE3</option>
    </select>
    <button class="btn" :disabled="busy" @click="pick">{{ busy ? "计算中…" : "选择文件" }}</button>
  </div>

  <div v-if="detected.length">
    <h2>识别结果</h2>
    <table class="tasks">
      <thead><tr><th>文件</th><th>格式</th><th>分类</th><th>依据</th><th>可信度</th><th>大小</th></tr></thead>
      <tbody>
        <tr v-for="f in detected" :key="f.path">
          <td>{{ f.path }}</td><td>{{ f.detected_format }}</td><td>{{ f.category }}</td>
          <td>{{ f.basis }}</td><td>{{ f.confidence }}</td><td>{{ f.size_bytes }}</td>
        </tr>
      </tbody>
    </table>
    <h2>哈希</h2>
    <table class="tasks">
      <thead><tr><th>文件</th><th>算法</th><th>哈希值</th></tr></thead>
      <tbody>
        <tr v-for="h in hashes" :key="h.path + h.algo">
          <td>{{ h.path }}</td><td>{{ h.algo }}</td>
          <td style="font-family: Consolas, monospace; word-break: break-all">{{ h.hex }}</td>
        </tr>
      </tbody>
    </table>
  </div>
  <div v-else class="empty">选择任意文件，这里用签名识别格式并算哈希，不上传、不联网。</div>
</template>
