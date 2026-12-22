import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Dropdown } from "./Dropdown";
import { EFFORTS } from "./draft";
import { Glyph } from "./Glyph";
import { Pref } from "./Pref";
import { Shortcuts } from "./Shortcuts";
import logo from "./assets/logo.png";

type Timings = { restore_delay_ms: number; connect_s: number; idle_s: number; chat_ttl_min: number };
type Preferences = Timings & { auto_check: boolean; auto_install: boolean };
type Update = { action: "check" | "download" | "restart" | null; label: string; message: string; configured: boolean };
type Model = { id: string; name: string };
/** Lo que manda Rust: de la key solo si existe, nunca su valor. */
type View = {
  account: string;
  has_key: boolean;
  models: Model[];
  default_model: string;
  /** Los que admite el Modelo predeterminado; sin ninguno, `default_effort` es `null`. */
  efforts: string[];
  default_effort: string | null;
  config_path: string;
  settings: Preferences;
  trusted: boolean;
  visible: boolean;
  autostart: boolean;
  version: string;
};

/** El orden fija ⌘1…⌘5. */
const TABS = [
  { id: "general", label: "General", icon: "settings" },
  { id: "ia", label: "IA", icon: "sparkles" },
  { id: "atajos", label: "Atajos", icon: "keyboard" },
  { id: "avanzado", label: "Avanzado", icon: "sliders" },
  { id: "acerca", label: "Acerca de", icon: "info" },
] as const;
type Tab = (typeof TABS)[number]["id"];

/** Rust abre también secciones que no son pestañas (`permisos`, `comandos`, `tiempos`). */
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

/** `key`: guardar o borrar la key la pliega o la abre de nuevo; entre medias manda el usuario. */
function KeyHelp({ hasKey }: { hasKey: boolean }) {
  return (
    <Pref label="Ayuda">
      <details key={String(hasKey)} className="grow key-help" open={!hasKey}>
        <summary>Para qué sirve la key y cómo obtenerla</summary>
        <p>Hace falta para los Comandos y el Chat. El Historial del portapapeles y Zapdos Notes funcionan sin ella.</p>
        <ol>
          <li>Crea una key en Claude Console.</li>
          <li>En «Scope», elige un solo espacio de trabajo: con una key de toda la organización, los Comandos y el Chat fallan.</li>
          <li>Cópiala, pégala aquí arriba y pulsa Guardar. Zapdos la comprueba con Anthropic sin gastar tokens.</li>
        </ol>
        <button onClick={() => invoke("open_key_page")}>
          <Glyph name="external" />
          Crear una key
        </button>
        <p>Anthropic cobra el uso a la cuenta de Console de la key, aparte de una suscripción a Claude.</p>
        <p>
          Se guarda en el llavero del sistema y no se vuelve a mostrar. Reemplázala si caducó, se revocó o se filtró; si se filtró, desactívala también en
          Claude Console. Bórrala para dejar de usar la IA en Zapdos: borrarla aquí no la revoca en Anthropic.
        </p>
      </details>
    </Pref>
  );
}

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
  const setDefault = (command: string, args: Record<string, string>) =>
    invoke(command, args).then(() => (setMsg(""), reload()), (e) => setMsg(String(e)));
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
      <KeyHelp hasKey={view.has_key} />
      <div className="pref-divider" />
      <Pref label="Modelo predeterminado" note="Con él y su esfuerzo empiezan los chats y los comandos nuevos, y los usan los comandos que no tienen los suyos.">
        <div className="grow">
          <Dropdown
            label="Modelo predeterminado"
            options={view.models.map((m) => ({ value: m.id, label: m.name, icon: "cube" }))}
            value={view.default_model}
            onChange={(model) => setDefault("save_default_model", { model })}
          />
        </div>
      </Pref>
      {view.efforts.length > 0 && (
        <Pref label="Esfuerzo de razonamiento">
          <div className="grow">
            <Dropdown
              label="Esfuerzo de razonamiento predeterminado"
              options={view.efforts.map((e) => ({ value: e as string | null, label: EFFORTS[e] ?? e, icon: "cube" }))}
              value={view.default_effort}
              onChange={(effort) => effort && setDefault("save_default_effort", { effort })}
            />
          </div>
        </Pref>
      )}
    </>
  );
}

function Advanced({ view, timings, setTimings, onSaved }: { view: View; timings: Timings; setTimings: (t: Timings) => void; onSaved: (t: Preferences) => void }) {
  const [saved, setSaved] = useState("");
  const save = () =>
    invoke<Preferences>("save_settings", { settings: { ...timings, auto_check: view.settings.auto_check, auto_install: view.settings.auto_install } }).then((s) => (onSaved(s), setSaved("Guardado: se aplica a la siguiente invocación")));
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

function About({ view, onSaved }: { view: View; onSaved: (s: Preferences) => void }) {
  const [update, setUpdate] = useState<Update>();
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    const events = listen<Update>("updates://state", (e) => setUpdate(e.payload));
    void events.then(() => invoke<Update>("update_state")).then(setUpdate);
    return () => void events.then((stop) => stop());
  }, []);
  const save = async (change: Partial<Preferences>) => {
    setSaving(true);
    setError("");
    try {
      onSaved(await invoke<Preferences>("save_settings", { settings: { ...view.settings, ...change } }));
    } catch {
      setError("No se pudo guardar la preferencia.");
    } finally {
      setSaving(false);
    }
  };
  return (
    <>
      <div className="about">
        <img src={logo} alt="" />
        <h1>Zapdos</h1>
        <p>Versión {view.version}</p>
        <p className="muted">© 2026 Micromegasoft · Licencia MIT</p>
      </div>
      {update && <>
        <div className="pref-divider" />
        <Pref label="Actualizaciones" note={<span role="status">{error || update.message}</span>}>
          <button disabled={!update.action} onClick={() => invoke("update_action", { action: update.action })}>
            {update.label}
          </button>
        </Pref>
        {update.configured && <>
          <Pref label="Comprobación">
            <label className="switch">
              <input type="checkbox" role="switch" disabled={saving} checked={view.settings.auto_check}
                onChange={(e) => save({ auto_check: e.target.checked })} />
              Al iniciar y cada seis horas
            </label>
          </Pref>
          <Pref label="Instalación" note="Zapdos espera cinco minutos sin actividad y a que termines de trabajar antes de reiniciar.">
            <label className="switch">
              <input type="checkbox" role="switch" disabled={saving || !view.settings.auto_check}
                checked={view.settings.auto_check && view.settings.auto_install}
                onChange={(e) => save({ auto_install: e.target.checked })} />
              Descargar y reiniciar automáticamente
            </label>
          </Pref>
        </>}
      </>}
    </>
  );
}

/** Se abre en `index.html#settings:<sección>`. */
export function Settings() {
  const [view, setView] = useState<View>();
  const [draft, setDraft] = useState<Timings>();
  const modified = draft !== undefined;
  useEffect(() => { void invoke("update_dirty", { dirty: modified }); }, [modified]);
  const onSaved = (settings: Preferences) => setView((v) => v && { ...v, settings });
  const [tab, setTab] = useState<Tab>(() => tabOf(location.hash.split(":")[1] ?? "") ?? "general");
  const reload = useCallback(() => {
    invoke<View>("settings_state").then(setView);
  }, []);
  useEffect(() => {
    reload();
    const unlisten = listen<string>("settings://open", (e) => {
      reload();
      const t = tabOf(e.payload);
      if (t) setTab(t);
    });
    // El grabador de atajos y los desplegables se quedan sus teclas (preventDefault).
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
  if (!view) return null;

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
        {tab === "avanzado" && <Advanced view={view} timings={draft ?? view.settings} setTimings={setDraft}
          onSaved={(s) => { onSaved(s); setDraft(undefined); }} />}
        {tab === "acerca" && <About view={view} onSaved={onSaved} />}
      </section>
    </div>
  );
}
