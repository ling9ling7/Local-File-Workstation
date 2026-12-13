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
};

export interface CategoryMeta {
  id: Category;
  title: string;
  desc: string;
  icon: string;
  tools: { name: string; state: "implemented" | "planned" | "engine_missing" | "license" }[];
}

const planned = (name: string) => ({ name, state: "planned" as const });

export const CATEGORIES: CategoryMeta[] = [
  {
    id: "image", title: "图片", desc: "转换、压缩、缩放、元数据", icon: "M4 4h16v16H4z M4 10h16 M10 4v16",
    tools: [
      { name: "图片格式转换", state: "implemented" },
      { name: "图片尺寸调整", state: "implemented" },
      { name: "图片信息查看", state: "implemented" },
      planned("图片压缩（质量控制）"),
      planned("裁剪 / 元数据清理"),
      planned("HEIC / AVIF（需额外引擎）"),
    ],
  },
  {
    id: "audio", title: "音频", desc: "转码、比特率、音轨", icon: "M6 4v16 M12 4v16 M18 8v8",
    tools: [{ name: "音频转换", state: "implemented" }, { name: "音频信息查看", state: "implemented" }],
  },
  {
    id: "video", title: "视频", desc: "转码、压缩、提取音轨", icon: "M4 5h16v14H4z M10 9l5 3-5 3z",
    tools: [{ name: "视频转换", state: "implemented" }, { name: "音频提取", state: "implemented" }, { name: "视频信息查看", state: "implemented" }],
  },
  {
    id: "document", title: "文档", desc: "DOCX / MD / HTML / EPUB", icon: "M7 3h7l4 4v14H7z M14 3v4h4 M10 12h6M10 16h6",
    tools: [{ name: "MD/HTML/TXT 互转", state: "implemented" }, { name: "DOCX/EPUB 文本提取", state: "implemented" }, planned("DOC/XLS/PPT（需 LibreOffice）")],
  },
  {
    id: "pdf", title: "PDF", desc: "合并、拆分、提取、旋转", icon: "M7 3h7l4 4v14H7z M14 3v4h4 M10 13h5v3h-5z",
    tools: [{ name: "PDF 信息/合并/提取/拆分", state: "implemented" }, planned("文本提取"), planned("页面旋转/重排"), planned("PDF 压缩")],
  },
  {
    id: "archive", title: "压缩包", desc: "创建、解压、完整性检查", icon: "M5 8h14v10H5z M5 8l2-3h10l2 3 M12 11v4",
    tools: [{ name: "创建/解压/查看", state: "implemented" }, { name: "RAR 解压", state: "license" }],
  },
  {
    id: "data", title: "数据", desc: "JSON / XML / CSV / YAML", icon: "M8 4c-3 2-3 6 0 8 M16 4c3 2 3 6 0 8 M8 20c-3-2-3-6 0-8 M16 20c3-2 3-6 0-8",
    tools: [{ name: "格式转换", state: "implemented" }, { name: "校验与格式化", state: "implemented" }],
  },
  {
    id: "font", title: "字体", desc: "TTF / OTF / WOFF 信息", icon: "M5 5h14 M12 5v14 M8 19h8",
    tools: [{ name: "字体信息识别", state: "implemented" }, { name: "字体转换（WOFF2 需转码引擎）", state: "planned" }],
  },
  {
    id: "other", title: "其他工具", desc: "识别、哈希、编码检测", icon: "M12 4l7 14H5z M12 10v4 M12 17.5v.1",
    tools: [
      { name: "文件识别", state: "implemented" },
      { name: "哈希计算（MD5/SHA/BLAKE3）", state: "implemented" },
      planned("编码检测"),
    ],
  },
];

export function stateLabel(s: CategoryMeta["tools"][number]["state"]): string {
  switch (s) {
    case "implemented": return "已实现";
    case "engine_missing": return "引擎待接入";
    case "license": return "许可证限制";
    default: return "开发中";
  }
}
