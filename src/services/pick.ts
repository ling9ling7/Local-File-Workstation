/**
 * dialog 选择结果归一化（桌面与 Android 在真机上返回形状不同）：
 * - 桌面（Windows/macOS）：open() 返回 string | string[]（真实路径）
 * - Android：dialog 插件返回 { files: ["content://..."] } 对象
 * 统一在这里转成 string[]，content:// 原样交给后端 normalize_input 再转临时文件。
 */
export function normalizePicked(sel: unknown): string[] {
  if (sel == null) return [];
  if (typeof sel === "string") return sel ? [sel] : [];
  if (Array.isArray(sel)) {
    return sel
      .flatMap((s) => normalizePicked(s))
      .filter((s) => s.length > 0);
  }
  if (typeof sel === "object") {
    const o = sel as Record<string, unknown>;
    // Android: { files: [...] }
    if (Array.isArray(o.files)) return normalizePicked(o.files);
    // 某些版本回 { path } / { file }
    for (const k of ["path", "file"] as const) {
      const v = o[k];
      if (typeof v === "string" && v) return [v];
    }
  }
  const s = String(sel);
  return s && s !== "[object Object]" ? [s] : [];
}

/** 保存对话框结果：桌面回路径字符串；Android 回 { file: "content://..." }。 */
export function normalizeSaved(sel: unknown): string | null {
  if (sel == null) return null;
  if (typeof sel === "string") return sel || null;
  if (typeof sel === "object") {
    const o = sel as Record<string, unknown>;
    for (const k of ["file", "path"] as const) {
      const v = o[k];
      if (typeof v === "string" && v) return v;
    }
    if (Array.isArray(o.files) && o.files.length) return normalizePicked(o.files)[0] ?? null;
  }
  return null;
}

/** 是否为需要后端回拷的保存目标（Android content://）。 */
export function isContentUri(s: string): boolean {
  return s.startsWith("content://");
}

/** 列表展示名：取基名；Android 临时名 fw_in_<时间戳>_<原名> 剥前缀显示原名，无原名的旧临时名显示「导入的文件」。 */
export function displayFileName(p: string): string {
  const parts = p.split(/[\\/]/).filter(Boolean);
  const name = parts.length ? parts[parts.length - 1] : p;
  const m = name.match(/^fw_in_\d+_(.+)$/);
  if (m) return m[1];
  return /^fw_in_\d+\./.test(name) ? "导入的文件" : name;
}

/** 是否 Android（与 App.vue / main.ts 同口径的 UA 判断）。 */
export const isAndroidUA = /Android/i.test(navigator.userAgent);
