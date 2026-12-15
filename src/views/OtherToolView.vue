<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { api, humanizeError, type DetectedFile, type EncodingInfo } from "../services/api";
import { normalizePicked } from "../services/pick";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";
import { useAppStore } from "../stores/app";

const store = useAppStore();

const detected = ref<DetectedFile[]>([]);
const hashes = ref<{ path: string; algo: string; hex: string; size_bytes: number }[]>([]);
const encodings = ref<EncodingInfo[]>([]);

function encodingLabel(e: EncodingInfo): string {
  switch (e.encoding) {
    case "utf-8": return "UTF-8";
    case "utf-8-bom": return "UTF-8（带 BOM）";
    case "utf-16le": return e.bom ? "UTF-16LE" : "UTF-16LE（疑似）";
    case "utf-16be": return e.bom ? "UTF-16BE" : "UTF-16BE（疑似）";
    case "utf-32le": return "UTF-32LE";
    case "utf-32be": return "UTF-32BE";
    case "non-utf8": return "非 UTF-8（疑似 GBK 等）";
    case "empty": return "空文件";
    default: return e.encoding;
  }
}
const algo = ref<string>("");
const err = ref<string | null>(null);
const busy = ref(false);

async function pick(paths?: string[]) {
  if (busy.value) return;
  let picked: string[];
  if (Array.isArray(paths)) {
    picked = paths;
  } else {
    const sel = await open({ multiple: true });
    if (!sel) return;
    picked = normalizePicked(sel);
  }
  const list = [...new Set(picked.filter((p) => p.length > 0))];
  if (!list.length) return;
  busy.value = true;
  err.value = null;
  try {
    detected.value = await api.detectFiles(list);
    hashes.value = await api.hashFiles(list, algo.value || undefined);
    try {
      encodings.value = await api.detectEncoding(list);
    } catch (e) {
      encodings.value = [];
      err.value = `编码检测失败：${humanizeError(e)}`;
    }
  } catch (e) {
    err.value = humanizeError(e);
  } finally {
    busy.value = false;
  }
}

let unlistenDragDrop: (() => void) | undefined;

onMounted(async () => {
  try {
    unlistenDragDrop = await getCurrentWindow().onDragDropEvent((event) => {
      if (event.payload.type === "drop") void pick(event.payload.paths);
    });
  } catch {
    // 非 Tauri 环境（如浏览器调试）无窗口拖放事件，忽略
  }
});

onUnmounted(() => {
  unlistenDragDrop?.();
});
</script>

<template>
  <RouterLink to="/" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回首页</RouterLink>
  <PageHeader title="文件识别、哈希与编码检测" description="签名优先识别 + 流式哈希 + 文本编码检测（大文件只读样本）· 完全离线" style="margin-top: var(--space-2)" />

  <div v-if="err" class="infobar error" role="alert">{{ err }}</div>

  <div class="row wrap" style="margin-bottom: var(--space-4)">
    <label class="field-block" style="margin-top:0">算法
      <select class="select-native" v-model="algo" aria-label="哈希算法">
        <option value="">全部五种</option>
        <option value="md5">MD5</option>
        <option value="sha1">SHA-1</option>
        <option value="sha256">SHA-256</option>
        <option value="sha512">SHA-512</option>
        <option value="blake3">BLAKE3</option>
      </select>
    </label>
    <button type="button" class="btn btn-primary" :disabled="busy" @click="pick()">
      <FluentIcon name="folder" :size="15" />{{ busy ? "计算中…" : "选择文件" }}
    </button>
    <span v-if="busy" class="spin-text">计算中…</span>
  </div>

  <template v-if="detected.length">
    <h2>识别结果</h2>
    <div class="panel" style="padding: 0; overflow: hidden">
      <table class="tasks">
        <thead><tr><th>文件</th><th>格式</th><th>分类</th><th>大小</th></tr></thead>
        <tbody>
          <tr v-for="f in detected" :key="f.path">
            <td class="path-cell">{{ f.path }}</td><td>{{ f.detected_format }}</td><td>{{ f.category }}</td>
            <td>{{ store.fmtBytes(f.size_bytes) }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <h2>编码检测</h2>
    <div class="panel" style="padding: 0; overflow: hidden">
      <table class="tasks">
        <thead><tr><th>文件</th><th>编码</th><th>BOM</th><th>UTF-8 有效</th><th>说明</th></tr></thead>
        <tbody>
          <tr v-for="e in encodings" :key="e.path">
            <td class="path-cell">{{ e.path }}</td>
            <td><span class="tag" :class="e.encoding.startsWith('utf') ? 'ok' : 'warn'">{{ encodingLabel(e) }}</span></td>
            <td>{{ e.bom ?? "无" }}</td>
            <td>{{ e.valid_utf8 ? "是" : "否" }}</td>
            <td class="muted">{{ e.note }}</td>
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
  <div v-else class="empty">选择任意文件，这里用签名识别格式，算哈希并检测文本编码，不上传、不联网。</div>
</template>

<style scoped>
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.path-cell { max-width: 300px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.mono { font-family: var(--font-mono); word-break: break-all; font-size: 12px; }
</style>
