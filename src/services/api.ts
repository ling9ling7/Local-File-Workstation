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

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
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
      { name: "图片处理", desc: "格式转换与质量 · 尺寸/裁剪/旋转/镜像 · EXIF 查看与清理", state: "implemented" },
    ],
  },
  {
    id: "audio", title: "音频", desc: "转码、比特率、音轨", icon: "M6 4v16 M12 4v16 M18 8v8",
    tools: [{ name: "音频处理", desc: "格式转换与比特率 · 音频信息查看", state: "implemented" }],
  },
  {
    id: "video", title: "视频", desc: "转码、压缩、提取音轨", icon: "M4 5h16v14H4z M10 9l5 3-5 3z",
    tools: [{ name: "视频处理", desc: "格式转换与压缩 · 音频提取 · 视频信息查看", state: "implemented" }],
  },
  {
    id: "document", title: "文档", desc: "DOCX / MD / HTML / EPUB", icon: "M7 3h7l4 4v14H7z M14 3v4h4 M10 12h6M10 16h6",
    tools: [{ name: "文档处理", desc: "MD/HTML/TXT 互转 · DOCX/EPUB 提取为 TXT 文本", state: "implemented" }],
  },
  {
    id: "pdf", title: "PDF", desc: "合并、拆分、提取、旋转", icon: "M7 3h7l4 4v14H7z M14 3v4h4 M10 13h5v3h-5z",
    tools: [{ name: "PDF 处理", desc: "信息/合并/按页提取/拆分 · 旋转/重排/文本提取/压缩", state: "implemented" }],
  },
  {
    id: "archive", title: "压缩包", desc: "创建、解压、完整性检查", icon: "M5 8h14v10H5z M5 8l2-3h10l2 3 M12 11v4",
    tools: [{ name: "压缩包处理", desc: "ZIP/TAR/TAR.GZ 创建 · 查看 · 解压", state: "implemented" }],
  },
  {
    id: "data", title: "数据", desc: "JSON / XML / CSV / YAML", icon: "M8 4c-3 2-3 6 0 8 M16 4c3 2 3 6 0 8 M8 20c-3-2-3-6 0-8 M16 20c3-2 3-6 0-8",
    tools: [{ name: "数据处理", desc: "JSON/XML/CSV/TSV/YAML 互转 · 校验与格式化", state: "implemented" }],
  },
  {
    id: "font", title: "字体", desc: "TTF / OTF / WOFF 信息", icon: "M5 5h14 M12 5v14 M8 19h8",
    tools: [{ name: "字体处理", desc: "TTF/OTF/TTC 信息识别（WOFF/WOFF2 只识别格式）", state: "implemented" }],
  },
  {
    id: "other", title: "其他工具", desc: "识别、哈希、编码检测", icon: "M12 4l7 14H5z M12 10v4 M12 17.5v.1",
    tools: [
      { name: "文件识别、哈希与编码检测", desc: "签名识别格式 · MD5/SHA/BLAKE3 哈希 · 文本编码检测", state: "implemented" },
    ],
  },
];

export function stateLabel(_s: CategoryMeta["tools"][number]["state"]): string {
  return "已实现";
}
