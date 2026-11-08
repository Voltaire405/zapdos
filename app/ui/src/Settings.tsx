import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Shortcuts } from "./Shortcuts";

type Timings = { restore_delay_ms: number; connect_s: number; idle_s: number };
type Model = { id: string; name: string };
/** Lo que manda Rust: de la key solo si existe, nunca su valor. */
type View = {
  account: string;
  has_key: boolean;
  models: Model[];
  default_model: string;
  config_path: string;
  settings: Timings;
  trusted: boolean;
  visible: boolean;
  autostart: boolean;
};

const scrollTo = (section: string) => section && document.getElementById(section)?.scrollIntoView();

/** IA: la key de Anthropic (se comprueba al guardar) y el modelo predeterminado. */
function Ai({ view, reload }: { view: View; reload: () => void }) {
  const [key, setKey] = useState("");
  const [msg, setMsg] = useState("");
  const save = () => (
    setMsg("Comprobando…"),
    invoke<string>("save_key", { key }).then(
      (m) => (setKey(""), setMsg(m), reload()),
      (e) => setMsg(String(e)),
    )
  );
  const remove = () => invoke("delete_key").then(() => (setMsg("Key borrada"), reload()), (e) => setMsg(String(e)));
  const setModel = (model: string) =>
    invoke("save_default_model", { model }).then(() => (setMsg(""), reload()), (e) => setMsg(String(e)));
  return (
    <>
      <div>
        <strong>Key de Anthropic</strong> <span className="badge">{view.has_key ? "Guardada" : "Sin key"}</span>
      </div>
      <div className="row">
        <input
          type="password"
          autoComplete="off"
          placeholder={view.has_key ? "Pega una key nueva para reemplazarla" : "Pega tu key (sk-ant-…)"}
          value={key}
          onChange={(e) => setKey(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && key.trim() && save()}
        />
        <button disabled={!key.trim()} onClick={save}>Guardar</button>
        {view.has_key && <button onClick={remove}>Borrar</button>}
      </div>
      {msg && <p className="meta">{msg}</p>}
      <label>
        Modelo predeterminado{" "}
        <select value={view.default_model} onChange={(e) => setModel(e.target.value)}>
          {view.models.map((m) => (
            <option key={m.id} value={m.id}>{m.name}</option>
          ))}
        </select>
      </label>
      <p className="meta">La key se guarda en el llavero del sistema (service «zapdos», account «{view.account}»).</p>
    </>
  );
}

/** Ventana de Ajustes (`index.html#settings:<sección>`). */
export function Settings() {
  const [view, setView] = useState<View>();
  const [t, setT] = useState<Timings>();
  const [saved, setSaved] = useState("");
  const [generalMsg, setGeneralMsg] = useState("");
  const reload = useCallback(() => {
    invoke<View>("settings_state").then((v) => (setView(v), setT(v.settings)));
  }, []);
  useEffect(() => {
    reload();
    const first = location.hash.split(":")[1] ?? "";
    setTimeout(() => scrollTo(first), 100);
    const unlisten = listen<string>("settings://open", (e) => (reload(), scrollTo(e.payload)));
    // Sin semáforo: Esc o ⌘W cierran. El grabador de atajos se queda sus teclas (preventDefault).
    const onKey = (e: KeyboardEvent) => {
      const plain = !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey;
      if (!e.defaultPrevented && ((e.key === "Escape" && plain) || (e.key === "w" && e.metaKey))) {
        e.preventDefault();
        getCurrentWindow().close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => (window.removeEventListener("keydown", onKey), void unlisten.then((f) => f()));
  }, [reload]);
  if (!view || !t) return null;
  const num = (k: keyof Timings) => (e: React.ChangeEvent<HTMLInputElement>) => setT({ ...t, [k]: Number(e.target.value) });
  const saveTimings = () =>
    invoke<Timings>("save_settings", { settings: t }).then((s) => (setT(s), setSaved("Guardado: se aplica a la siguiente invocación")));

  // Se aplican al instante; el estado mostrado es siempre el que devuelve Rust.
  const setVisible = (visible: boolean) =>
    invoke("set_menu_bar_visible", { visible }).then(() => (setGeneralMsg(""), reload()), (e) => setGeneralMsg(String(e)));
  const setAutostart = (on: boolean) => invoke("set_autostart", { on }).then(reload);

  return (
    <div className="settings">
      {/* Sin barra de título visible: esta franja arrastra la ventana. */}
      <div className="titlebar" data-tauri-drag-region />
      <section id="general">
        <h2>General</h2>
        <label className="toggle">
          Mostrar en la barra de menús
          <input type="checkbox" checked={view.visible} onChange={(e) => setVisible(e.target.checked)} />
        </label>
        <p className="meta">Con un aviso pendiente, el icono se muestra igualmente.</p>
        <label className="toggle">
          Iniciar con la sesión
          <input type="checkbox" checked={view.autostart} onChange={(e) => setAutostart(e.target.checked)} />
        </label>
        {generalMsg && <p className="meta">{generalMsg}</p>}
      </section>
      <section id="permisos">
        <h2>Permiso de Accesibilidad</h2>
        {view.trusted ? (
          <p>Concedido.</p>
        ) : (
          <>
            <p>Zapdos necesita Accesibilidad para leer la selección y pegar el resultado. Actívalo para «Zapdos» en Privacidad y seguridad → Accesibilidad.</p>
            <button onClick={() => invoke("open_accessibility")}>Abrir Ajustes del Sistema</button>
          </>
        )}
      </section>
      <section id="ia">
        <h2>IA</h2>
        <Ai view={view} reload={reload} />
      </section>
      <section id="atajos">
        <h2>Atajos</h2>
        <Shortcuts />
      </section>
      <section id="comandos">
        <h2>commands.toml</h2>
        <p className="meta">{view.config_path}</p>
        <button onClick={() => invoke("open_config")}>Abrir en editor</button>
      </section>
      <section id="tiempos">
        <h2>Tiempos</h2>
        <label>Restaurar el clipboard tras pegar (ms) <input type="number" min={0} max={5000} value={t.restore_delay_ms} onChange={num("restore_delay_ms")} /></label>
        <label>Timeout de conexión (s) <input type="number" min={1} max={120} value={t.connect_s} onChange={num("connect_s")} /></label>
        <label>Timeout de inactividad del stream (s) <input type="number" min={1} max={600} value={t.idle_s} onChange={num("idle_s")} /></label>
        <button onClick={saveTimings}>Guardar</button> <span className="meta">{saved}</span>
      </section>
    </div>
  );
}
