<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, humanizeError, type DetectedFile, type ExifInfo } from "../services/api";
import { displayFileName, isAndroidUA, normalizePicked, normalizeSaved } from "../services/pick";
import { toastSuccess } from "../services/toast";
import { askConfirm } from "../services/confirm-dialog";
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
const quality = ref(100);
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
const outputMode = ref<"folder" | "perfile">("folder");
const msg = ref<string | null>(null);
const err = ref<string | null>(null);
const dragOver = ref(false);
const lastOutputDir = ref<string | null>(null);
const showAdvanced = computed({
  get: () => !!crop.value || !!width.value || !!height.value || rotateDeg.value !== "0" || flipH.value,
  set: () => {},
});
const advancedOpen = ref(true);

const exif = ref<ExifInfo | null>(null);
const exifBusy = ref(false);
const exifRows = computed<[string, string][]>(() => {
  if (!exif.value) return [];
  const e = exif.value;
  const rows: [string, string][] = [];
  if (e.make) rows.push(["厂商", e.make]);
  if (e.model) rows.push(["型号", e.model]);
  if (e.software) rows.push(["软件", e.software]);
  if (e.datetime_original) rows.push(["拍摄时间", e.datetime_original]);
  if (e.datetime) rows.push(["修改时间", e.datetime]);
  if (e.orientation != null) rows.push(["方向（EXIF Orientation）", String(e.orientation)]);
  if (e.image_width != null) rows.push(["EXIF 记录宽度", `${e.image_width}px`]);
  if (e.image_length != null) rows.push(["EXIF 记录高度", `${e.image_length}px`]);
  return rows;
});

async function viewExif(path: string) {
  exifBusy.value = true;
  exif.value = null;
  err.value = null;
  try {
    exif.value = await api.exifInfo(path);
  } catch (e) {
    err.value = humanizeError(e);
  } finally {
    exifBusy.value = false;
  }
}

function parentDir(p: string): string {
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  if (i <= 0) return p;
  const dir = p.slice(0, i);
  // 切片落在盘符根（D:\file 的父目录）时保留分隔符，避免得到盘符相对路径 D:
  return /^[A-Za-z]:$/.test(dir) ? `${dir}\\` : dir;
}

async function openLastOutputFolder() {
  if (!lastOutputDir.value) return;
  try {
    await openPath(lastOutputDir.value);
  } catch (e) {
    err.value = humanizeError(e);
  }
}

async function importPaths(paths: string[]) {
  if (!paths.length) return;
  lastOutputDir.value = null;
  try {
    files.value = await api.detectFiles(paths);
    // 输出命名用后端实际路径派生（Android 是带原名的临时路径，直接取基名会带 fw_in_ 前缀）
    displayNames.value = files.value.map((f) => displayFileName(f.path));
    msg.value = `已识别 ${files.value.length} 个文件`;
    err.value = null;
    // 选完直接把视线送到设置和开始按钮，不让用户再往下找
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    requestAnimationFrame(() => {
      document.getElementById("settings-panel")?.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "start" });
    });
  } catch (e) {
    err.value = humanizeError(e);
  }
}

async function pick() {
  const sel = await open({
    multiple: true,
    filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"] }],
  });
  if (!sel) return;
  await importPaths(normalizePicked(sel));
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
        if (payload.paths.length) void importPaths(payload.paths);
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
  return askConfirm("输出文件已存在，确定要覆盖吗？", "确认覆盖");
}

function buildParams(): Record<string, unknown> {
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
  return params;
}

async function runAll() {
  if (!files.value.length) return;
  let params: Record<string, unknown>;
  try {
    params = buildParams();
  } catch (e) {
    err.value = humanizeError(e);
    return;
  }
  busy.value = true;
  err.value = null;
  msg.value = null;
  lastOutputDir.value = null;
  const pollTimer = setInterval(() => {
    void store.refreshTasks();
  }, 800);
  let ok = 0;
  let outDir: string | null = null;
  try {
    if (isAndroidUA) {
      // Android 无目录选择器，批量结果固定存到相册目录
      outDir = await api.defaultOutputDir();
    } else if (outputMode.value === "folder") {
      const dirRaw = await open({ directory: true, multiple: false });
      if (!dirRaw) return;
      const dir = typeof dirRaw === "string" ? dirRaw : (normalizePicked(dirRaw)[0] ?? null);
      if (!dir) return;
      if (dir.startsWith("content://")) {
        // Android 目录选择给的是树 URI，不能当普通路径拼接，退回逐个保存
        msg.value = "该选择方式无法批量命名，将改为逐个选择保存位置…";
      } else {
        outDir = dir.replace(/[\\/]+$/, "");
      }
    }
    const total = files.value.length;
    for (let i = 0; i < total; i++) {
      const f = files.value[i];
      const name = displayNames.value[i] ?? f.path;
      msg.value = `正在转换 ${i + 1}/${total}：${name}`;
      let picked: string | null = null;
      let autoUnique = false;
      if (outDir) {
        picked = `${outDir}/${defaultOutput(name)}`;
        autoUnique = true;
      } else {
        picked = normalizeSaved(await save({
          defaultPath: defaultOutput(name),
          filters: [{ name: "图片", extensions: [format.value] }],
        }));
        if (!picked) continue;
      }
      // 批量目录模式：重名由后端编号绕开（不弹覆盖确认）；单独选位置模式保留覆盖确认
      const target = autoUnique ? await api.uniqueOutputPath(picked) : picked;
      const done = await api.convertImage(f.path, target, params).catch(async (e) => {
        if (autoUnique) throw e;
        if (await confirmOverwrite(e)) {
          return api.convertImage(f.path, target as string, { ...params, allow_overwrite: true });
        }
        throw e;
      });
      if (done.status === "completed") {
        ok++;
        lastOutputDir.value = outDir ?? parentDir(picked as string);
      } else err.value = humanizeError(done.error_message ?? "转换失败");
    }
    msg.value = isAndroidUA
      ? `完成 ${ok}/${total} 个文件，已保存到相册`
      : outDir
        ? `完成 ${ok}/${total} 个文件，输出到 ${outDir}`
        : `完成 ${ok}/${total} 个文件`;
    if (ok > 0) toastSuccess(isAndroidUA ? "转换完成，已保存到相册" : `转换完成 ${ok} 个文件`);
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
  <PageHeader title="图片处理" description="批量转换、缩放、裁剪、旋转 — image 引擎静态链接，不联网" style="margin-top: var(--space-2)" />

  <div v-if="err" class="infobar error" role="alert">{{ err }}</div>
  <div v-if="msg" class="infobar success">
    <span>{{ msg }}</span>
    <button v-if="lastOutputDir && !busy && !isAndroidUA" type="button" class="btn" @click="openLastOutputFolder">
      <FluentIcon name="folder" :size="14" /> 打开所在文件夹
    </button>
  </div>

  <div class="dropzone" :class="{ over: dragOver }">
    <FluentIcon name="image" :size="28" />
    <p>把图片拖到这里，或点击选择</p>
    <button type="button" class="btn btn-primary" @click="pick">选择图片文件</button>
  </div>

  <!-- 关键设置前置且常驻：没选文件也能先把格式/质量选好，选完文件直接点开始 -->
  <div id="settings-panel" class="panel settings-first" style="margin-top: var(--space-4)">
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
        </div>
      </div>

      <p class="muted summary-line">{{ files.length ? `即将转换 ${files.length} 个文件 → ` : '还没选文件，先选好格式也可以 → ' }}<strong>{{ format.toUpperCase() }}</strong>{{ format === 'jpg' ? `，质量 ${quality}` : '' }}</p>
      <div v-if="!isAndroidUA" class="field-block">
        <label class="f">输出方式</label>
        <div class="fmt-group" role="radiogroup" aria-label="输出方式">
          <button type="button" class="fmt-btn" :class="{ 'is-selected': outputMode === 'folder' }" :aria-checked="outputMode === 'folder'" role="radio" @click="outputMode = 'folder'">{{ outputMode === 'folder' ? '✓ ' : '' }}统一输出文件夹</button>
          <button type="button" class="fmt-btn" :class="{ 'is-selected': outputMode === 'perfile' }" :aria-checked="outputMode === 'perfile'" role="radio" @click="outputMode = 'perfile'">{{ outputMode === 'perfile' ? '✓ ' : '' }}每个文件单独选位置</button>
        </div>
      </div>
      <div class="row" style="margin-top: var(--space-4); justify-content: flex-end">
        <button type="button" class="btn btn-primary" :disabled="busy || !files.length" @click="runAll">
          <FluentIcon name="play" :size="15" />{{ busy ? "处理中…" : "开始转换" }}
        </button>
      </div>
      <details class="adv-details" :open="advancedOpen || showAdvanced">
        <summary>尺寸 / 裁剪 / 旋转 / 镜像</summary>
        <div class="adv-body">
          <div class="row wrap" style="padding: var(--space-2) 0">
            <label class="field-block" style="margin-top:0">宽度（留空=不变）<input class="input-native" type="number" v-model="width" placeholder="如 800" style="width:100%;max-width:150px" /></label>
            <label class="field-block" style="margin-top:0">高度（留空=不变）<input class="input-native" type="number" v-model="height" placeholder="如 600" style="width:100%;max-width:150px" /></label>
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
          <label class="field-block">裁剪（留空不裁，格式 x,y,宽,高）<input class="input-native" type="text" v-model="crop" placeholder="如 0,0,800,600" style="width:100%;max-width:320px" /></label>
        </div>
      </details>

  </div>

  <div v-if="files.length" style="margin-top: var(--space-4)">
    <div class="panel" style="padding: 0; overflow: hidden">
      <table class="tasks">
        <thead><tr><th>文件</th><th>格式</th><th>大小</th><th>操作</th></tr></thead>
        <tbody>
          <tr v-for="f in files" :key="f.path">
            <td class="path-cell" :title="f.path">{{ displayFileName(f.path) }}</td><td>{{ f.detected_format.toUpperCase() }}</td><td>{{ store.fmtBytes(f.size_bytes) }}</td>
            <td><button type="button" class="btn" :disabled="exifBusy" @click="viewExif(f.path)">{{ exifBusy ? "读取中…" : "查看元数据" }}</button></td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="exif" class="panel" style="margin-top: var(--space-4); padding: 0; overflow: hidden" role="region" aria-label="EXIF 元数据">
      <div style="padding: var(--space-3) var(--space-4) 0">
        <h3 style="margin: 0 0 var(--space-2)">EXIF 元数据</h3>
        <p class="muted" style="margin: 0 0 var(--space-2); word-break: break-all">{{ exif.path }}</p>
      </div>
      <template v-if="exif.has_exif">
        <div v-if="exif.error" class="infobar warning" style="margin: 0 var(--space-4) var(--space-3)">EXIF 解析提示：{{ exif.error }}</div>
        <table v-if="exifRows.length" class="tasks">
          <tbody>
            <tr v-for="[k, v] of exifRows" :key="k"><td style="width: 180px; font-weight: var(--weight-semibold)">{{ k }}</td><td>{{ v }}</td></tr>
          </tbody>
        </table>
        <p v-else class="muted" style="padding: 0 var(--space-4) var(--space-3)">有 EXIF 段，但没有可显示的常用字段。</p>
      </template>
      <p v-else class="muted" style="padding: 0 var(--space-4) var(--space-3)">该文件没有 EXIF 信息（非 JPEG，或 JPEG 无 APP1 段）。</p>
      <p class="muted" style="padding: 0 var(--space-4) var(--space-3); margin: 0">清理：转换为 JPG / PNG 时经像素重新编码，输出不保留 EXIF。</p>
      <div style="height: var(--space-3)"></div>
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
.dropzone p { margin: 0; }
.path-cell { max-width: 320px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
