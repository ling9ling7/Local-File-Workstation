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
const formatOptions = [
  { value: "jpg", label: "JPG" },
  { value: "png", label: "PNG" },
  { value: "webp", label: "WebP" },
  { value: "bmp", label: "BMP" },
  { value: "gif", label: "GIF" },
  { value: "tiff", label: "TIFF" },
];
const quality = ref(90);
const width = ref("");
const height = ref("");
const rotateDeg = ref("0");
const flipH = ref(false);
const crop = ref("");
const rotateOptions = [
  { value: "0", label: "不旋转" },
  { value: "90", label: "顺时针 90°" },
  { value: "180", label: "180°" },
  { value: "270", label: "顺时针 270°" },
];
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

  <div v-if="err" class="infobar error" role="alert">{{ err }}</div>
  <div v-if="msg" class="infobar success">{{ msg }}</div>

  <div class="dropzone" :class="{ over: dragOver }" @dragover.prevent="dragOver = true" @dragleave="dragOver = false">
    <FluentIcon name="image" :size="28" />
    <p>把图片拖到这里，或点击选择</p>
    <button type="button" class="btn btn-primary" @click="pick">选择图片文件</button>
  </div>

  <!-- 关键设置前置且常驻：没选文件也能先把格式/质量选好，选完文件直接点开始 -->
  <div class="panel settings-first" style="margin-top: var(--space-4)">
    <h3>转换设置</h3>
      <div class="field-block">
        <label class="f">目标格式（点一个即可，当前：{{ format.toUpperCase() }}）</label>
        <div class="fmt-group" role="radiogroup" aria-label="目标格式">
          <button
            v-for="f in formatOptions"
            :key="f.value"
            type="button"
            class="fmt-btn"
            :class="{ 'is-selected': format === f.value }"
            :aria-checked="format === f.value"
            role="radio"
            @click="format = f.value"
          >{{ format === f.value ? '✓ ' : '' }}{{ f.label }}</button>
        </div>
      </div>
      <div class="field-block">
        <label class="f">质量 {{ quality }}（仅 JPG 有效，其他格式会自动忽略）</label>
        <div class="quality-row">
          <input class="slider-native" type="range" v-model.number="quality" min="1" max="100" step="1" aria-label="JPG 质量" :disabled="format !== 'jpg'" />
          <input class="num-input" type="number" min="1" max="100" v-model.number="quality" :disabled="format !== 'jpg'" aria-label="JPG 质量数值" />
          <span class="muted">数值越高越清晰、文件越大；90 是照片常用值</span>
        </div>
      </div>
      <p class="muted summary-line">{{ files.length ? `即将转换 ${files.length} 个文件 → ` : '还没选文件，先选好格式也可以 → ' }}<strong>{{ format.toUpperCase() }}</strong>{{ format === 'jpg' ? `，质量 ${quality}` : '' }}</p>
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

      <details class="adv-details" :open="advancedOpen || showAdvanced">
        <summary>调整与裁剪（高级）</summary>
        <div class="adv-body">
          <div class="row wrap" style="padding: var(--space-2) 0">
            <label class="field-block" style="margin-top:0">宽度（留空=不变）<input class="input-native" type="number" v-model="width" placeholder="如 800" style="width:150px" /></label>
            <label class="field-block" style="margin-top:0">高度（留空=不变）<input class="input-native" type="number" v-model="height" placeholder="如 600" style="width:150px" /></label>
          </div>
          <div class="field-block">
            <label class="f">旋转（当前：{{ rotateDeg === '0' ? '不旋转' : rotateDeg + '°' }}）</label>
            <div class="fmt-group" role="radiogroup" aria-label="旋转角度">
              <button
                v-for="r in rotateOptions"
                :key="r.value"
                type="button"
                class="fmt-btn"
                :class="{ 'is-selected': rotateDeg === r.value }"
                :aria-checked="rotateDeg === r.value"
                role="radio"
                @click="rotateDeg = r.value"
              >{{ rotateDeg === r.value ? '✓ ' : '' }}{{ r.label }}</button>
            </div>
          </div>
          <div style="margin-top: var(--space-3)">
            <label class="check-row"><input type="checkbox" :checked="flipH" @change="(e: Event) => (flipH = (e.target as HTMLInputElement).checked)" /> 水平镜像</label>
          </div>
          <label class="field-block">裁剪（留空不裁，格式 x,y,宽,高）<input class="input-native" type="text" v-model="crop" placeholder="如 0,0,800,600" style="width:320px" /></label>
        </div>
      </details>

      <div class="row" style="margin-top: var(--space-4); justify-content: flex-end">
        <button type="button" class="btn btn-primary" :disabled="busy || !files.length" @click="runAll">
          <FluentIcon name="play" :size="15" />{{ busy ? "处理中…" : "开始转换" }}
        </button>
      </div>
      <small>每个文件会弹出保存对话框；任务记录写入本地数据库，任务中心可查看进度与重试。</small>
    </div>
  </div>
</template>

<style scoped>
.adv-details { border-top: 1px solid var(--border-subtle); padding-top: var(--space-2); }
.adv-details summary { cursor: pointer; font-weight: var(--weight-semibold); padding: var(--space-2) 0; list-style-position: inside; }
.adv-details summary:hover { color: var(--accent); }
.adv-body { padding: var(--space-2) 0 var(--space-1); }
.back-link { display: inline-flex; align-items: center; gap: 2px; font-size: 13px; }
.dropzone { border: 1.5px dashed var(--border-control); border-radius: var(--radius-l); padding: var(--space-6);
  text-align: center; color: var(--text-tertiary); display: flex; flex-direction: column; align-items: center; gap: var(--space-2);
  transition: background var(--motion-fast), border-color var(--motion-fast); }
.dropzone.over { border-color: var(--accent); color: var(--accent); background: var(--accent-subtle); }
.path-cell { max-width: 320px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
