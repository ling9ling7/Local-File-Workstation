<script setup lang="ts">
import { ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, type DetectedFile } from "../services/api";
import { useAppStore } from "../stores/app";

const store = useAppStore();
const files = ref<DetectedFile[]>([]);
const format = ref("jpg");
const quality = ref(90);
const width = ref<string>("");
const height = ref<string>("");
const rotateDeg = ref("0");
const flipH = ref(false);
const crop = ref("");
const busy = ref(false);
const msg = ref<string | null>(null);
const err = ref<string | null>(null);
const dragOver = ref(false);

async function pick() {
  const sel = await open({
    multiple: true,
    filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"] }],
  });
  if (!sel) return;
  const paths = Array.isArray(sel) ? sel : [sel];
  try {
    files.value = await api.detectFiles(paths.map(String));
    msg.value = `已识别 ${files.value.length} 个文件`;
    err.value = null;
  } catch (e) {
    err.value = String(e);
  }
}

function defaultOutput(input: string): string {
  const idx = Math.max(input.lastIndexOf("."), input.lastIndexOf("\\"), input.lastIndexOf("/"));
  const dot = input.lastIndexOf(".");
  const base = dot > idx ? input.slice(0, dot) : input;
  return `${base}_converted.${format.value}`;
}

async function runAll() {
  busy.value = true;
  err.value = null;
  msg.value = null;
  let ok = 0;
  try {
    for (const f of files.value) {
      const picked = await save({
        defaultPath: defaultOutput(f.path),
        filters: [{ name: "图片", extensions: [format.value] }],
      });
      if (!picked) continue;
      const params: Record<string, unknown> = { quality: quality.value, format: format.value };
      if (width.value) params.width = Number(width.value);
      if (height.value) params.height = Number(height.value);
      if (rotateDeg.value !== "0") params.rotate_deg = Number(rotateDeg.value);
      if (flipH.value) params.flip_horizontal = true;
      if (crop.value.trim()) {
        const [cx, cy, cw, ch] = crop.value.split(",").map((s) => Number(s.trim()));
        if ([cx, cy, cw, ch].some((n) => Number.isNaN(n))) throw new Error("裁剪参数格式应为 x,y,w,h");
        params.crop_x = cx; params.crop_y = cy; params.crop_width = cw; params.crop_height = ch;
      }
      const done = await api.convertImage(f.path, picked, params);
      if (done.status === "completed") ok++;
      else err.value = done.error_message ?? "转换失败";
    }
    msg.value = `完成 ${ok}/${files.value.length} 个文件`;
    await store.refreshAll();
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <RouterLink to="/category/image">← 图片分类</RouterLink>
  <h1 style="margin-top: 10px">图片转换</h1>
  <p class="muted">真实引擎：<span class="tag ok">image crate · PNG/JPG/GIF/BMP/WebP/TIFF</span> 静态链接进单 EXE，不联网。</p>

  <div v-if="err" class="err">{{ err }}</div>
  <div v-if="msg" class="panel" style="border-color: var(--accent2); margin-bottom: 12px">{{ msg }}</div>

  <div class="empty" :class="{ over: dragOver }" @dragover.prevent="dragOver = true" @dragleave="dragOver = false">
    <p>把图片拖到这里，或点击选择文件</p>
    <button class="btn" @click="pick">选择图片文件</button>
  </div>

  <div v-if="files.length" style="margin-top: 14px">
    <table class="tasks">
      <thead><tr><th>文件</th><th>识别格式</th><th>MIME</th><th>依据</th><th>可信度</th><th>大小</th></tr></thead>
      <tbody>
        <tr v-for="f in files" :key="f.path">
          <td>{{ f.path }}</td><td>{{ f.detected_format }}</td><td>{{ f.mime }}</td>
          <td>{{ f.basis }}</td><td>{{ f.confidence }}</td><td>{{ f.size_bytes }}</td>
        </tr>
      </tbody>
    </table>

    <div class="panel" style="margin-top: 14px">
      <label class="f">目标格式</label>
      <select v-model="format" class="input" style="max-width: 220px">
        <option value="jpg">JPG</option><option value="png">PNG</option>
        <option value="webp">WebP</option><option value="bmp">BMP</option>
        <option value="gif">GIF</option><option value="tiff">TIFF</option>
      </select>
      <label class="f">质量（仅 JPG，1–100）：{{ quality }}</label>
      <input v-model.number="quality" type="range" min="1" max="100" class="input" style="max-width: 320px" />
      <div class="row" style="margin-top: 10px">
        <div><label class="f">宽度（留空=不变）</label><input v-model="width" class="input" type="number" placeholder="如 800" /></div>
        <div><label class="f">高度（留空=不变）</label><input v-model="height" class="input" type="number" placeholder="如 600" /></div>
      </div>
      <label class="f">旋转</label>
      <select v-model="rotateDeg" class="input" style="max-width: 220px">
        <option value="0">不旋转</option><option value="90">顺时针 90°</option>
        <option value="180">180°</option><option value="270">顺时针 270°</option>
      </select>
      <label class="row" style="margin-top: 10px"><input v-model="flipH" type="checkbox" /> 水平镜像</label>
      <label class="f">裁剪（选填，格式 x,y,宽,高，留空不裁）</label>
      <input v-model="crop" class="input" style="max-width: 320px" placeholder="如 0,0,800,600" />
      <div class="row" style="margin-top: 16px">
        <button class="btn" :disabled="busy" @click="runAll">{{ busy ? "处理中…" : "开始转换" }}</button>
        <small>每个文件会弹出保存对话框；任务记录写入本地数据库。</small>
      </div>
    </div>
  </div>
</template>
