import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Dropdown } from "./Dropdown";
import { Glyph } from "./Glyph";
import { Pref } from "./Pref";
import { Shortcuts } from "./Shortcuts";
import logo from "./assets/logo.png";

type Timings = { restore_delay_ms: number; connect_s: number; idle_s: number; chat_ttl_min: number };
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
  version: string;
};

/** Pestañas de la barra superior, al estilo de los Ajustes de Raycast (⌘1…⌘5). */
const TABS = [
  { id: "general", label: "General", icon: "settings" },
  { id: "ia", label: "IA", icon: "sparkles" },
  { id: "atajos", label: "Atajos", icon: "keyboard" },
  { id: "avanzado", label: "Avanzado", icon: "sliders" },
  { id: "acerca", label: "Acerca de", icon: "info" },
] as const;
type Tab = (typeof TABS)[number]["id"];

/** La pestaña de una sección de `open_settings` (Rust abre `permisos`, `ia`, `atajos`…). */
function tabOf(section: string): Tab | null {
  if (section === "permisos") return "general";
  if (section === "comandos" || section === "tiempos") return "avanzado";
  return TABS.find((t) => t.id === section)?.id ?? null;
}

function General({ view, reload }: { view: View; reload: () => void }) {
  const [msg, setMsg] = useState("");
  // Se aplican al instante; el estado mostrado es siempre el que devuelve Rust.
  const setVisible = (visible: boolean) =>
    invoke("set_menu_bar_visible", { visible }).then(() => (setMsg(""), reload()), (e) => setMsg(String(e)));
  const setAutostart = (on: boolean) => invoke("set_autostart", { on }).then(reload);
  return (
    <>
      <Pref label="Barra de menús" note={msg || "Con un aviso pendiente, el icono se muestra igualmente."}>
        <label className="switch">
          <input type="checkbox" role="switch" checked={view.visible} onChange={(e) => setVisible(e.target.checked)} />
          Mostrar el icono
        </label>
      </Pref>
      <Pref label="Inicio">
        <label className="switch">
          <input type="checkbox" role="switch" checked={view.autostart} onChange={(e) => setAutostart(e.target.checked)} />
          Iniciar con la sesión
        </label>
      </Pref>
      <Pref
        label="Accesibilidad"
        note={view.trusted ? undefined : "Zapdos la necesita para leer la selección y pegar el resultado. Actívala para «Zapdos» en Privacidad y seguridad → Accesibilidad."}
      >
        <span className={"badge" + (view.trusted ? " ok" : " warn")}>{view.trusted ? "Concedido" : "Pendiente"}</span>
        {!view.trusted && (
          <button className="primary" onClick={() => invoke("open_accessibility")}>
            <Glyph name="external" />
            Abrir Ajustes del Sistema
          </button>
        )}
      </Pref>
    </>
  );
}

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
      <Pref label="Key de Anthropic" note={msg || `Se guarda en el llavero del sistema (service «zapdos», account «${view.account}»).`}>
        <span className={"badge" + (view.has_key ? " ok" : "")}>{view.has_key ? "Guardada" : "Sin key"}</span>
        {view.has_key && (
          <button className="danger" onClick={remove}>
            <Glyph name="trash" />
            Borrar
          </button>
        )}
      </Pref>
      <Pref label={view.has_key ? "Reemplazar key" : "Nueva key"}>
        <input
          className="grow"
          type="password"
          autoComplete="off"
          aria-label={view.has_key ? "Reemplazar key" : "Nueva key"}
          placeholder={view.has_key ? "Pega una key nueva" : "Pega tu key (sk-ant-…)"}
          value={key}
          onChange={(e) => setKey(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && key.trim() && save()}
        />
        <button className="primary" disabled={!key.trim()} onClick={save}>
          <Glyph name="check" />
          Guardar
        </button>
      </Pref>
      <Pref label="Modelo predeterminado" note="Lo usan el chat y los comandos que no eligen uno.">
        <div className="grow">
          <Dropdown
            label="Modelo predeterminado"
            options={view.models.map((m) => ({ value: m.id, label: m.name, icon: "cube" }))}
            value={view.default_model}
            onChange={setModel}
          />
        </div>
      </Pref>
    </>
  );
}

function Advanced({ view, timings, setTimings }: { view: View; timings: Timings; setTimings: (t: Timings) => void }) {
  const [saved, setSaved] = useState("");
  const save = () =>
    invoke<Timings>("save_settings", { settings: timings }).then((s) => (setTimings(s), setSaved("Guardado: se aplica a la siguiente invocación")));
  const timing = (k: keyof Timings, label: string, unit: string, min: number, max: number) => (
    <Pref label={label}>
      <input
        type="number"
        aria-label={label}
        min={min}
        max={max}
        value={timings[k]}
        onChange={(e) => (setSaved(""), setTimings({ ...timings, [k]: Number(e.target.value) }))}
      />
      <span className="unit">{unit}</span>
    </Pref>
  );
  return (
    <>
      <Pref label="commands.toml" note={<span className="path">{view.config_path}</span>}>
        <button onClick={() => invoke("open_config")}>
          <Glyph name="edit" />
          Abrir en editor
        </button>
      </Pref>
      <div className="pref-divider" />
      {timing("restore_delay_ms", "Restaurar el clipboard tras pegar", "ms", 0, 5000)}
      {timing("connect_s", "Timeout de conexión", "s", 1, 120)}
      {timing("idle_s", "Timeout de inactividad", "s", 1, 600)}
      {timing("chat_ttl_min", "Limpiar el chat tras", "min", 1, 1440)}
      <Pref label="" note={saved}>
        <button className="primary" onClick={save}>
          <Glyph name="check" />
          Guardar tiempos
        </button>
      </Pref>
    </>
  );
}

/** Acerca de, como el de Raycast: en inglés, con la empresa que produce la app. */
function About({ version }: { version: string }) {
  return (
    <div className="about">
      <img src={logo} alt="" />
      <h1>Zapdos</h1>
      <p>Version {version}</p>
      <p className="muted">© Micromegasoft 2026. All Rights Reserved.</p>
    </div>
  );
}

/** Ventana de Ajustes (`index.html#settings:<sección>`): una pestaña a la vez. */
export function Settings() {
  const [view, setView] = useState<View>();
  const [timings, setTimings] = useState<Timings>();
  const [tab, setTab] = useState<Tab>(() => tabOf(location.hash.split(":")[1] ?? "") ?? "general");
  const reload = useCallback(() => {
    invoke<View>("settings_state").then((v) => (setView(v), setTimings(v.settings)));
  }, []);
  useEffect(() => {
    reload();
    const unlisten = listen<string>("settings://open", (e) => {
      reload();
      const t = tabOf(e.payload);
      if (t) setTab(t);
    });
    // Esc o ⌘W cierran; ⌘1…⌘5 cambian de pestaña. El grabador de atajos y los desplegables se
    // quedan sus teclas (preventDefault).
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const plain = !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey;
      const n = Number(e.key);
      if ((e.key === "Escape" && plain) || (e.key === "w" && e.metaKey)) {
        e.preventDefault();
        getCurrentWindow().close();
      } else if (e.metaKey && n >= 1 && n <= TABS.length) {
        e.preventDefault();
        setTab(TABS[n - 1].id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => (window.removeEventListener("keydown", onKey), void unlisten.then((f) => f()));
  }, [reload]);
  if (!view || !timings) return null;

  return (
    <div className="settings">
      {/* Sin barra de título visible: la barra de pestañas arrastra la ventana. */}
      <nav className="tabs" role="tablist" data-tauri-drag-region>
        {TABS.map((t, i) => (
          <button key={t.id} role="tab" aria-selected={t.id === tab} title={`${t.label} ⌘${i + 1}`} onClick={() => setTab(t.id)}>
            <Glyph name={t.icon} />
            {t.label}
          </button>
        ))}
      </nav>
      <section className="prefs" role="tabpanel" aria-label={TABS.find((t) => t.id === tab)?.label}>
        {tab === "general" && <General view={view} reload={reload} />}
        {tab === "ia" && <Ai view={view} reload={reload} />}
        {tab === "atajos" && <Shortcuts />}
        {tab === "avanzado" && <Advanced view={view} timings={timings} setTimings={setTimings} />}
        {tab === "acerca" && <About version={view.version} />}
      </section>
    </div>
  );
}
