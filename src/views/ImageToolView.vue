<script setup lang="ts">
import { computed, ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, type DetectedFile } from "../services/api";
import { normalizePicked, normalizeSaved } from "../services/pick";
import { useAppStore } from "../stores/app";
import FluentIcon from "../components/FluentIcon.vue";
import PageHeader from "../components/PageHeader.vue";

const store = useAppStore();
const files = ref<DetectedFile[]>([]);
const displayNames = ref<string[]>([]);
const format = ref("jpg");
const quality = ref(90);
const width = ref("");
const height = ref("");
const rotateDeg = ref("0");
const flipH = ref(false);
const crop = ref("");
const busy = ref(false);
const msg = ref<string | null>(null);
const err = ref<string | null>(null);
const dragOver = ref(false);
const showAdvanced = computed({
  get: () => !!crop.value || !!width.value || !!height.value || rotateDeg.value !== "0" || flipH.value,
  set: () => {},
});
const advancedOpen = ref(false);

async function pick() {
  const sel = await open({
    multiple: true,
    filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"] }],
  });
  if (!sel) return;
  const paths = normalizePicked(sel);
  displayNames.value = paths.map((p) => {
    const parts = p.split(/[\/]/);
    return parts[parts.length - 1] || p;
  });
  try {
    files.value = await api.detectFiles(paths);
    msg.value = `已识别 ${files.value.length} 个文件`;
    err.value = null;
  } catch (e) {
    err.value = String(e);
  }
}

function defaultOutput(displayName: string): string {
  // Android content:// 无文件名时退回 converted；桌面为纯文件名
  const base0 = displayName && !displayName.startsWith("content://") ? displayName : "image";
  const dot = base0.lastIndexOf(".");
  const base = dot > 0 ? base0.slice(0, dot) : base0;
  return `${base}_converted.${format.value}`;
}

async function confirmOverwrite(e: unknown): Promise<boolean> {
  const s = String(e);
  if (!s.includes("overwrite") && !s.includes("覆盖")) return false;
  return window.confirm("输出文件已存在，确定要覆盖吗？");
}

async function runAll() {
  busy.value = true;
  err.value = null;
  msg.value = null;
  let ok = 0;
  try {
    for (const f of files.value) {
      const pickedRaw = await save({
        defaultPath: defaultOutput(displayNames.value[files.value.indexOf(f)] ?? f.path),
        filters: [{ name: "图片", extensions: [format.value] }],
      });
      const picked = normalizeSaved(pickedRaw);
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
      let done = await api.convertImage(f.path, picked, params).catch(async (e) => {
        if (await confirmOverwrite(e)) {
          return api.convertImage(f.path, picked, { ...params, allow_overwrite: true });
        }
        throw e;
      });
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
  <RouterLink to="/category/image" class="back-link"><FluentIcon name="chevron-left" :size="15" /> 返回图片分类</RouterLink>
  <PageHeader title="图片转换" description="批量转换、缩放、裁剪、旋转 — image 引擎静态链接，不联网" style="margin-top: var(--space-2)" />

  <fluent-message-bar v-if="err" intent="error">{{ err }}</fluent-message-bar>
  <fluent-message-bar v-if="msg" intent="success">{{ msg }}</fluent-message-bar>

  <div class="dropzone" :class="{ over: dragOver }" @dragover.prevent="dragOver = true" @dragleave="dragOver = false">
    <FluentIcon name="image" :size="28" />
    <p>把图片拖到这里，或点击选择</p>
    <fluent-button appearance="accent" @click="pick">选择图片文件</fluent-button>
  </div>

  <div v-if="files.length" style="margin-top: var(--space-4)">
    <div class="panel" style="padding: 0; overflow: hidden">
      <table class="tasks">
        <thead><tr><th>文件</th><th>识别格式</th><th>MIME</th><th>依据</th><th>可信度</th><th>大小</th></tr></thead>
        <tbody>
          <tr v-for="f in files" :key="f.path">
            <td class="path-cell">{{ f.path }}</td><td>{{ f.detected_format }}</td><td>{{ f.mime }}</td>
            <td>{{ f.basis }}</td><td>{{ f.confidence }}</td><td>{{ f.size_bytes }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="panel" style="margin-top: var(--space-4)">
      <h3>输出格式</h3>
      <fluent-select v-model="format" aria-label="目标格式">
        <fluent-option value="jpg">JPG</fluent-option>
        <fluent-option value="png">PNG</fluent-option>
        <fluent-option value="webp">WebP</fluent-option>
        <fluent-option value="bmp">BMP</fluent-option>
        <fluent-option value="gif">GIF</fluent-option>
        <fluent-option value="tiff">TIFF</fluent-option>
      </fluent-select>

      <label class="f">质量（仅 JPG，当前 {{ quality }}）</label>
      <fluent-slider v-model="quality" min="1" max="100" step="1" style="max-width: 360px" aria-label="JPG 质量" />

      <fluent-accordion>
        <fluent-accordion-item :open="advancedOpen || showAdvanced">
          <span slot="heading">调整与裁剪（高级）</span>
          <div class="row wrap" style="padding: var(--space-2) 0">
            <fluent-text-field v-model="width" label="宽度（留空=不变）" placeholder="如 800" style="width: 150px" />
            <fluent-text-field v-model="height" label="高度（留空=不变）" placeholder="如 600" style="width: 150px" />
          </div>
          <fluent-select v-model="rotateDeg" label="旋转" aria-label="旋转角度">
            <fluent-option value="0">不旋转</fluent-option>
            <fluent-option value="90">顺时针 90°</fluent-option>
            <fluent-option value="180">180°</fluent-option>
            <fluent-option value="270">顺时针 270°</fluent-option>
          </fluent-select>
          <div style="margin-top: var(--space-3)">
            <fluent-checkbox :checked="flipH" @change="(e: Event) => (flipH = (e.target as HTMLInputElement).checked)">水平镜像</fluent-checkbox>
          </div>
          <fluent-text-field v-model="crop" label="裁剪（留空不裁，格式 x,y,宽,高）" placeholder="如 0,0,800,600" style="width: 320px" />
        </fluent-accordion-item>
      </fluent-accordion>

      <div class="row" style="margin-top: var(--space-4); justify-content: flex-end">
        <fluent-button appearance="accent" :disabled="busy" @click="runAll">
          <FluentIcon name="play" :size="15" slot="start" />{{ busy ? "处理中…" : "开始转换" }}
        </fluent-button>
      </div>
      <small>每个文件会弹出保存对话框；任务记录写入本地数据库，任务中心可查看进度与重试。</small>
    </div>
  </div>
</template>

<style scoped>
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.dropzone { border: 1.5px dashed var(--border-control); border-radius: var(--radius-l); padding: var(--space-6);
  text-align: center; color: var(--text-tertiary); display: flex; flex-direction: column; align-items: center; gap: var(--space-2);
  transition: background var(--motion-fast), border-color var(--motion-fast); }
.dropzone.over { border-color: var(--accent); color: var(--accent); background: var(--accent-subtle); }
.path-cell { max-width: 320px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
