import { invoke } from "@tauri-apps/api/core";

export type Category =
  | "image" | "audio" | "video" | "document" | "pdf"
  | "archive" | "data" | "font" | "other";

export interface DetectedFile {
  path: string;
  extension: string | null;
  detected_format: string;
  mime: string;
  category: Category;
  basis: string;
  confidence: number;
  size_bytes: number;
}

export interface TaskRecord {
  id: string;
  input_path: string;
  output_path: string | null;
  engine: string;
  operation: string;
  category: string;
  params_json: string;
  status: string;
  progress: number;
  error_message: string | null;
  created_at: string;
  started_at: string | null;
  finished_at: string | null;
}

export interface EngineInfo {
  name: string;
  version: string | null;
  available: boolean;
  state: string;
  capabilities: Record<string, boolean>;
  note: string;
}

export interface ExifInfo {
  path: string;
  has_exif: boolean;
  make: string | null;
  model: string | null;
  software: string | null;
  datetime: string | null;
  datetime_original: string | null;
  orientation: number | null;
  image_width: number | null;
  image_length: number | null;
  error: string | null;
}

export interface EncodingInfo {
  path: string;
  size_bytes: number;
  encoding: string;
  bom: string | null;
  valid_utf8: boolean;
  has_nul: boolean;
  sample_bytes: number;
  truncated: boolean;
  note: string;
}

export interface PdfCompressResult {
  pages: number;
  before_bytes: number;
  after_bytes: number;
}

/**
 * 网易云音乐 NCM 解密信息（后端 ncm_info 命令）。
 * 字段名为 serde snake_case，与后端一一对应（inner_format / format_confirmed / duration_ms / size_bytes / has_cover）。
 */
export interface NcmInfo {
  path: string;
  inner_format: "mp3" | "flac" | "m4a" | "wav" | "ogg" | "unknown";
  extension: "mp3" | "flac" | "m4a" | "wav" | "ogg" | "bin";
  format_confirmed: boolean;
  title: string | null;
  artists: string[];
  album: string | null;
  bitrate: number | null;
  duration_ms: number | null;
  size_bytes: number;
  has_cover: boolean;
}

/**
 * QQ / 酷狗 / 酷我加密音乐解密信息（后端 music_decrypt_info 命令）。
 * 字段名为 serde snake_case，与后端一一对应（inner_format / format_confirmed / duration_ms / size_bytes / has_cover）。
 * 元数据缺失时 title/album 为空字符串、bitrate/duration_ms 为 null；note 非空表示需要外部密钥/库。
 */
export interface MusicDecryptInfo {
  platform: "qq" | "kugou" | "kuwo";
  inner_format: "mp3" | "flac" | "m4a" | "wav" | "ogg" | "unknown";
  extension: "mp3" | "flac" | "m4a" | "wav" | "ogg" | "bin";
  format_confirmed: boolean;
  title: string;
  artists: string[];
  album: string;
  bitrate: number | null;
  duration_ms: number | null;
  size_bytes: number;
  has_cover: boolean;
  note: string;
}

/** 快速转换待取批次（冷启动参数 / 二次唤起转发）：文件列表 + 逐条错误（不存在等）。 */
export interface QuickBatch {
  files: string[];
  errors: string[];
}

/** Windows 资源管理器右键集成状态（注册表实读；非 Windows 时 available=false）。 */
export interface ShellStatus {
  available: boolean;
  registered: boolean;
  exe_path: string | null;
  path_valid: boolean;
  extensions: string[];
}

export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  data_dir: string;
  portable: boolean;
  db_path: string;
}

/**
 * 把后端 AppError 的原始前缀（`unsupported format: ...`、`engine error [x]: ...` 等）
 * 转成可直接展示的中文提示，保留前缀后的细节原文；无法识别的错误原样返回。
 */
/** 后端时间戳（ISO UTC）转本地分钟级显示：2026-12-13 15:20。解析失败原样返回。 */
export function formatTime(s: string | null | undefined): string {
  if (!s) return "—";
  const d = new Date(s);
  if (Number.isNaN(d.getTime())) return s;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function humanizeError(e: unknown): string {
  const s = (e instanceof Error ? e.message : String(e ?? "")).trim();
  if (!s) return "操作失败，请重试。";

  // 引擎错误：去掉 `engine error [ffmpeg]:` 脚手架，尾部若命中下面的规则继续递归映射，否则原样保留。
  const engine = s.match(/^engine error\s*\[[^\]]*\]:\s*([\s\S]*)$/i)
    ?? s.match(/^[A-Za-z0-9_.-]+\s*引擎错误[:：]\s*([\s\S]*)$/);
  if (engine) {
    const tail = engine[1].trim();
    return tail ? humanizeError(tail) : "引擎处理失败，请重试。";
  }

  const stripPrefix = (prefix: string): string | null =>
    s.toLowerCase().startsWith(prefix) ? s.slice(prefix.length).trim() : null;
  let tail: string | null;

  if ((tail = stripPrefix("output would overwrite existing file:")) !== null) {
    return `输出文件已存在，已停止以免覆盖${tail ? `：${tail}` : ""}。如需替换原文件，请确认覆盖后重试。`;
  }
  if ((tail = stripPrefix("file not found:")) !== null) {
    return `找不到文件${tail ? `：${tail}` : ""}，请确认文件是否已移动或被删除，然后重新选择。`;
  }
  if ((tail = stripPrefix("task not found:")) !== null) {
    return `找不到该任务${tail ? `：${tail}` : ""}，它可能已被删除。`;
  }
  if ((tail = stripPrefix("unsupported format:")) !== null) {
    if (!tail) return "不支持此文件格式，请换一个受支持的格式。";
    if (tail.includes("不支持")) return tail;
    const arrow = tail.match(/^(.+?)\s*(?:->|→|=>)\s*([\s\S]+)$/);
    if (arrow) return `不支持把 ${arrow[1].trim()} 转成 ${arrow[2].trim()}。`;
    return `不支持此格式：${tail}，请换一个受支持的格式。`;
  }
  if ((tail = stripPrefix("invalid parameter:")) !== null) {
    return `参数设置有误${tail ? `：${tail}` : ""}，请调整后重试。`;
  }
  if ((tail = stripPrefix("io error:")) !== null) {
    if (/no such file|not found|cannot find|找不到/i.test(tail)) {
      return `找不到文件${tail ? `：${tail}` : ""}。请确认文件是否已移动或被删除，然后重新选择。`;
    }
    if (/permission denied|access denied|access is denied|拒绝访问/i.test(tail)) {
      return `没有权限读写文件${tail ? `：${tail}` : ""}。请确认文件未被其他程序占用，并有足够的读写权限。`;
    }
    return `文件读写失败${tail ? `：${tail}` : ""}。请确认文件未被其他程序占用、路径正确，并检查读写权限与磁盘空间是否充足。`;
  }
  if ((tail = stripPrefix("engine missing:")) !== null) {
    return `所需处理引擎不可用${tail ? `：${tail}` : ""}。请重新安装完整版本后重试。`;
  }
  if ((tail = stripPrefix("database error:")) !== null) {
    return `本地数据读写失败${tail ? `：${tail}` : ""}。请重试；如反复出现，请重启应用。`;
  }
  if ((tail = stripPrefix("serialization error:")) !== null) {
    return `数据格式处理失败${tail ? `：${tail}` : ""}，文件内容可能不合规，请检查文件后重试。`;
  }

  const cancelled = s.match(/^(?:task\s+)?cancelled(?:[:：]\s*([\s\S]+))?$/i)
    ?? s.match(/^user cancelled$/i);
  if (cancelled) {
    const detail = cancelled[1]?.trim();
    return `任务已取消${detail ? `：${detail}` : ""}。`;
  }
  if (/overwrite/i.test(s)) {
    return `输出文件已存在，已停止以免覆盖：${s}。如需替换原文件，请确认覆盖后重试。`;
  }
  if (/Folder picker is not implemented/i.test(s)) {
    return "当前平台不支持选择文件夹，已改用默认保存位置。";
  }
  if (/permission denied|access denied|access is denied|拒绝访问/i.test(s)) {
    return `权限不足，无法继续：${s}。请确认文件或目录的读写权限。`;
  }
  return s;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  // Android 默认输出目录（外部 Pictures，免选文件夹）；桌面端不调用
  defaultOutputDir: () => invoke<string>("default_output_dir"),
  // 输出路径唯一化（重名自动加 _1/_2，批量转换不弹覆盖确认）
  uniqueOutputPath: (path: string) => invoke<string>("unique_output_path", { path }),
  listEngines: () => invoke<EngineInfo[]>("list_engines"),
  detectFiles: (paths: string[]) => invoke<DetectedFile[]>("detect_files", { paths }),
  imageInfo: (path: string) =>
    invoke<{ width: number; height: number; color: string; format: string | null }>(
      "image_info_cmd",
      { path },
    ),
  listTasks: (limit = 50) => invoke<TaskRecord[]>("list_tasks", { limit }),
  listHistory: (limit = 50) => invoke<TaskRecord[]>("list_history", { limit }),
  cancelTask: (id: string) => invoke<void>("cancel_task", { id }),
  retryTask: (id: string) => invoke<TaskRecord>("retry_task", { id }),
  convertImage: (input: string, output: string, params: Record<string, unknown>) =>
    invoke<TaskRecord>("convert_image", { input, output, params }),
  convertMedia: (input: string, output: string, params: Record<string, unknown>) =>
    invoke<TaskRecord>("convert_media", { input, output, params }),
  mediaInfo: (path: string) => invoke<Record<string, unknown>>("media_info", { path }),
  ncmInfo: (path: string) => invoke<NcmInfo>("ncm_info", { path }),
  musicDecryptInfo: (path: string) => invoke<MusicDecryptInfo>("music_decrypt_info", { path }),
  pdfInfo: (path: string) => invoke<{ path: string; pages: number; version: string; title: string | null; author: string | null }>("pdf_info", { path }),
  pdfMerge: (inputs: string[], output: string) => invoke<number>("pdf_merge", { inputs, output }),
  pdfExtract: (input: string, output: string, pages: number[]) => invoke<number>("pdf_extract", { input, output, pages }),
  pdfSplit: (input: string, outDir: string) => invoke<string[]>("pdf_split", { input, outDir }),
  pdfRotate: (input: string, output: string, page: number | null, degrees: number) => invoke<number>("pdf_rotate", { input, output, page, degrees }),
  pdfReorder: (input: string, output: string, order: number[]) => invoke<number>("pdf_reorder", { input, output, order }),
  pdfExtractText: (input: string, output: string) => invoke<number>("pdf_extract_text", { input, output }),
  pdfCompress: (input: string, output: string) => invoke<PdfCompressResult>("pdf_compress", { input, output }),
  exifInfo: (path: string) => invoke<ExifInfo>("exif_info_cmd", { path }),
  detectEncoding: (paths: string[]) => invoke<EncodingInfo[]>("detect_encoding", { paths }),
  dataConvert: (input: string, output: string) => invoke<string>("data_convert", { input, output }),
  dataValidate: (input: string, output: string) => invoke<string>("data_validate", { input, output }),
  archiveList: (path: string) => invoke<{ name: string; size: number; is_dir: boolean }[]>("archive_list", { path }),
  archiveExtract: (path: string, dest: string) => invoke<number>("archive_extract", { path, dest }),
  archiveCreate: (inputs: string[], output: string, base: string, kind: string) => invoke<number>("archive_create", { inputs, output, base, kind }),
  fontInfo: (path: string) => invoke<Record<string, unknown>>("font_info", { path }),
  docConvert: (input: string, output: string) => invoke<string>("doc_convert", { input, output }),
  workflowRun: (input: string, output: string | null, targetFormat: string | null) => invoke<Record<string, unknown>>("workflow_run", { input, output, targetFormat }),
  workflowBatch: (inputs: string[], outDir: string, targetFormat: string) => invoke<Record<string, unknown>[]>("workflow_batch", { inputs, outDir, targetFormat }),
  recoverTasks: () => invoke<number>("recover_tasks"),
  exportErrorReport: (path: string) => invoke<string>("export_error_report", { path }),
  hashFiles: (paths: string[], algo?: string) =>
    invoke<{ path: string; algo: string; hex: string; size_bytes: number }[]>("hash_files", { paths, algo }),
  getSetting: (key: string) => invoke<string | null>("get_setting", { key }),
  setSetting: (key: string, value: string) => invoke<void>("set_setting", { key, value }),
  // 快速转换（右键小窗）：统一走后端分类分发 + 任务记录；outDir 为 null 时输出到输入同目录。
  quickConvertRun: (
    input: string,
    targetExt: string,
    params: Record<string, unknown>,
    outDir: string | null,
    allowOverwrite: boolean,
  ) => invoke<TaskRecord>("quick_convert_run", { input, targetExt, params, outDir, allowOverwrite }),
  takeQuickFiles: () => invoke<QuickBatch>("take_quick_files"),
  quickSetBusy: (busy: boolean) => invoke<void>("quick_set_busy", { busy }),
  quickForceClose: () => invoke<void>("quick_force_close"),
  // Windows 右键菜单集成（用户级注册表，需用户在设置页确认后才写）。
  shellStatus: () => invoke<ShellStatus>("shell_integration_status"),
  shellEnable: () => invoke<ShellStatus>("shell_integration_enable"),
  shellDisable: () => invoke<void>("shell_integration_disable"),
};

export interface CategoryMeta {
  id: Category;
  title: string;
  desc: string;
  icon: string;
  // 一个分类只对应一个工具页面，tools 只放一行（名字=页面名，desc=页面包含的能力），
  // 不再把同一个页面的多个区段拆成多个看起来不同的入口。
  tools: { name: string; desc: string; state: "implemented" }[];
}

/** 分类直达其唯一工具页（不再经分类中间页多跳一层）。 */
export function categoryToolPath(id: Category): string {
  switch (id) {
    case "image": return "/tools/image";
    case "audio": return "/tools/audio";
    case "video": return "/tools/video";
    case "pdf": return "/tools/pdf";
    case "other": return "/tools/other";
    default: return `/tools/${id}`;
  }
}

export const CATEGORIES: CategoryMeta[] = [
  {
    id: "image", title: "图片", desc: "转换、缩放、裁剪、旋转", icon: "M4 4h16v16H4z M4 10h16 M10 4v16",
    tools: [
      { name: "图片处理", desc: "转换 · 缩放 · 裁剪 · EXIF", state: "implemented" },
    ],
  },
  {
    id: "audio", title: "音频", desc: "转码、比特率、音轨", icon: "M6 4v16 M12 4v16 M18 8v8",
    tools: [{ name: "音频处理", desc: "转换 · 比特率", state: "implemented" }],
  },
  {
    id: "video", title: "视频", desc: "转码、压缩、提取音轨", icon: "M4 5h16v14H4z M10 9l5 3-5 3z",
    tools: [{ name: "视频处理", desc: "转换 · 提取音轨", state: "implemented" }],
  },
  {
    id: "document", title: "文档", desc: "DOCX / MD / HTML / EPUB", icon: "M7 3h7l4 4v14H7z M14 3v4h4 M10 12h6M10 16h6",
    tools: [{ name: "文档处理", desc: "MD/HTML/TXT · DOCX/EPUB提取", state: "implemented" }],
  },
  {
    id: "pdf", title: "PDF", desc: "合并、拆分、提取、旋转", icon: "M7 3h7l4 4v14H7z M14 3v4h4 M10 13h5v3h-5z",
    tools: [{ name: "PDF 处理", desc: "合并 · 拆分 · 旋转 · 重排", state: "implemented" }],
  },
  {
    id: "archive", title: "压缩包", desc: "创建、解压、完整性检查", icon: "M5 8h14v10H5z M5 8l2-3h10l2 3 M12 11v4",
    tools: [{ name: "压缩包处理", desc: "创建 · 解压 · 查看", state: "implemented" }],
  },
  {
    id: "data", title: "数据", desc: "JSON / XML / CSV / YAML", icon: "M8 4c-3 2-3 6 0 8 M16 4c3 2 3 6 0 8 M8 20c-3-2-3-6 0-8 M16 20c3-2 3-6 0-8",
    tools: [{ name: "数据处理", desc: "JSON · XML · CSV · YAML", state: "implemented" }],
  },
  {
    id: "font", title: "字体", desc: "TTF / OTF / WOFF 信息", icon: "M5 5h14 M12 5v14 M8 19h8",
    tools: [{ name: "字体处理", desc: "TTF/OTF 信息识别", state: "implemented" }],
  },
  {
    id: "other", title: "其他工具", desc: "识别、哈希、编码检测", icon: "M12 4l7 14H5z M12 10v4 M12 17.5v.1",
    tools: [
      { name: "文件识别、哈希与编码检测", desc: "识别 · 哈希 · 编码检测", state: "implemented" },
    ],
  },
];

export function stateLabel(_s: CategoryMeta["tools"][number]["state"]): string {
  return "已实现";
}
