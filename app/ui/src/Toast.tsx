import { useEffect, useState } from "react";

export type ToastState = { ok: boolean; title: string; detail?: string; n: number } | null;

/** El resultado de una acción que deja la ventana abierta: `show` lo pone y se retira solo
 * (los errores se quedan más, para leerlos). Cada `show` reinicia el plazo, aunque repita el texto. */
export function useToast() {
  const [toast, setToast] = useState<ToastState>(null);
  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), toast.ok ? 3000 : 5000);
    return () => clearTimeout(t);
  }, [toast]);
  const show = (ok: boolean, title: string, detail?: unknown) =>
    setToast((t) => ({ ok, title, detail: detail === undefined ? undefined : String(detail), n: (t?.n ?? 0) + 1 }));
  return { toast, show, clear: () => setToast(null) };
}

/** La píldora de resultado del pie, como la de Raycast: punto verde o rojo, el título y el detalle atenuado.
 * Va dentro de `footer.actions`, a la izquierda de la píldora de acciones. */
export function Toast({ toast }: { toast: ToastState }) {
  if (!toast) return null;
  return (
    <div key={toast.n} className={toast.ok ? "toast ok" : "toast fail"} role={toast.ok ? "status" : "alert"}>
      <span className="dot" aria-hidden="true" />
      <span className="title">{toast.title}</span>
      {toast.detail && <span className="detail">{toast.detail}</span>}
    </div>
  );
}
