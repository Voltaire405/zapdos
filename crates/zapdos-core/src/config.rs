//! `commands.toml`: carga, validación con línea y render de marcadores.

pub mod raycast;

use crate::models::{self, MODELS, Model};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use toml::Spanned;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Modelo predeterminado (registro de modelos); sin él, `models::DEFAULT_MODEL`.
    pub default_model: Option<Spanned<String>>,
    #[serde(default)]
    pub launcher: Launcher,
    /// Sección `[tray]` (nombre fijado por la spec).
    #[serde(default, rename = "tray")]
    pub status_icon: StatusIconConfig,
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
pub struct Command {
    pub id: Spanned<String>,
    pub title: String,
    pub hotkey: Option<String>,
    #[serde(default)]
    pub output: Output,
    /// Id del registro de modelos; sin él, el modelo predeterminado.
    pub model: Option<Spanned<String>>,
    /// Esfuerzo de razonamiento; sin él no se envía y el modelo usa el suyo.
    pub effort: Option<Spanned<String>>,
    pub prompt: Spanned<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub strip_code_fence: bool,
    /// El modelo del registro que usa: `model` o el predeterminado (lo fija `parse`).
    #[serde(skip, default = "default_model")]
    registry_model: &'static Model,
}

fn default_model() -> &'static Model {
    models::find(models::DEFAULT_MODEL).expect("el predeterminado está en el registro")
}

/// Un hueco del prompt que se rellena al ejecutar el comando.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marker {
    Selection,
    Clipboard,
    /// Un argumento que el usuario escribe en el launcher.
    Argument(Argument),
}

/// `{argument name="…" default="…"}`, con la sintaxis de Raycast.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Argument {
    pub name: String,
    /// Valor si el campo queda vacío; sin él, vacío bloquea la ejecución.
    pub default: Option<String>,
}

/// El nombre de `{argument}` sin `name` (el argumento único de la v1).
const BARE_ARGUMENT: &str = "argumento";

impl Marker {
    /// El aviso cuando el marcador queda vacío (no se llama al proveedor).
    pub fn empty_message(&self) -> String {
        match self {
            Marker::Selection => "No hay texto seleccionado".into(),
            Marker::Clipboard => "El clipboard no tiene texto".into(),
            Marker::Argument(a) => format!("Falta el argumento «{}»", a.name),
        }
    }

    /// El marcador cuyo contenido entre llaves es `inner`; `None` si no es uno admitido.
    fn parse(inner: &str) -> Option<Marker> {
        match inner {
            "selection" => return Some(Marker::Selection),
            "clipboard" => return Some(Marker::Clipboard),
            "argument" => {
                return Some(Marker::Argument(Argument {
                    name: BARE_ARGUMENT.into(),
                    default: None,
                }));
            }
            _ => {}
        }
        // `argument` seguido de atributos `clave="valor"`; los que no son `name` ni
        // `default` (p. ej. `options`) se ignoran.
        let mut rest = inner.strip_prefix("argument ")?;
        let (mut name, mut default) = (None, None);
        loop {
            rest = rest.trim_start();
            if rest.is_empty() {
                break;
            }
            let (key, after) = rest.split_once("=\"")?;
            let (value, after) = after.split_once('"')?;
            match key {
                "name" => name = Some(value.to_string()),
                "default" => default = Some(value.to_string()),
                _ => {}
            }
            rest = after;
        }
        Some(Marker::Argument(Argument {
            name: name.filter(|n| !n.is_empty())?,
            default,
        }))
    }

    /// Mismo hueco: un argumento repetido comparte valor aunque no repita su `default`.
    fn same(&self, other: &Marker) -> bool {
        match (self, other) {
            (Marker::Argument(a), Marker::Argument(b)) => a.name == b.name,
            _ => self == other,
        }
    }
}

/// Un trozo del prompt: texto literal o un marcador.
enum Piece<'a> {
    Text(&'a str),
    Marker(Marker),
}

/// Parte el prompt en una sola pasada: lo que no es un marcador admitido queda literal.
fn pieces(template: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let marker = braced(&rest[start..]).and_then(|inner| Some((inner, Marker::parse(inner)?)));
        match marker {
            Some((inner, marker)) => {
                out.push(Piece::Text(&rest[..start]));
                out.push(Piece::Marker(marker));
                rest = &rest[start + inner.len() + 2..];
            }
            None => {
                out.push(Piece::Text(&rest[..=start]));
                rest = &rest[start + 1..];
            }
        }
    }
    out.push(Piece::Text(rest));
    out
}

/// El contenido de `{…}` al inicio de `s`, en una sola línea y sin otra `{` dentro.
fn braced(s: &str) -> Option<&str> {
    let end = s[1..].find(['{', '}', '\n'])? + 1;
    (s.as_bytes()[end] == b'}').then(|| &s[1..end])
}

/// Los marcadores con forma de Raycast (`{snippet}`, `{browser-tab name="…"}`) que Zapdos
/// no rellena: quedan como texto literal. En orden y sin repetir.
pub fn unsupported_markers(prompt: &str) -> Vec<&str> {
    let mut found: Vec<&str> = Vec::new();
    for (start, _) in prompt.match_indices('{') {
        let Some(inner) = braced(&prompt[start..]) else {
            continue;
        };
        let word = inner.split(' ').next().unwrap_or_default();
        let looks_like = word.starts_with(|c: char| c.is_ascii_lowercase())
            && word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        let text = &prompt[start..start + inner.len() + 2];
        if looks_like && Marker::parse(inner).is_none() && !found.contains(&text) {
            found.push(text);
        }
    }
    found
}

/// Acción primaria de Enter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    #[default]
    Paste,
    Copy,
}

fn yes() -> bool {
    true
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

/// Qué cambiar por cada clave de la sintaxis v1, que ya no existe.
const LEGACY: [(&str, &str); 4] = [
    (
        "provider",
        "`provider` y `[[provider]]` ya no existen: el proveedor sale del modelo; borra la sección y elige el modelo con `model`",
    ),
    (
        "input",
        "`input` ya no existe: pon `{selection}` o `{clipboard}` en el prompt",
    ),
    (
        "temperature",
        "`temperature` ya no existe: usa `effort` (low, medium o high)",
    ),
    (
        "system",
        "`system` ya no existe: pon las instrucciones en `prompt`",
    ),
];

/// La lista de ids del registro, para los mensajes de error.
fn model_ids() -> String {
    MODELS.map(|m| m.id).join(", ")
}

impl Config {
    pub fn parse(src: &str) -> Result<Config, ConfigError> {
        let mut config: Config = toml::from_str(src).map_err(|e| {
            let legacy = LEGACY
                .iter()
                .find(|(key, _)| e.message().starts_with(&format!("unknown field `{key}`")));
            ConfigError {
                line: e.span().map(|s| line_of(src, s.start)),
                message: legacy.map_or_else(|| e.message().to_string(), |(_, m)| m.to_string()),
            }
        })?;
        let err = |at: &Spanned<String>, message: String| ConfigError {
            line: Some(line_of(src, at.span().start)),
            message,
        };
        let unknown = |at: &Spanned<String>| {
            err(
                at,
                format!(
                    "el modelo `{}` no está en el registro: usa {}",
                    at.get_ref(),
                    model_ids()
                ),
            )
        };
        let default = match &config.default_model {
            Some(m) => models::find(m.get_ref()).ok_or_else(|| unknown(m))?,
            None => default_model(),
        };
        let mut commands = HashSet::new();
        for c in &mut config.commands {
            if !commands.insert(c.id.get_ref()) {
                return Err(err(
                    &c.id,
                    format!("comando `{}` duplicado", c.id.get_ref()),
                ));
            }
            c.registry_model = match &c.model {
                Some(m) => models::find(m.get_ref()).ok_or_else(|| unknown(m))?,
                None => default,
            };
            if let Some(effort) = &c.effort {
                let model = c.registry_model;
                if !model.efforts.contains(&effort.get_ref().as_str()) {
                    return Err(err(
                        effort,
                        format!(
                            "{} no admite el esfuerzo `{}`: usa {}",
                            model.name,
                            effort.get_ref(),
                            model.efforts.join(", ")
                        ),
                    ));
                }
            }
            if let Some(name) = legacy_variable(c.prompt.get_ref()) {
                let new = match name {
                    "selection" | "clipboard" | "argument" => format!("`{{{name}}}`"),
                    _ => "`{selection}` o `{clipboard}`".to_string(),
                };
                return Err(err(
                    &c.prompt,
                    format!("`{{{{{name}}}}}` ya no existe: usa {new}"),
                ));
            }
        }
        Ok(config)
    }

    pub fn command(&self, id: &str) -> Option<&Command> {
        self.commands.iter().find(|c| c.id.get_ref() == id)
    }
}

/// La primera variable `{{nombre}}` de la sintaxis v1 en una plantilla.
fn legacy_variable(template: &str) -> Option<&str> {
    let start = template.find("{{")? + 2;
    let len = template[start..].find("}}")?;
    Some(template[start..start + len].trim())
}

/// Contenido de un `commands.toml` recién creado: válido, con el modelo predeterminado y el
/// atajo del launcher a la vista para que Ajustes pueda cambiarlos, y tres ejemplos.
const SEED: &str = r#"# Comandos de Zapdos. Cada [[command]] puede llevar su propio `hotkey`.
# Marcadores del prompt: {selection} (texto seleccionado) y {clipboard}.

default_model = "claude-haiku-5-5"

[launcher]
hotkey = "Alt+Space"

[[command]]
id = "mejorar-redaccion"
title = "Mejorar redacción"
prompt = """Mejora la redacción del texto: corrige la ortografía y la gramática y hazlo más claro, \
sin cambiar su significado ni su idioma. Devuelve solo el texto mejorado.

{selection}"""

[[command]]
id = "explicar"
title = "Explicar de forma simple"
output = "copy"
prompt = """Explica el texto de forma simple, como a alguien que no conoce el tema, en el idioma \
del texto y en pocas frases.

{selection}"""

[[command]]
id = "traducir-ingles"
title = "Traducir al inglés"
prompt = """Traduce el texto al inglés. Conserva el tono y el formato. Devuelve solo la traducción.

{selection}"""
"#;

/// Crea `path` (y su carpeta) con `SEED` si no existe; nunca pisa un archivo existente.
pub fn seed(path: &Path) -> std::io::Result<()> {
    use std::io::{ErrorKind, Write};
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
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

/// Escribe `default_model` sin tocar comentarios ni formato (Ajustes → IA). Solo acepta
/// modelos del registro (ADR-0004).
pub fn set_default_model(src: &str, model: &str) -> Result<String, String> {
    if models::find(model).is_none() {
        return Err(format!("el modelo `{model}` no está en el registro"));
    }
    let mut doc: toml_edit::DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    set_value(doc.as_table_mut(), "default_model", model.into());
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

/// Los textos capturados para los marcadores de una Invocación.
#[derive(Debug, Default, Clone)]
pub struct Inputs {
    pub selection: Option<String>,
    pub clipboard: Option<String>,
    /// Lo escrito en los campos del launcher, por nombre de argumento.
    pub arguments: HashMap<String, String>,
}

impl Inputs {
    /// El valor de `marker` (un argumento vacío toma su `default`); `None` si está vacío.
    pub fn get<'a>(&'a self, marker: &'a Marker) -> Option<&'a str> {
        let value = match marker {
            Marker::Selection => self.selection.as_deref(),
            Marker::Clipboard => self.clipboard.as_deref(),
            Marker::Argument(a) => (self.arguments.get(&a.name).map(String::as_str))
                .filter(|s| !s.is_empty())
                .or(a.default.as_deref()),
        };
        value.filter(|s| !s.is_empty())
    }
}

impl Command {
    /// Los marcadores del prompt, en orden y sin repetir.
    pub fn markers(&self) -> Vec<Marker> {
        let mut found: Vec<Marker> = Vec::new();
        for piece in pieces(self.prompt.get_ref()) {
            if let Piece::Marker(m) = piece
                && !found.iter().any(|f| f.same(&m))
            {
                found.push(m);
            }
        }
        found
    }

    /// Los argumentos del prompt, en orden y sin repetir.
    pub fn arguments(&self) -> Vec<Argument> {
        (self.markers().into_iter())
            .filter_map(|m| match m {
                Marker::Argument(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    /// El prompt con sus marcadores rellenos, o el primer marcador vacío (no se envía).
    /// El texto insertado no se vuelve a interpretar.
    pub fn render_prompt(&self, inputs: &Inputs) -> Result<String, Marker> {
        let markers = self.markers();
        if let Some(m) = markers.iter().find(|m| inputs.get(m).is_none()) {
            return Err(m.clone());
        }
        let mut out = String::new();
        for piece in pieces(self.prompt.get_ref()) {
            match piece {
                Piece::Text(t) => out.push_str(t),
                // El primero con ese nombre: un argumento repetido usa su `default`.
                Piece::Marker(m) => {
                    let first = markers
                        .iter()
                        .find(|f| f.same(&m))
                        .expect("está en markers");
                    out.push_str(inputs.get(first).unwrap_or_default());
                }
            }
        }
        Ok(out)
    }

    /// El modelo del registro que usa: el suyo o el predeterminado.
    pub fn registry_model(&self) -> &'static Model {
        self.registry_model
    }

    /// El esfuerzo de razonamiento, si el comando fija uno.
    pub fn effort(&self) -> Option<&str> {
        self.effort.as_ref().map(|e| e.get_ref().as_str())
    }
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
            "{VALID}\n[[command]]\nid = \"nuevo\"\ntitle = \"Nuevo\"\nprompt = \"{{selection}}\"\n"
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
    fn sin_commands_toml_se_siembra_uno_con_tres_ejemplos_sobre_la_seleccion_y_haiku() {
        let dir = std::env::temp_dir().join(format!("zapdos-seed-{}", std::process::id()));
        let path = dir.join("nueva/commands.toml");
        seed(&path).unwrap();
        let live = ConfigHandle::new(path.clone());
        let config = live.reload().unwrap().expect("válido");
        assert_eq!(config.launcher.effective_hotkey(), "Alt+Space");
        assert_eq!(
            config.default_model.as_ref().map(|m| m.get_ref().as_str()),
            Some("claude-haiku-5-5")
        );
        let titles: Vec<_> = config.commands.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Mejorar redacción",
                "Explicar de forma simple",
                "Traducir al inglés"
            ]
        );
        for c in &config.commands {
            assert_eq!(c.markers(), [Marker::Selection], "{}", c.title);
            assert_eq!(c.registry_model().id, "claude-haiku-5-5");
        }
        let config = live
            .edit(|src| set_hotkey(src, None, "Ctrl+Alt+K"))
            .unwrap()
            .expect("cambió");
        assert_eq!(config.launcher.effective_hotkey(), "Ctrl+Alt+K");
        seed(&path).unwrap(); // no pisa el archivo del usuario
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("Ctrl+Alt+K")
        );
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

    #[test]
    fn elegir_el_modelo_predeterminado_solo_cambia_su_valor_y_conserva_comentarios() {
        let src = format!("default_model = \"claude-haiku-5-5\"  # el rápido\n{COMMENTED}");
        let out = set_default_model(&src, "claude-opus-5-5").unwrap();
        assert_eq!(out, src.replace("claude-haiku-5-5", "claude-opus-5-5"));
        // Sin la clave, se añade en la raíz, antes de las tablas; el resto queda igual.
        let added = set_default_model(COMMENTED, "claude-sonnet-5-5").unwrap();
        assert_eq!(
            added,
            format!("default_model = \"claude-sonnet-5-5\"\n{COMMENTED}")
        );
    }

    #[test]
    fn un_modelo_fuera_del_registro_no_se_escribe() {
        assert_eq!(
            set_default_model(COMMENTED, "gpt-4o-mini").unwrap_err(),
            "el modelo `gpt-4o-mini` no está en el registro"
        );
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

    const VALID: &str = r#"default_model = "claude-sonnet-5-5"

[launcher]
hotkey = "Alt+Space"
hotkey_macos = "Alt+Space"

[tray]
visible = false

[[command]]
id = "fix"
title = "Corregir"
model = "claude-opus-5-5"
effort = "high"
output = "copy"
prompt = "Corrige: {selection}"
keywords = ["ortografía"]
strip_code_fence = true

[[command]]
id = "eco"
title = "Eco"
prompt = "{clipboard}"
"#;

    fn error(src: &str) -> ConfigError {
        Config::parse(src).unwrap_err()
    }

    #[test]
    fn configuracion_valida_se_carga_con_todas_las_secciones() {
        let c = Config::parse(VALID).unwrap();
        assert_eq!(c.launcher.hotkey.as_deref(), Some("Alt+Space"));
        assert!(!c.status_icon.visible);
        let cmd = c.command("fix").unwrap();
        assert_eq!(cmd.output, Output::Copy);
        assert_eq!(cmd.registry_model().id, "claude-opus-5-5");
        assert_eq!(cmd.effort(), Some("high"));
        assert!(cmd.strip_code_fence);
        // Sin `model`, el predeterminado del archivo; sin `effort`, ninguno.
        let eco = c.command("eco").unwrap();
        assert_eq!(eco.registry_model().id, "claude-sonnet-5-5");
        assert_eq!(eco.effort(), None);
        assert_eq!(eco.output, Output::Paste);
    }

    #[test]
    fn sin_default_model_se_usa_haiku_y_la_bandeja_es_visible() {
        let c = Config::parse("[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"x\"\n").unwrap();
        assert!(c.status_icon.visible);
        assert_eq!(c.commands[0].registry_model().id, "claude-haiku-5-5");
    }

    #[test]
    fn un_modelo_fuera_del_registro_es_un_error_con_su_linea() {
        let e = error(&VALID.replace("\"claude-opus-5-5\"", "\"gpt-4o-mini\""));
        assert_eq!(e.line, Some(13));
        assert!(e.message.contains("gpt-4o-mini"), "{e}");
        assert!(e.message.contains("claude-haiku-5-5"), "{e}");
        let e = error(&VALID.replace("\"claude-sonnet-5-5\"", "\"llama3.2\""));
        assert_eq!(e.line, Some(1));
    }

    #[test]
    fn un_esfuerzo_que_el_modelo_no_admite_es_un_error_con_su_linea() {
        let e = error(&VALID.replace("\"high\"", "\"max\""));
        assert_eq!(e.line, Some(14));
        assert!(e.message.contains("`max`"), "{e}");
        assert!(e.message.contains("low, medium, high"), "{e}");
    }

    #[test]
    fn la_sintaxis_v1_dice_que_cambiar_con_su_linea() {
        let cases = [
            (
                "[[provider]]\nid = \"anthropic\"\nkind = \"anthropic\"\n",
                1,
                "`model`",
            ),
            (
                "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"x\"\ninput = [\"selection\"]\n",
                5,
                "`{selection}` o `{clipboard}`",
            ),
            (
                "[[command]]\nid = \"c\"\ntitle = \"C\"\nprovider = \"p\"\nprompt = \"x\"\n",
                4,
                "`model`",
            ),
            (
                "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"x\"\ntemperature = 0.2\n",
                5,
                "`effort`",
            ),
            (
                "[[command]]\nid = \"c\"\ntitle = \"C\"\nsystem = \"s\"\nprompt = \"x\"\n",
                4,
                "en `prompt`",
            ),
            (
                "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"T: {{input}}\"\n",
                4,
                "`{{input}}` ya no existe: usa `{selection}` o `{clipboard}`",
            ),
            (
                "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"{{ clipboard }}\"\n",
                4,
                "usa `{clipboard}`",
            ),
        ];
        for (src, line, hint) in cases {
            let e = error(src);
            assert_eq!(e.line, Some(line), "{src}: {e}");
            assert!(e.message.contains(hint), "{src}: {e}");
        }
    }

    #[test]
    fn errores_de_sintaxis_y_de_tipo_indican_la_linea() {
        assert_eq!(error("[tray]\nvisible = sí\n").line, Some(2));
        assert_eq!(error("[launcher]\nhotkey = 3\n").line, Some(2));
        assert_eq!(error("\n[tray]\ncolor = \"rojo\"\n").line, Some(3));
        let bad_output = VALID.replace("\"copy\"", "\"replace\"");
        assert_eq!(error(&bad_output).line, Some(15));
    }

    #[test]
    fn falta_un_campo_obligatorio_indica_el_comando() {
        let e = error(&VALID.replace("prompt = \"{clipboard}\"\n", ""));
        assert!(e.message.contains("prompt"), "{e}");
        assert_eq!(e.line, Some(20));
    }

    #[test]
    fn comando_duplicado_indica_la_segunda_definicion() {
        let dup = format!("{VALID}\n[[command]]\nid = \"fix\"\ntitle = \"Otra\"\nprompt = \"x\"\n");
        let e = error(&dup);
        assert_eq!(e.line, Some(26));
        assert!(e.message.contains("duplicado"), "{e}");
    }

    fn command(prompt: &str) -> Command {
        let src = format!("[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = '''{prompt}'''\n");
        Config::parse(&src).unwrap().commands.remove(0)
    }

    fn inputs(selection: &str, clipboard: &str) -> Inputs {
        Inputs {
            selection: Some(selection.into()),
            clipboard: Some(clipboard.into()),
            ..Inputs::default()
        }
    }

    #[test]
    fn el_prompt_declara_sus_marcadores_en_orden_y_sin_repetir() {
        let cmd = command("{clipboard} y {selection}, otra vez {clipboard}");
        assert_eq!(cmd.markers(), [Marker::Clipboard, Marker::Selection]);
        assert_eq!(command("Sin marcadores").markers(), []);
    }

    fn arg(name: &str, default: Option<&str>) -> Marker {
        Marker::Argument(Argument {
            name: name.into(),
            default: default.map(Into::into),
        })
    }

    #[test]
    fn los_argumentos_con_nombre_salen_en_orden_sin_repetir_y_con_su_default() {
        let cmd = command(
            r#"{argument name="tono" default="formal"} {selection} {argument name="texto"} {argument name="tono"}"#,
        );
        assert_eq!(
            cmd.markers(),
            [
                arg("tono", Some("formal")),
                Marker::Selection,
                arg("texto", None)
            ]
        );
        // `{argument}` sin nombre es un argumento más (el de la v1).
        assert_eq!(command("{argument}").markers(), [arg("argumento", None)]);
    }

    #[test]
    fn los_marcadores_no_admitidos_quedan_literales_y_se_reportan() {
        let prompt = r#"{snippet name="firma"} {browser-tab} {"json": 1} {snippet name="firma"} {argument sin-comillas} {selection}"#;
        let cmd = command(prompt);
        assert_eq!(cmd.markers(), [Marker::Selection]);
        assert_eq!(
            unsupported_markers(prompt),
            [
                r#"{snippet name="firma"}"#,
                "{browser-tab}",
                "{argument sin-comillas}"
            ]
        );
        let inputs = Inputs {
            selection: Some("sel".into()),
            ..Inputs::default()
        };
        assert_eq!(
            cmd.render_prompt(&inputs).unwrap(),
            r#"{snippet name="firma"} {browser-tab} {"json": 1} {snippet name="firma"} {argument sin-comillas} sel"#
        );
    }

    #[test]
    fn cada_argumento_se_rellena_por_nombre_y_el_vacio_usa_su_default() {
        let cmd =
            command(r#"{argument name="a"}+{argument name="b" default="B"}+{argument name="a"}"#);
        let mut inputs = Inputs::default();
        inputs.arguments.insert("a".into(), "uno".into());
        assert_eq!(cmd.render_prompt(&inputs).unwrap(), "uno+B+uno");
        inputs.arguments.insert("b".into(), "dos".into());
        assert_eq!(cmd.render_prompt(&inputs).unwrap(), "uno+dos+uno");
        // Vacío y sin `default`: no hay prompt y se nombra el argumento.
        inputs.arguments.insert("a".into(), String::new());
        assert_eq!(cmd.render_prompt(&inputs), Err(arg("a", None)));
        assert_eq!(arg("a", None).empty_message(), "Falta el argumento «a»");
    }

    #[test]
    fn cada_marcador_se_rellena_con_su_valor() {
        let cmd = command("s={selection} c={clipboard}");
        assert_eq!(
            cmd.render_prompt(&inputs("sel", "clip")).unwrap(),
            "s=sel c=clip"
        );
        // Sin marcadores, el prompt se envía tal cual.
        assert_eq!(
            command("Di hola").render_prompt(&Inputs::default()),
            Ok("Di hola".to_string())
        );
    }

    #[test]
    fn un_marcador_vacio_impide_el_prompt_y_se_nombra() {
        let cmd = command("{selection} / {clipboard}");
        assert_eq!(
            cmd.render_prompt(&inputs("", "clip")),
            Err(Marker::Selection)
        );
        assert_eq!(
            cmd.render_prompt(&inputs("sel", "")),
            Err(Marker::Clipboard)
        );
        // Ya no hay respaldo: con selección, el clipboard no cuenta si el prompt no lo pide.
        assert_eq!(
            command("{selection}").render_prompt(&inputs("", "clip")),
            Err(Marker::Selection)
        );
    }

    #[test]
    fn otras_llaves_quedan_literales_y_el_texto_insertado_no_se_reinterpreta() {
        let cmd = command("{\"json\": 1} {snippet} {selection}");
        assert_eq!(
            cmd.render_prompt(&inputs("{clipboard}", "secreto"))
                .unwrap(),
            "{\"json\": 1} {snippet} {clipboard}"
        );
    }
}
