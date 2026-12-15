<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, humanizeError } from "../services/api";
import { normalizePicked, normalizeSaved } from "../services/pick";
import { askConfirm } from "../services/confirm-dialog";
import { useAppStore } from "../stores/app";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const props = defineProps<{ kind: "audio" | "video" }>();
const store = useAppStore();
const file = ref<string | null>(null);
const format = ref(props.kind === "audio" ? "mp3" : "mp4");
const bitrate = ref("128");
const sampleRate = ref("0");
const channels = ref("0");
const width = ref("");
const height = ref("");
const crf = ref("23");
const extractAudio = ref(false);
const info = ref<Record<string, unknown> | null>(null);
const busy = ref(false);
const err = ref<string | null>(null);
const msg = ref<string | null>(null);
const dragOver = ref(false);
const lastOutput = ref<string | null>(null);

const formats = computed(() =>
  props.kind === "audio"
    ? ["mp3", "aac", "ogg", "opus", "wav", "flac"]
    : ["mp4", "mkv", "mov", "webm", "avi"],
);

// ffprobe JSON 转成用户可读的几行（原始字段不直接糊到脸上）
const mediaRows = computed<[string, string][]>(() => {
  const rows: [string, string][] = [];
  const raw = info.value as { format?: Record<string, unknown>; streams?: Record<string, unknown>[] } | null;
  if (!raw) return rows;
  const f = raw.format ?? {};
  const str = (v: unknown) => (v == null ? "" : String(v));
  if (str(f.format_name)) rows.push(["容器", str(f.format_name)]);
  if (str(f.duration)) rows.push(["时长", `${Math.round(Number(f.duration))} 秒`]);
  if (str(f.size)) rows.push(["大小", `${(Number(f.size) / 1024).toFixed(0)} KB`]);
  if (str(f.bit_rate)) rows.push(["总比特率", `${Math.round(Number(f.bit_rate) / 1000)} kbps`]);
  for (const s of raw.streams ?? []) {
    const kind = str(s.codec_type) === "video" ? "视频轨" : str(s.codec_type) === "audio" ? "音频轨" : str(s.codec_type);
    const parts = [kind, str(s.codec_name)];
    if (s.width && s.height) parts.push(`${str(s.width)}×${str(s.height)}`);
    if (s.sample_rate) parts.push(`${str(s.sample_rate)} Hz`);
    if (s.channels) parts.push(`${str(s.channels)} 声道`);
    rows.push([kind, parts.slice(1).join(" · ")]);
  }
  return rows;
});

function parentDir(p: string): string {
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  if (i <= 0) return p;
  const dir = p.slice(0, i);
  // 切片落在盘符根（D:\file 的父目录）时保留分隔符，避免得到盘符相对路径 D:
  return /^[A-Za-z]:$/.test(dir) ? `${dir}\\` : dir;
}

async function openLastOutputFolder() {
  if (!lastOutput.value) return;
  try {
    await openPath(parentDir(lastOutput.value));
  } catch (e) {
    err.value = humanizeError(e);
  }
}

async function loadFile(path: string) {
  file.value = path;
  err.value = null;
  info.value = null;
  lastOutput.value = null;
  try {
    info.value = await api.mediaInfo(path);
  } catch (e) {
    err.value = humanizeError(e);
  }
}

async function pick() {
  const sel = await open({ multiple: false });
  if (!sel) return;
  const path = normalizePicked(sel)[0];
  if (!path) return;
  await loadFile(path);
}

// Tauri 窗口级拖放事件：WebView 里 HTML5 dataTransfer 拿不到真实路径，必须用 payload.paths
let unlistenDrag: UnlistenFn | null = null;
onMounted(async () => {
  try {
    unlistenDrag = await getCurrentWindow().onDragDropEvent((event) => {
      const payload = event.payload;
      if (payload.type === "enter" || payload.type === "over") {
        dragOver.value = true;
      } else if (payload.type === "leave") {
        dragOver.value = false;
      } else if (payload.type === "drop") {
        dragOver.value = false;
        const path = payload.paths[0];
        if (path) void loadFile(path);
      }
    });
  } catch {
    // 非 Tauri 环境（如纯浏览器预览）无窗口拖放，忽略
  }
});
onUnmounted(() => {
  unlistenDrag?.();
  unlistenDrag = null;
});

async function confirmOverwrite(e: unknown): Promise<boolean> {
  const s = String(e);
  if (!s.includes("overwrite") && !s.includes("覆盖")) return false;
  return askConfirm("输出文件已存在，确定要覆盖吗？", "确认覆盖");
}

async function run() {
  if (!file.value) return;
  const out = normalizeSaved(await save({ defaultPath: "output." + format.value }));
  if (!out) return;
  busy.value = true;
  err.value = null;
  msg.value = null;
  lastOutput.value = null;
  const pollTimer = setInterval(() => {
    void store.refreshTasks();
  }, 800);
  try {
    const params: Record<string, unknown> = {};
    if (props.kind === "audio") {
      params.bitrate_kbps = Number(bitrate.value);
      if (sampleRate.value !== "0") params.sample_rate = Number(sampleRate.value);
      if (channels.value !== "0") params.channels = Number(channels.value);
    }
    if (props.kind === "video") {
      if (width.value && height.value) {
        params.width = Number(width.value);
        params.height = Number(height.value);
      }
      params.crf = Number(crf.value);
    }
    if (extractAudio.value) params.extract_audio = true;
    const inPath = file.value as string;
    const done = await api.convertMedia(inPath, out as string, params).catch(async (e) => {
      if (await confirmOverwrite(e)) {
        return api.convertMedia(inPath, out as string, { ...params, allow_overwrite: true });
      }
      throw e;
    });
    if (done.status === "completed") lastOutput.value = out as string;
    msg.value = done.status === "completed" ? "转码完成：" + out : `状态：${done.status}`;
    if (done.status !== "completed") err.value = humanizeError(done.error_message ?? "转码失败");
    await store.refreshAll();
  } catch (e) {
    err.value = humanizeError(e);
  } finally {
    clearInterval(pollTimer);
    busy.value = false;
  }
}
</script>

<template>
  <RouterLink to="/" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回首页</RouterLink>
  <PageHeader
    :title="kind === 'audio' ? '音频处理' : '视频处理'"
    description="FFmpeg 转码 · 完全离线（H.264 无 x264，画质略弱）"
    style="margin-top: var(--space-2)"
  />

  <div v-if="err" class="infobar error" role="alert">{{ err }}</div>
  <div v-if="msg" class="infobar success">
    <span>{{ msg }}</span>
    <button v-if="lastOutput && !busy" type="button" class="btn" @click="openLastOutputFolder">
      <FluentIcon name="folder" :size="14" /> 打开所在文件夹
    </button>
  </div>

  <div class="dropzone" :class="{ over: dragOver }">
    <FluentIcon :name="kind === 'audio' ? 'audio' : 'video'" :size="28" />
    <p>把{{ kind === "audio" ? "音频" : "视频" }}拖到这里，或点击选择</p>
    <button type="button" class="btn btn-primary" @click="pick">选择{{ kind === "audio" ? "音频" : "视频" }}文件</button>
  </div>

  <div class="panel" style="margin-top: var(--space-4)">
    <button type="button" class="btn btn-primary" @click="pick">
      <FluentIcon name="folder" :size="15" /> 选择{{ kind === "audio" ? "音频" : "视频" }}文件
    </button>
    <div v-if="file" class="muted" style="margin-top: var(--space-2); word-break: break-all">{{ file }}</div>
    <details v-if="info" class="adv-details" style="margin-top: var(--space-3)">
      <summary>媒体信息</summary>
      <table class="tasks" style="margin-top: var(--space-2)">
        <tbody>
          <tr v-for="([k, v], i) of mediaRows" :key="i"><td style="width: 140px; font-weight: var(--weight-semibold)">{{ k }}</td><td>{{ v }}</td></tr>
        </tbody>
      </table>
      <p v-if="!mediaRows.length" class="muted" style="margin-top: var(--space-2)">未读取到可显示的媒体信息。</p>
    </details>

    <div class="field-block">
      <label class="f">目标格式（点一个即可，当前：{{ format.toUpperCase() }}）</label>
      <div class="fmt-group" role="radiogroup" aria-label="目标格式">
        <button
          v-for="f in formats"
          :key="f"
          type="button"
          class="fmt-btn"
          :class="{ 'is-selected': format === f }"
          :aria-checked="format === f"
          role="radio"
          @click="format = f"
        >{{ format === f ? '✓ ' : '' }}{{ f.toUpperCase() }}</button>
      </div>
    </div>

    <template v-if="kind === 'audio'">
      <div class="field-block">
        <label class="f">比特率 {{ bitrate }} kbps</label>
        <div class="quality-row">
          <input class="slider-native" type="range" v-model.number="bitrate" min="32" max="320" step="32" aria-label="比特率" />
          <input class="num-input" type="number" min="32" max="320" step="32" v-model.number="bitrate" aria-label="比特率数值" />
          <span class="muted">kbps</span>
        </div>
      </div>
      <div class="row wrap" style="margin-top: var(--space-2)">
        <label class="field-block" style="margin-top:0">采样率
          <select class="select-native" v-model="sampleRate" aria-label="采样率">
            <option value="0">保持原样</option>
            <option value="44100">44100 Hz</option>
            <option value="48000">48000 Hz</option>
            <option value="22050">22050 Hz</option>
          </select>
        </label>
        <label class="field-block" style="margin-top:0">声道
          <select class="select-native" v-model="channels" aria-label="声道数">
            <option value="0">保持原样</option>
            <option value="1">单声道</option>
            <option value="2">立体声</option>
          </select>
        </label>
      </div>
    </template>

    <template v-if="kind === 'video'">
      <div style="margin-top: var(--space-3)">
        <label class="check-row"><input type="checkbox" :checked="extractAudio" @change="(e: Event) => (extractAudio = (e.target as HTMLInputElement).checked)" /> 只提取音频（目标格式请选 mp3/aac 等）</label>
      </div>
      <details class="adv-details" style="margin-top: var(--space-3)">
        <summary>画面参数（高级）</summary>
        <div class="adv-body">
          <div class="row wrap">
            <label class="field-block" style="margin-top:0">宽度（留空=不变）<input class="input-native" type="number" v-model="width" placeholder="如 1280" style="width:100%;max-width:150px" /></label>
            <label class="field-block" style="margin-top:0">高度（留空=不变）<input class="input-native" type="number" v-model="height" placeholder="如 720" style="width:100%;max-width:150px" /></label>
          </div>
          <label class="f">质量 CRF {{ crf }}</label>
          <div class="quality-row">
            <input class="slider-native" type="range" v-model.number="crf" min="12" max="40" step="1" aria-label="CRF 质量" />
            <input class="num-input" type="number" min="12" max="40" v-model.number="crf" aria-label="CRF 数值" />
          </div>
        </div>
      </details>
    </template>

    <p class="muted summary-line" v-if="file">即将转换所选文件 → <strong>{{ format.toUpperCase() }}</strong><template v-if="kind === 'audio'">，{{ bitrate }} kbps</template><template v-if="kind === 'video' && !extractAudio">，CRF {{ crf }}</template></p>
    <div class="row" style="margin-top: var(--space-4); justify-content: flex-end">
      <span v-if="!file" class="muted">先选择文件，再点开始转换</span>
      <button type="button" class="btn btn-primary" :disabled="busy || !file" @click="run">
        <FluentIcon name="play" :size="15" />{{ busy ? "转码中…" : "开始转换" }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.adv-details { border-top: 1px solid var(--border-subtle); padding-top: var(--space-2); margin-top: var(--space-3); }
.adv-details summary { cursor: pointer; font-weight: var(--weight-semibold); padding: var(--space-2) 0; list-style-position: inside; }
.adv-details summary:hover { color: var(--accent); }
.adv-body { padding: var(--space-2) 0 var(--space-1); }
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.dropzone { border: 1.5px dashed var(--border-control); border-radius: var(--radius-l); padding: var(--space-6);
  text-align: center; color: var(--text-tertiary); display: flex; flex-direction: column; align-items: center; gap: var(--space-2);
  transition: background var(--motion-fast), border-color var(--motion-fast); }
.dropzone.over { border-color: var(--accent); color: var(--accent); background: var(--accent-subtle); }
.dropzone p { margin: 0; }
</style>
