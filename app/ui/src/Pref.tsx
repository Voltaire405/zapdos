import type { ReactNode } from "react";

export function Pref({ label, note, children }: { label: string; note?: ReactNode; children: ReactNode }) {
  return (
    <div className="pref">
      <span className="pref-label">{label}</span>
      <div className="pref-control">
        <div className="pref-row">{children}</div>
        {note && <p className="meta">{note}</p>}
      </div>
    </div>
  );
}
