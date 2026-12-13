<script setup lang="ts">
import { computed, ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../services/api";
import { normalizePicked, normalizeSaved } from "../services/pick";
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

const formats = computed(() =>
  props.kind === "audio"
    ? ["mp3", "aac", "ogg", "opus", "wav", "flac"]
    : ["mp4", "mkv", "mov", "webm", "avi"],
);

async function pick() {
  const sel = await open({ multiple: false });
  if (!sel) return;
  file.value = normalizePicked(sel)[0] ?? null;
  err.value = null;
  info.value = null;
  try {
    info.value = await api.mediaInfo(file.value);
  } catch (e) {
    err.value = String(e);
  }
}

async function confirmOverwrite(e: unknown): Promise<boolean> {
  const s = String(e);
  if (!s.includes("overwrite") && !s.includes("覆盖")) return false;
  return window.confirm("输出文件已存在，确定要覆盖吗？");
}

async function run() {
  if (!file.value) return;
  const out = normalizeSaved(await save({ defaultPath: "output." + format.value }));
  if (!out) return;
  busy.value = true;
  err.value = null;
  msg.value = null;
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
    msg.value = done.status === "completed" ? "转码完成：" + out : `状态：${done.status}`;
    if (done.status !== "completed") err.value = done.error_message ?? "转码失败";
    await store.refreshAll();
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <RouterLink :to="`/category/${kind}`" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回{{ kind === "audio" ? "音频" : "视频" }}分类</RouterLink>
  <PageHeader
    :title="kind === 'audio' ? '音频转换' : '视频转换'"
    description="FFmpeg（BtbN LGPL 构建）· 无 libx264，H.264 走 libopenh264（弱于 x264）· 不联网"
    style="margin-top: var(--space-2)"
  />

  <fluent-message-bar v-if="err" intent="error">{{ err }}</fluent-message-bar>
  <fluent-message-bar v-if="msg" intent="success">{{ msg }}</fluent-message-bar>

  <div class="panel">
    <fluent-button appearance="accent" @click="pick">
      <FluentIcon name="folder" :size="15" slot="start" /> 选择{{ kind === "audio" ? "音频" : "视频" }}文件
    </fluent-button>
    <div v-if="file" class="muted" style="margin-top: var(--space-2); word-break: break-all">{{ file }}</div>
    <fluent-accordion v-if="info" style="margin-top: var(--space-3)">
      <fluent-accordion-item>
        <span slot="heading">媒体信息（ffprobe）</span>
        <pre class="json">{{ JSON.stringify(info, null, 2) }}</pre>
      </fluent-accordion-item>
    </fluent-accordion>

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
        <label class="f">比特率 {{ bitrate }} kbps（越高越清晰、文件越大；128 是语音/音乐常用值）</label>
        <div class="quality-row">
          <fluent-slider v-model="bitrate" min="32" max="320" step="32" style="width: 280px" aria-label="比特率" />
          <input class="num-input" type="number" min="32" max="320" step="32" v-model.number="bitrate" aria-label="比特率数值" />
          <span class="muted">kbps</span>
        </div>
      </div>
      <div class="row wrap" style="margin-top: var(--space-2)">
        <fluent-select v-model="sampleRate" label="采样率" aria-label="采样率">
          <fluent-option value="0">保持原样</fluent-option>
          <fluent-option value="44100">44100 Hz</fluent-option>
          <fluent-option value="48000">48000 Hz</fluent-option>
          <fluent-option value="22050">22050 Hz</fluent-option>
        </fluent-select>
        <fluent-select v-model="channels" label="声道" aria-label="声道数">
          <fluent-option value="0">保持原样</fluent-option>
          <fluent-option value="1">单声道</fluent-option>
          <fluent-option value="2">立体声</fluent-option>
        </fluent-select>
      </div>
    </template>

    <template v-if="kind === 'video'">
      <div style="margin-top: var(--space-3)">
        <fluent-checkbox :checked="extractAudio" @change="(e: Event) => (extractAudio = (e.target as HTMLInputElement).checked)">只提取音频（目标格式请选 mp3/aac 等）</fluent-checkbox>
      </div>
      <fluent-accordion style="margin-top: var(--space-3)">
        <fluent-accordion-item>
          <span slot="heading">画面参数（高级）</span>
          <div class="row wrap">
            <fluent-text-field v-model="width" label="宽度（留空=不变）" placeholder="如 1280" style="width: 150px" />
            <fluent-text-field v-model="height" label="高度（留空=不变）" placeholder="如 720" style="width: 150px" />
          </div>
          <label class="f">质量 CRF {{ crf }}（越小越清晰、越大越省；23 为均衡值）</label>
          <div class="quality-row">
            <fluent-slider v-model="crf" min="12" max="40" step="1" style="width: 280px" aria-label="CRF 质量" />
            <input class="num-input" type="number" min="12" max="40" v-model.number="crf" aria-label="CRF 数值" />
          </div>
        </fluent-accordion-item>
      </fluent-accordion>
    </template>

    <p class="muted summary-line" v-if="file">即将转换所选文件 → <strong>{{ format.toUpperCase() }}</strong><template v-if="kind === 'audio'">，{{ bitrate }} kbps</template><template v-if="kind === 'video' && !extractAudio">，CRF {{ crf }}</template></p>
    <div class="row" style="margin-top: var(--space-4); justify-content: flex-end">
      <fluent-button appearance="accent" :disabled="busy || !file" @click="run">
        <FluentIcon name="play" :size="15" slot="start" />{{ busy ? "转码中…" : "开始转换" }}
      </fluent-button>
    </div>
  </div>
</template>

<style scoped>
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
</style>
