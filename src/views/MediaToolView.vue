<script setup lang="ts">
import { computed, ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../services/api";
import { useAppStore } from "../stores/app";

const props = defineProps<{ kind: "audio" | "video" }>();
const store = useAppStore();
const file = ref<string | null>(null);
const format = ref(props.kind === "audio" ? "mp3" : "mp4");
const bitrate = ref("128");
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
  file.value = String(sel);
  err.value = null;
  info.value = null;
  try {
    info.value = await api.mediaInfo(file.value);
  } catch (e) {
    err.value = String(e);
  }
}

async function run() {
  if (!file.value) return;
  const out = await save({ defaultPath: "output." + format.value });
  if (!out) return;
  busy.value = true;
  err.value = null;
  msg.value = null;
  try {
    const params: Record<string, unknown> = {};
    if (props.kind === "audio") params.bitrate_kbps = Number(bitrate.value);
    if (extractAudio.value) params.extract_audio = true;
    const done = await api.convertMedia(file.value, out, params);
    msg.value = done.status === "completed" ? "转码完成" : `状态：${done.status} ${done.error_message ?? ""}`;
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
  <RouterLink :to="`/category/${kind}`">← 返回{{ kind === "audio" ? "音频" : "视频" }}分类</RouterLink>
  <h1 style="margin-top: 10px">{{ kind === "audio" ? "音频转换" : "视频转换" }}</h1>
  <p class="muted">
    真实引擎：<span class="tag ok">FFmpeg (BtbN LGPL 构建)</span>
    无 libx264：H.264 走 libopenh264（质量弱于 x264，此限制如实标注）· 不联网下载引擎
  </p>
  <div v-if="err" class="err">{{ err }}</div>
  <div v-if="msg" class="panel" style="border-color: var(--accent2); margin-bottom: 12px">{{ msg }}</div>

  <div class="panel">
    <button class="btn" @click="pick">选择{{ kind === "audio" ? "音频" : "视频" }}文件</button>
    <div v-if="file" class="muted" style="margin-top: 8px">{{ file }}</div>
    <pre v-if="info" style="white-space: pre-wrap; font-size: 12px; background: var(--panel2); padding: 10px; border-radius: 8px; overflow: auto; max-height: 260px">{{ JSON.stringify(info, null, 2) }}</pre>

    <label class="f">目标格式</label>
    <select v-model="format" class="input" style="max-width: 220px">
      <option v-for="f in formats" :key="f" :value="f">{{ f.toUpperCase() }}</option>
    </select>
    <template v-if="kind === 'audio'">
      <label class="f">比特率 kbps</label>
      <input v-model="bitrate" class="input" style="max-width: 180px" type="number" />
    </template>
    <template v-if="kind === 'video'">
      <label class="row" style="margin-top: 10px"><input v-model="extractAudio" type="checkbox" /> 只提取音频（目标格式选 mp3/aac 等）</label>
    </template>
    <div class="row" style="margin-top: 14px">
      <button class="btn" :disabled="busy || !file" @click="run">{{ busy ? "转码中…" : "开始转换" }}</button>
    </div>
  </div>
</template>
