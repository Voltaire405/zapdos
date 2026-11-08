//! `commands.toml`: carga, validación con línea y render de plantillas.

use serde::Deserialize;
use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use toml::Spanned;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub launcher: Launcher,
    /// Sección `[tray]` (nombre fijado por la spec).
    #[serde(default, rename = "tray")]
    pub status_icon: StatusIconConfig,
    #[serde(default, rename = "provider")]
    pub providers: Vec<Provider>,
    #[serde(default, rename = "command")]
    pub commands: Vec<Command>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launcher {
    pub hotkey: Option<String>,
    pub hotkey_macos: Option<String>,
    pub hotkey_windows: Option<String>,
}

/// Atajo del launcher si `[launcher]` no indica ninguno.
pub const DEFAULT_LAUNCHER_HOTKEY: &str = "Alt+Space";

impl Launcher {
    /// El atajo del launcher en macOS: `hotkey_macos` manda sobre `hotkey`.
    pub fn effective_hotkey(&self) -> &str {
        (self.hotkey_macos.as_deref())
            .or(self.hotkey.as_deref())
            .unwrap_or(DEFAULT_LAUNCHER_HOTKEY)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusIconConfig {
    #[serde(default = "yes")]
    pub visible: bool,
}

impl Default for StatusIconConfig {
    fn default() -> Self {
        StatusIconConfig { visible: true }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    pub id: Spanned<String>,
    pub kind: ProviderKind,
    /// Obligatoria en `openai_compat`; en `anthropic` es opcional (por defecto, la API oficial).
    base_url: Option<String>,
    #[serde(default = "yes")]
    pub requires_key: bool,
}

/// Base de la API de Anthropic cuando el proveedor no indica `base_url`.
const ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com/v1";

impl Provider {
    pub fn base_url(&self) -> &str {
        match (&self.base_url, self.kind) {
            (Some(url), _) => url,
            (None, ProviderKind::Anthropic) => ANTHROPIC_BASE_URL,
            // `Config::parse` rechaza `openai_compat` sin `base_url`.
            (None, ProviderKind::OpenaiCompat) => unreachable!("validado al cargar"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenaiCompat,
    Anthropic,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub id: Spanned<String>,
    pub title: String,
    pub hotkey: Option<String>,
    /// Fuentes de entrada en orden de respaldo.
    #[serde(default = "default_input")]
    pub input: Vec<Source>,
    #[serde(default)]
    pub output: Output,
    pub provider: Spanned<String>,
    pub model: String,
    pub temperature: Option<f64>,
    pub system: Option<String>,
    pub prompt: Spanned<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub strip_code_fence: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Selection,
    Clipboard,
    Argument,
}

/// Acción primaria de Enter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    #[default]
    Paste,
    Copy,
}

/// Variables que admite una plantilla.
const VARIABLES: [&str; 4] = ["input", "selection", "clipboard", "argument"];

fn yes() -> bool {
    true
}

fn default_input() -> Vec<Source> {
    vec![Source::Selection, Source::Clipboard]
}

/// Error de configuración con la línea afectada (1-based) si se conoce.
#[derive(Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "commands.toml, línea {line}: {}", self.message),
            None => write!(f, "commands.toml: {}", self.message),
        }
    }
}

fn line_of(src: &str, offset: usize) -> usize {
    src[..offset.min(src.len())].matches('\n').count() + 1
}

impl Config {
    pub fn parse(src: &str) -> Result<Config, ConfigError> {
        let config: Config = toml::from_str(src).map_err(|e| ConfigError {
            line: e.span().map(|s| line_of(src, s.start)),
            message: e.message().to_string(),
        })?;
        let err = |at: &Spanned<String>, message: String| ConfigError {
            line: Some(line_of(src, at.span().start)),
            message,
        };
        let mut providers = HashSet::new();
        for p in &config.providers {
            if !providers.insert(p.id.get_ref()) {
                return Err(err(
                    &p.id,
                    format!("proveedor `{}` duplicado", p.id.get_ref()),
                ));
            }
            if p.kind == ProviderKind::OpenaiCompat && p.base_url.is_none() {
                return Err(err(
                    &p.id,
                    format!(
                        "el proveedor `{}` (openai_compat) necesita `base_url`",
                        p.id.get_ref()
                    ),
                ));
            }
        }
        let mut commands = HashSet::new();
        for c in &config.commands {
            if !commands.insert(c.id.get_ref()) {
                return Err(err(
                    &c.id,
                    format!("comando `{}` duplicado", c.id.get_ref()),
                ));
            }
            if !providers.contains(c.provider.get_ref()) {
                return Err(err(
                    &c.provider,
                    format!("el proveedor `{}` no está definido", c.provider.get_ref()),
                ));
            }
            render(c.prompt.get_ref(), |name| {
                VARIABLES.contains(&name).then_some("")
            })
            .map_err(|name| {
                err(
                    &c.prompt,
                    format!("variable desconocida `{{{{{name}}}}}` en la plantilla"),
                )
            })?;
        }
        Ok(config)
    }

    pub fn command(&self, id: &str) -> Option<&Command> {
        self.commands.iter().find(|c| c.id.get_ref() == id)
    }

    pub fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id.get_ref() == id)
    }
}

/// Contenido de un `commands.toml` recién creado: válido, con el atajo del launcher a la vista
/// para que Ajustes pueda cambiarlo.
const SEED: &str = "# Comandos de Zapdos. Cada [[command]] puede llevar su propio `hotkey`.\n\n[launcher]\nhotkey = \"Alt+Space\"\n";

/// Crea `path` (y su carpeta) con `SEED` si no existe; nunca pisa un archivo existente.
pub fn seed(path: &Path) -> std::io::Result<()> {
    use std::io::{ErrorKind, Write};
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut f) => f.write_all(SEED.as_bytes()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// `commands.toml` en disco y su última versión válida (recarga en caliente). Seguro entre
/// hilos: `current` nunca espera a una lectura del disco.
pub struct ConfigHandle {
    path: PathBuf,
    /// Lo último leído. Su lock serializa lecturas y escrituras del archivo.
    file: Mutex<Seen>,
    /// La última configuración válida; una versión inválida no la sustituye.
    current: Mutex<Option<Arc<Config>>>,
}

#[derive(Default)]
struct Seen {
    /// Contenido o error de lectura: sin cambios no se vuelve a validar.
    read: Option<Result<String, String>>,
    /// Fecha de modificación y tamaño: si no cambian, no se lee.
    stamp: Option<(std::time::SystemTime, u64)>,
}

impl ConfigHandle {
    pub fn new(path: PathBuf) -> Self {
        ConfigHandle {
            path,
            file: Mutex::default(),
            current: Mutex::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// La última configuración válida.
    pub fn current(&self) -> Option<Arc<Config>> {
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Relee el archivo. `Ok(Some)` si cambió y es válido (pasa a `current`), `Ok(None)` si
    /// no cambió, y `Err` con la línea si es inválido o no se puede leer: `current` se queda.
    pub fn reload(&self) -> Result<Option<Arc<Config>>, ConfigError> {
        let mut seen = self.file.lock().unwrap_or_else(|e| e.into_inner());
        self.poll(&mut seen)
    }

    /// Reescribe el archivo con `edit` y lo recarga sin que otra recarga lo vea a medias.
    pub fn edit(
        &self,
        edit: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Option<Arc<Config>>, String> {
        let mut seen = self.file.lock().unwrap_or_else(|e| e.into_inner());
        let src = std::fs::read_to_string(&self.path).map_err(|e| e.to_string())?;
        let out = edit(&src)?;
        // Una edición que dejaría el archivo inválido no lo toca.
        Config::parse(&out).map_err(|e| e.to_string())?;
        std::fs::write(&self.path, out).map_err(|e| e.to_string())?;
        self.poll(&mut seen).map_err(|e| e.to_string())
    }

    fn poll(&self, seen: &mut Seen) -> Result<Option<Arc<Config>>, ConfigError> {
        // Sin metadatos (archivo ausente…) se lee siempre: el error de lectura sale igual.
        let stamp = std::fs::metadata(&self.path)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        if stamp.is_some() && stamp == seen.stamp {
            return Ok(None);
        }
        seen.stamp = stamp;
        // Un `touch` cambia la fecha pero no el contenido: se compara igual.
        let read = std::fs::read_to_string(&self.path).map_err(|e| e.to_string());
        if seen.read.as_ref() == Some(&read) {
            return Ok(None);
        }
        seen.read = Some(read.clone());
        let config = Arc::new(Config::parse(&read.map_err(|message| ConfigError {
            line: None,
            message,
        })?)?);
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());
        Ok(Some(config))
    }
}

/// Escribe el atajo del launcher (`command = None`) o de un comando en el texto de
/// `commands.toml`, sin tocar comentarios ni formato: solo cambia el valor (conserva su
/// comentario de línea) o añade la clave al final de su tabla. El launcher escribe en
/// `hotkey_macos` si existe, porque manda sobre `hotkey`.
pub fn set_hotkey(src: &str, command: Option<&str>, hotkey: &str) -> Result<String, String> {
    use toml_edit::{DocumentMut, Item, Table, Value};
    let mut doc: DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    let table = match command {
        None => doc
            .entry("launcher")
            .or_insert(Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or("`launcher` no es una tabla")?,
        Some(id) => doc
            .get_mut("command")
            .and_then(Item::as_array_of_tables_mut)
            .and_then(|a| {
                a.iter_mut()
                    .find(|t| t.get("id").and_then(Item::as_str) == Some(id))
            })
            .map(|t| t as &mut dyn toml_edit::TableLike)
            .ok_or_else(|| format!("el comando `{id}` no existe"))?,
    };
    let key = match (command, table.contains_key("hotkey_macos")) {
        (None, true) => "hotkey_macos",
        _ => "hotkey",
    };
    set_value(table, key, Value::from(hotkey));
    Ok(doc.to_string())
}

/// Escribe `[tray] visible` sin tocar comentarios ni formato (Ajustes → General).
pub fn set_status_icon_visible(src: &str, visible: bool) -> Result<String, String> {
    use toml_edit::{DocumentMut, Item, Table, Value};
    let mut doc: DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    let table = doc
        .entry("tray")
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or("`tray` no es una tabla")?;
    set_value(table, "visible", Value::from(visible));
    Ok(doc.to_string())
}

/// Cambia el valor de `key` conservando su comentario de línea, o lo añade al final.
fn set_value(table: &mut dyn toml_edit::TableLike, key: &str, new: toml_edit::Value) {
    match table.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
        Some(value) => {
            let decor = value.decor().clone();
            *value = new;
            *value.decor_mut() = decor;
        }
        None => {
            table.insert(key, toml_edit::Item::Value(new));
        }
    }
}

/// Textos de cada fuente capturados para una Invocación.
#[derive(Debug, Default, Clone)]
pub struct Inputs {
    pub selection: Option<String>,
    pub clipboard: Option<String>,
    pub argument: Option<String>,
}

impl Inputs {
    fn get(&self, source: Source) -> Option<&str> {
        match source {
            Source::Selection => self.selection.as_deref(),
            Source::Clipboard => self.clipboard.as_deref(),
            Source::Argument => self.argument.as_deref(),
        }
        .filter(|s| !s.is_empty())
    }
}

impl Command {
    /// La entrada: la primera fuente no vacía, en el orden del comando.
    pub fn resolve<'a>(&self, inputs: &'a Inputs) -> Option<(Source, &'a str)> {
        self.input
            .iter()
            .find_map(|&s| inputs.get(s).map(|text| (s, text)))
    }

    /// Renderiza el prompt; `None` si no hay entrada (no se llama al LLM).
    pub fn render_prompt(&self, inputs: &Inputs) -> Option<String> {
        let (_, input) = self.resolve(inputs)?;
        let prompt = render(self.prompt.get_ref(), |name| match name {
            "input" => Some(input),
            "selection" => Some(inputs.get(Source::Selection).unwrap_or("")),
            "clipboard" => Some(inputs.get(Source::Clipboard).unwrap_or("")),
            "argument" => Some(inputs.get(Source::Argument).unwrap_or("")),
            _ => None,
        });
        // La plantilla se validó al cargar: no quedan variables desconocidas.
        prompt.ok()
    }
}

/// Sustituye `{{nombre}}` en una sola pasada: el texto insertado no se vuelve a interpretar.
/// Devuelve el nombre de la primera variable que `value` no conoce.
fn render<'a>(template: &str, value: impl Fn(&str) -> Option<&'a str>) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else {
            break;
        };
        let name = &rest[start + 2..start + 2 + len];
        out.push_str(&rest[..start]);
        out.push_str(value(name.trim()).ok_or_else(|| name.trim().to_string())?);
        rest = &rest[start + 2 + len + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recargar_aplica_los_cambios_y_un_archivo_invalido_mantiene_la_ultima_config_valida() {
        let path = std::env::temp_dir().join(format!("zapdos-live-{}.toml", std::process::id()));
        std::fs::write(&path, VALID).unwrap();
        let live = ConfigHandle::new(path.clone());
        assert!(live.reload().unwrap().is_some());
        assert!(
            live.reload().unwrap().is_none(),
            "sin cambios no se recarga"
        );
        let commands = |live: &ConfigHandle| live.current().unwrap().commands.len();
        let before = commands(&live);

        let added = format!(
            "{VALID}\n[[command]]\nid = \"nuevo\"\ntitle = \"Nuevo\"\nprovider = \"ollama\"\nmodel = \"m\"\nprompt = \"{{{{input}}}}\"\n"
        );
        std::fs::write(&path, &added).unwrap();
        assert!(live.reload().unwrap().is_some());
        assert_eq!(commands(&live), before + 1);

        std::fs::write(&path, format!("{added}\n[[command]]\nid = 3\n")).unwrap();
        let err = live.reload().unwrap_err();
        assert!(err.line.is_some(), "{err}");
        assert_eq!(commands(&live), before + 1, "se mantiene la última válida");
        assert!(
            live.reload().unwrap().is_none(),
            "el mismo error no se repite"
        );

        std::fs::remove_file(&path).unwrap();
        assert!(live.reload().is_err());
        assert_eq!(commands(&live), before + 1);
    }

    #[test]
    fn editar_reescribe_el_archivo_y_recarga_al_instante() {
        let path = std::env::temp_dir().join(format!("zapdos-edit-{}.toml", std::process::id()));
        std::fs::write(&path, VALID).unwrap();
        let live = ConfigHandle::new(path.clone());
        live.reload().unwrap();
        let config = live
            .edit(|src| set_hotkey(src, None, "Ctrl+Alt+J"))
            .unwrap()
            .expect("cambió");
        assert_eq!(config.launcher.effective_hotkey(), "Ctrl+Alt+J");
        assert!(
            live.reload().unwrap().is_none(),
            "la recarga siguiente no ve cambios"
        );
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn sin_commands_toml_se_crea_uno_valido_donde_se_puede_fijar_el_atajo() {
        let dir = std::env::temp_dir().join(format!("zapdos-seed-{}", std::process::id()));
        let path = dir.join("nueva/commands.toml");
        seed(&path).unwrap();
        let live = ConfigHandle::new(path.clone());
        let config = live.reload().unwrap().expect("válido");
        assert_eq!(config.launcher.effective_hotkey(), "Alt+Space");
        let config = live
            .edit(|src| set_hotkey(src, None, "Ctrl+Alt+K"))
            .unwrap()
            .expect("cambió");
        assert_eq!(config.launcher.effective_hotkey(), "Ctrl+Alt+K");
        seed(&path).unwrap(); // no pisa el archivo del usuario
        assert!(std::fs::read_to_string(&path).unwrap().contains("Ctrl+Alt+K"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn mostrar_el_icono_escribe_tray_visible_conservando_el_formato() {
        let src = format!("{COMMENTED}\n[tray]\nvisible = true  # sí\n");
        let out = set_status_icon_visible(&src, false).unwrap();
        assert_eq!(out, src.replace("visible = true  #", "visible = false  #"));
        let added = set_status_icon_visible(COMMENTED, false).unwrap();
        assert!(added.starts_with(COMMENTED), "{added}");
        assert!(added.ends_with("[tray]\nvisible = false\n"), "{added}");
    }

    const COMMENTED: &str = r#"# Mis atajos
[launcher]
hotkey = "Alt+Space"   # el de siempre

[[command]]
id = "fix"    # corrige
hotkey = "Ctrl+Alt+U"  # mío
title = "Corregir"

[[command]]
id = "eco"
title = "Eco"
"#;

    #[test]
    fn guardar_un_atajo_solo_cambia_su_valor_y_conserva_comentarios_y_formato() {
        let out = set_hotkey(COMMENTED, None, "Ctrl+Alt+K").unwrap();
        assert_eq!(
            out,
            COMMENTED.replace(r#""Alt+Space"   #"#, r#""Ctrl+Alt+K"   #"#)
        );
        let out = set_hotkey(COMMENTED, Some("fix"), "Cmd+Shift+F13").unwrap();
        assert_eq!(
            out,
            COMMENTED.replace(r#""Ctrl+Alt+U"  # mío"#, r#""Cmd+Shift+F13"  # mío"#)
        );
    }

    #[test]
    fn el_atajo_efectivo_del_launcher_prefiere_hotkey_macos_y_si_no_alt_space() {
        let launcher = |src: &str| Config::parse(src).unwrap().launcher;
        assert_eq!(launcher("").effective_hotkey(), "Alt+Space");
        let l = launcher("[launcher]\nhotkey = \"Alt+K\"\n");
        assert_eq!(l.effective_hotkey(), "Alt+K");
        let l = launcher("[launcher]\nhotkey = \"Alt+K\"\nhotkey_macos = \"Ctrl+K\"\n");
        assert_eq!(l.effective_hotkey(), "Ctrl+K");
    }

    #[test]
    fn un_comando_sin_atajo_lo_recibe_y_el_launcher_prefiere_hotkey_macos() {
        let out = set_hotkey(COMMENTED, Some("eco"), "Ctrl+Alt+E").unwrap();
        assert!(
            out.ends_with("title = \"Eco\"\nhotkey = \"Ctrl+Alt+E\"\n"),
            "{out}"
        );
        let both = "[launcher]\nhotkey = \"Alt+Space\"\nhotkey_macos = \"Alt+K\"\n";
        assert_eq!(
            set_hotkey(both, None, "Ctrl+Alt+K").unwrap(),
            "[launcher]\nhotkey = \"Alt+Space\"\nhotkey_macos = \"Ctrl+Alt+K\"\n"
        );
        let none = set_hotkey("[tray]\nvisible = true\n", None, "Ctrl+Alt+K").unwrap();
        assert!(
            none.contains("[launcher]\nhotkey = \"Ctrl+Alt+K\""),
            "{none}"
        );
    }

    #[test]
    fn guardar_el_atajo_de_un_comando_inexistente_falla() {
        assert!(set_hotkey(COMMENTED, Some("nada"), "Ctrl+Alt+K").is_err());
    }

    const VALID: &str = r#"
[launcher]
hotkey = "Alt+Space"
hotkey_macos = "Alt+Space"

[tray]
visible = false

[[provider]]
id = "ollama"
kind = "openai_compat"
base_url = "http://localhost:11434/v1"
requires_key = false

[[command]]
id = "fix"
title = "Corregir"
input = ["selection", "clipboard"]
provider = "ollama"
model = "llama3.2"
temperature = 0.2
system = "Corrige la ortografía."
prompt = "Texto: {{input}}"
keywords = ["ortografía"]
strip_code_fence = true
"#;

    fn error(src: &str) -> ConfigError {
        Config::parse(src).unwrap_err()
    }

    #[test]
    fn configuracion_valida_se_carga_con_todas_las_secciones() {
        let c = Config::parse(VALID).unwrap();
        assert_eq!(c.launcher.hotkey.as_deref(), Some("Alt+Space"));
        assert!(!c.status_icon.visible);
        let p = c.provider("ollama").unwrap();
        assert_eq!(p.kind, ProviderKind::OpenaiCompat);
        assert!(!p.requires_key);
        let cmd = c.command("fix").unwrap();
        assert_eq!(cmd.output, Output::Paste);
        assert_eq!(cmd.temperature, Some(0.2));
        assert!(cmd.strip_code_fence);
    }

    #[test]
    fn por_defecto_la_bandeja_es_visible_la_key_obligatoria_y_la_entrada_seleccion_luego_clipboard()
    {
        let c = Config::parse(
            "[[provider]]\nid = \"p\"\nkind = \"openai_compat\"\nbase_url = \"http://x\"\n\
             [[command]]\nid = \"c\"\ntitle = \"C\"\nprovider = \"p\"\nmodel = \"m\"\nprompt = \"{{input}}\"\n",
        )
        .unwrap();
        assert!(c.status_icon.visible);
        assert!(c.provider("p").unwrap().requires_key);
        let cmd = c.command("c").unwrap();
        assert_eq!(cmd.input, [Source::Selection, Source::Clipboard]);
        assert_eq!(cmd.output, Output::Paste);
    }

    #[test]
    fn anthropic_no_necesita_base_url_y_usa_la_api_oficial() {
        let c = Config::parse("[[provider]]\nid = \"anthropic\"\nkind = \"anthropic\"\n").unwrap();
        assert_eq!(
            c.provider("anthropic").unwrap().base_url(),
            "https://api.anthropic.com/v1"
        );
    }

    #[test]
    fn openai_compat_sin_base_url_es_un_error_con_su_linea() {
        let e = error("[launcher]\n\n[[provider]]\nid = \"p\"\nkind = \"openai_compat\"\n");
        assert_eq!(e.line, Some(4));
        assert!(e.message.contains("base_url"), "{}", e.message);
    }

    #[test]
    fn errores_de_sintaxis_y_de_tipo_indican_la_linea() {
        assert_eq!(error("[tray]\nvisible = sí\n").line, Some(2));
        assert_eq!(error("[launcher]\nhotkey = 3\n").line, Some(2));
        assert_eq!(error("\n[tray]\ncolor = \"rojo\"\n").line, Some(3));
        let bad_kind = VALID.replace("\"openai_compat\"", "\"gemini\"");
        assert_eq!(error(&bad_kind).line, Some(11));
        let bad_source = VALID.replace("\"clipboard\"]", "\"pantalla\"]");
        assert_eq!(error(&bad_source).line, Some(18));
    }

    #[test]
    fn falta_un_campo_obligatorio_indica_el_comando() {
        let e = error(&VALID.replace("model = \"llama3.2\"\n", ""));
        assert!(e.message.contains("model"), "{e}");
        assert_eq!(e.line, Some(15));
    }

    #[test]
    fn proveedor_inexistente_indica_la_linea_del_comando() {
        let e = error(&VALID.replace("provider = \"ollama\"", "provider = \"openai\""));
        assert_eq!(e.line, Some(19));
        assert!(e.message.contains("openai"), "{e}");
    }

    #[test]
    fn variable_desconocida_en_la_plantilla_indica_la_linea() {
        let e = error(&VALID.replace("{{input}}", "{{entrada}}"));
        assert_eq!(e.line, Some(23));
        assert!(e.message.contains("{{entrada}}"), "{e}");
    }

    #[test]
    fn comando_duplicado_indica_la_segunda_definicion() {
        let dup = format!(
            "{VALID}\n[[command]]\nid = \"fix\"\ntitle = \"Otra\"\nprovider = \"ollama\"\nmodel = \"m\"\nprompt = \"x\"\n"
        );
        let e = error(&dup);
        assert_eq!(e.line, Some(28));
        assert!(e.message.contains("duplicado"), "{e}");
    }

    fn command(input: &str, prompt: &str) -> Command {
        let src = format!(
            "[[provider]]\nid = \"p\"\nkind = \"openai_compat\"\nbase_url = \"http://x\"\n\
             [[command]]\nid = \"c\"\ntitle = \"C\"\nprovider = \"p\"\nmodel = \"m\"\n\
             input = {input}\nprompt = '''{prompt}'''\n"
        );
        Config::parse(&src).unwrap().commands.remove(0)
    }

    fn inputs(selection: &str, clipboard: &str) -> Inputs {
        Inputs {
            selection: Some(selection.into()),
            clipboard: Some(clipboard.into()),
            argument: None,
        }
    }

    #[test]
    fn input_es_la_primera_fuente_no_vacia() {
        let cmd = command(r#"["selection", "clipboard"]"#, "<{{input}}>");
        assert_eq!(cmd.render_prompt(&inputs("sel", "clip")).unwrap(), "<sel>");
        assert_eq!(cmd.render_prompt(&inputs("", "clip")).unwrap(), "<clip>");
        let cmd = command(r#"["clipboard", "selection"]"#, "<{{input}}>");
        assert_eq!(cmd.render_prompt(&inputs("sel", "clip")).unwrap(), "<clip>");
    }

    #[test]
    fn sin_entrada_no_hay_prompt() {
        let cmd = command(r#"["selection", "clipboard"]"#, "{{input}}");
        assert_eq!(cmd.render_prompt(&inputs("", "")), None);
        assert_eq!(cmd.render_prompt(&Inputs::default()), None);
        // El clipboard no cuenta si el comando no lo lista.
        let cmd = command(r#"["selection"]"#, "{{input}}");
        assert_eq!(cmd.render_prompt(&inputs("", "clip")), None);
    }

    #[test]
    fn las_variables_explicitas_usan_su_fuente_y_vacio_si_no_hay() {
        let cmd = command(
            r#"["selection"]"#,
            "s={{selection}} c={{ clipboard }} a={{argument}}",
        );
        assert_eq!(
            cmd.render_prompt(&inputs("sel", "clip")).unwrap(),
            "s=sel c=clip a="
        );
    }

    #[test]
    fn el_texto_insertado_no_se_reinterpreta_como_plantilla() {
        let cmd = command(r#"["selection"]"#, "{{selection}} / {{clipboard}}");
        assert_eq!(
            cmd.render_prompt(&inputs("{{clipboard}}", "secreto"))
                .unwrap(),
            "{{clipboard}} / secreto"
        );
    }
}
