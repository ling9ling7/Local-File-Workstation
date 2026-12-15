export type ToastKind = "success" | "error";
export interface ToastItem { id: number; kind: ToastKind; text: string }

const listeners = new Set<(t: ToastItem) => void>();
let seq = 0;

export function toast(kind: ToastKind, text: string): void {
  const item: ToastItem = { id: ++seq, kind, text };
  listeners.forEach((f) => f(item));
}

export function toastSuccess(text: string): void { toast("success", text); }
export function toastError(text: string): void { toast("error", text); }

export function onToast(f: (t: ToastItem) => void): () => void {
  listeners.add(f);
  return () => { listeners.delete(f); };
}
