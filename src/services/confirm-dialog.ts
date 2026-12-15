import { confirm } from "@tauri-apps/plugin-dialog";

/** Tauri WebView2 里浏览器原生 window.confirm 不弹窗、直接返回 false，
 *  所有二次确认统一走官方对话框 API（失败时按取消处理）。 */
export async function askConfirm(
  body: string,
  title = "确认",
  kind: "info" | "warning" | "error" = "warning",
): Promise<boolean> {
  try {
    return await confirm(body, { title, kind, okLabel: "确定", cancelLabel: "取消" });
  } catch {
    return false;
  }
}
