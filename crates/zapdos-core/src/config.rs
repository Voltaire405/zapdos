pub mod raycast;

use crate::models::{self, DEFAULT_EFFORT, EFFORTS, Model, Registry};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use toml::Spanned;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Sin él, `models::DEFAULT_MODEL`.
    pub default_model: Option<Spanned<String>>,
    /// Sin él, `models::DEFAULT_EFFORT`.
    default_effort: Option<Spanned<String>>,
    /// Lo fija `parse`.
    #[serde(skip, default = "default_model")]
    registry_default: &'static Model,
    #[serde(default)]
    pub launcher: Launcher,
    #[serde(default)]
    pub notes: Notes,
    #[serde(default)]
    pub clipboard: ClipboardHistory,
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

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notes {
    /// Tras `Config::parse`, el atajo efectivo: el de `[notes]` o `DEFAULT_NOTES_HOTKEY` si
    /// ningún otro atajo lo usa (`None`: sin atajo).
    pub hotkey: Option<String>,
}

/// Sin atajo salvo que se indique.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipboardHistory {
    pub hotkey: Option<String>,
}

pub const DEFAULT_NOTES_HOTKEY: &str = "Alt+Cmd+N";

pub const DEFAULT_LAUNCHER_HOTKEY: &str = "Alt+Space";

impl Launcher {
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
    pub model: Option<Spanned<String>>,
    /// Sin él, el predeterminado.
    pub effort: Option<Spanned<String>>,
    pub prompt: Spanned<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub strip_code_fence: bool,
    /// Lo fija `parse`: `model` o el predeterminado.
    #[serde(skip, default = "default_model")]
    registry_model: &'static Model,
    /// Lo fija `parse`: `effort` o el predeterminado.
    #[serde(skip)]
    chosen_effort: &'static str,
}

fn default_model() -> &'static Model {
    models::current().default_model()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marker {
    Selection,
    Clipboard,
    /// `{selection|clipboard}`: un solo hueco con dos fuentes; el usuario elige una en el
    /// launcher y, sin elegir, vale la primera.
    Either(Vec<Marker>),
    Argument(Argument),
}

/// `{argument name="…" default="…"}`, con la sintaxis de Raycast.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Argument {
    pub name: String,
    /// Valor si el campo queda vacío; sin él, vacío bloquea la invocación.
    pub default: Option<String>,
}

/// El nombre de `{argument}` sin `name` (el argumento único de la v1).
const BARE_ARGUMENT: &str = "argumento";

impl Marker {
    pub fn empty_message(&self) -> String {
        match self {
            Marker::Selection => "No hay texto seleccionado".into(),
            Marker::Clipboard => "El clipboard no tiene texto ni imagen".into(),
            Marker::Either(alts) => alts[0].empty_message(),
            Marker::Argument(a) => format!("Falta el argumento «{}»", a.name),
        }
    }

    fn parse(inner: &str) -> Option<Marker> {
        if !inner.starts_with("argument")
            && let Some((a, b)) = inner.split_once('|')
        {
            let source = |s: &str| {
                Marker::parse(s.trim())
                    .filter(|m| matches!(m, Marker::Selection | Marker::Clipboard))
            };
            let (a, b) = (source(a)?, source(b)?);
            return (a != b).then(|| Marker::Either(vec![a, b]));
        }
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

    /// El id de la fuente (`selection`, `clipboard`) tal como viaja entre el launcher y Rust.
    pub fn source_id(&self) -> Option<&'static str> {
        match self {
            Marker::Selection => Some("selection"),
            Marker::Clipboard => Some("clipboard"),
            _ => None,
        }
    }

    pub fn from_source(id: &str) -> Option<Marker> {
        [Marker::Selection, Marker::Clipboard]
            .into_iter()
            .find(|m| m.source_id() == Some(id))
    }

    /// Mismo hueco: un argumento repetido comparte valor aunque no repita su `default`.
    fn same(&self, other: &Marker) -> bool {
        match (self, other) {
            (Marker::Argument(a), Marker::Argument(b)) => a.name == b.name,
            _ => self == other,
        }
    }
}

enum Piece<'a> {
    Text(&'a str),
    Marker(Marker),
}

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

/// Con forma de Raycast (`{snippet}`, `{browser-tab name="…"}`): quedan como texto literal.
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    #[default]
    Paste,
    Copy,
}

fn yes() -> bool {
    true
}

/// `line` es 1-based.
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

fn model_ids(registry: &'static Registry) -> String {
    let ids: Vec<_> = registry.offered().map(|m| m.id).collect();
    ids.join(", ")
}

/// Si el modelo que se use no admite uno válido, no es un error: usa el más cercano
/// (`Model::effort`).
pub(crate) fn check_effort(effort: &str) -> Result<&'static str, String> {
    (EFFORTS.iter().copied().find(|e| *e == effort)).ok_or_else(|| {
        format!(
            "el esfuerzo `{effort}` no existe: usa {}",
            EFFORTS.join(", ")
        )
    })
}

impl Config {
    pub fn parse(src: &str) -> Result<Config, ConfigError> {
        Config::parse_with(src, models::current())
    }

    pub(crate) fn parse_with(
        src: &str,
        registry: &'static Registry,
    ) -> Result<Config, ConfigError> {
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
                    model_ids(registry)
                ),
            )
        };
        let default = match &config.default_model {
            Some(m) => registry.find(m.get_ref()).ok_or_else(|| unknown(m))?,
            None => registry.default_model(),
        };
        config.registry_default = default;
        let default_effort = match &config.default_effort {
            Some(e) => check_effort(e.get_ref()).map_err(|m| err(e, m))?,
            None => DEFAULT_EFFORT,
        };
        let mut commands = HashSet::new();
        let mut hotkeys = vec![("Launcher".to_string(), config.launcher.effective_hotkey())];
        if let Some(h) = &config.notes.hotkey {
            if let Some((owner, _)) = hotkeys.iter().find(|(_, o)| same_hotkey(o, h)) {
                return Err(ConfigError {
                    line: None,
                    message: format!("el atajo `{h}` de `[notes]` ya lo usa «{owner}»"),
                });
            }
            hotkeys.push(("Zapdos Notes".to_string(), h));
        }
        if let Some(h) = &config.clipboard.hotkey {
            if let Some((owner, _)) = hotkeys.iter().find(|(_, o)| same_hotkey(o, h)) {
                return Err(ConfigError {
                    line: None,
                    message: format!("el atajo `{h}` de `[clipboard]` ya lo usa «{owner}»"),
                });
            }
            hotkeys.push(("Historial del portapapeles".to_string(), h));
        }
        for c in &mut config.commands {
            if !commands.insert(c.id.get_ref()) {
                return Err(err(
                    &c.id,
                    format!("comando `{}` duplicado", c.id.get_ref()),
                ));
            }
            if let Some(h) = &c.hotkey {
                if let Some((owner, _)) = hotkeys.iter().find(|(_, o)| same_hotkey(o, h)) {
                    return Err(err(
                        &c.id,
                        format!("el atajo `{h}` de `{}` ya lo usa «{owner}»", c.id.get_ref()),
                    ));
                }
                hotkeys.push((c.title.clone(), h));
            }
            c.registry_model = match &c.model {
                Some(m) => registry.find(m.get_ref()).ok_or_else(|| unknown(m))?,
                None => default,
            };
            c.chosen_effort = match &c.effort {
                Some(e) => check_effort(e.get_ref()).map_err(|m| err(e, m))?,
                None => default_effort,
            };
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
        // El atajo predeterminado nunca invalida una configuración: si ya es de otro, no hay.
        let taken = hotkeys
            .iter()
            .any(|(_, h)| same_hotkey(h, DEFAULT_NOTES_HOTKEY));
        if config.notes.hotkey.is_none() && !taken {
            config.notes.hotkey = Some(DEFAULT_NOTES_HOTKEY.to_string());
        }
        Ok(config)
    }

    pub fn registry_default(&self) -> &'static Model {
        self.registry_default
    }

    /// El elegido; cada modelo usa el más cercano que admite (`Model::effort`).
    pub fn default_effort(&self) -> &str {
        (self.default_effort.as_ref()).map_or(DEFAULT_EFFORT, |e| e.get_ref())
    }

    /// El formulario de «Crear comando», con los predeterminados ya elegidos.
    pub fn new_draft(&self) -> Draft {
        let model = self.registry_default;
        Draft {
            model: Some(model.id.into()),
            effort: model.effort(self.default_effort()).map(String::from),
            ..Draft::default()
        }
    }

    pub fn command(&self, id: &str) -> Option<&Command> {
        self.commands.iter().find(|c| c.id.get_ref() == id)
    }

    pub fn hotkey_of(&self, owner: HotkeyOwner) -> Option<&str> {
        match owner {
            HotkeyOwner::Launcher => Some(self.launcher.effective_hotkey()),
            HotkeyOwner::Notes => self.notes.hotkey.as_deref(),
            HotkeyOwner::Clipboard => self.clipboard.hotkey.as_deref(),
            HotkeyOwner::Command(id) => self.command(id)?.hotkey.as_deref(),
        }
    }
}

/// Si dos atajos son el mismo aunque se escriban distinto (`Ctrl+Alt+U` y
/// `Control+Option+KeyU`): mismos modificadores y misma tecla, sin mayúsculas.
/// ponytail: imita los alias de `global-hotkey` (modificadores, `Key…`, `Digit…`) sin
/// depender de él en el núcleo; un alias de tecla nuevo allí habría que añadirlo aquí.
pub fn same_hotkey(a: &str, b: &str) -> bool {
    fn normal(hotkey: &str) -> (Vec<&'static str>, String) {
        let mut mods = Vec::new();
        let mut key = String::new();
        for token in hotkey.split('+').map(|t| t.trim().to_uppercase()) {
            match token.as_str() {
                "OPTION" | "ALT" => mods.push("alt"),
                "CONTROL" | "CTRL" => mods.push("ctrl"),
                "SHIFT" => mods.push("shift"),
                "COMMAND" | "CMD" | "SUPER" | "META" | "COMMANDORCONTROL" | "COMMANDORCTRL"
                | "CMDORCTRL" | "CMDORCONTROL" => mods.push("cmd"),
                _ => {
                    key = match token.strip_prefix("KEY").or(token.strip_prefix("DIGIT")) {
                        Some(k) if k.len() == 1 => k.to_string(),
                        _ => token,
                    }
                }
            }
        }
        mods.sort_unstable();
        mods.dedup();
        (mods, key)
    }
    normal(a) == normal(b)
}

/// La primera variable `{{nombre}}` de la sintaxis v1 en una plantilla.
fn legacy_variable(template: &str) -> Option<&str> {
    let start = template.find("{{")? + 2;
    let len = template[start..].find("}}")?;
    Some(template[start..start + len].trim())
}

const SEED: &str = r#"# Comandos de Zapdos. Cada [[command]] puede llevar su propio `hotkey`.
# Marcadores del prompt: {selection} (la selección) y {clipboard}.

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

/// El `commands.toml` que creaba la 0.1.0.
const SEED_0_1: &str = "# Comandos de Zapdos. Cada [[command]] puede llevar su propio `hotkey`.\n\n[launcher]\nhotkey = \"Alt+Space\"\n";

/// También reemplaza la semilla de la 0.1.0 sin tocar; nunca pisa un archivo que el usuario
/// haya editado.
pub fn seed(path: &Path) -> std::io::Result<()> {
    seed_with_profile(path, false)
}

/// En desarrollo, los atajos iniciales dejan libres los de la aplicación instalada.
pub fn seed_with_profile(path: &Path, dev: bool) -> std::io::Result<()> {
    use std::io::{ErrorKind, Write};
    let initial = if dev {
        SEED.replace("Alt+Space", "Ctrl+Alt+Space") + "\n[notes]\nhotkey = \"Ctrl+Alt+Cmd+N\"\n"
    } else {
        SEED.to_owned()
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::read_to_string(path).is_ok_and(|s| s == SEED_0_1) {
        return std::fs::write(path, initial);
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut f) => f.write_all(initial.as_bytes()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// Seguro entre hilos: `current` nunca espera a una lectura del disco.
pub struct ConfigHandle {
    path: PathBuf,
    /// Su lock serializa lecturas y escrituras del archivo.
    file: Mutex<Seen>,
    /// Una versión inválida no la sustituye.
    current: Mutex<Option<Arc<Config>>>,
}

#[derive(Default)]
struct Seen {
    /// Sin cambios no se vuelve a validar.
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

    /// Vuelve a validarlo aunque no haya cambiado: el Registro de modelos es otro.
    pub fn revalidate(&self) -> Result<Option<Arc<Config>>, ConfigError> {
        let mut seen = self.file.lock().unwrap_or_else(|e| e.into_inner());
        *seen = Seen::default();
        self.poll(&mut seen)
    }

    /// Lo recarga sin que otra recarga lo vea a medias.
    pub fn edit(
        &self,
        edit: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Option<Arc<Config>>, String> {
        let mut seen = self.file.lock().unwrap_or_else(|e| e.into_inner());
        let src = std::fs::read_to_string(&self.path).map_err(|e| e.to_string())?;
        // Un archivo ya inválido (editado a mano) no se sobrescribe: el error trae su línea.
        Config::parse(&src).map_err(|e| e.to_string())?;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyOwner<'a> {
    Launcher,
    Notes,
    Clipboard,
    Command(&'a str),
}

/// Sin tocar comentarios ni formato. El launcher escribe en `hotkey_macos` si existe, porque
/// manda sobre `hotkey`.
pub fn set_hotkey(src: &str, owner: HotkeyOwner, hotkey: &str) -> Result<String, String> {
    use toml_edit::{DocumentMut, Value};
    let mut doc: DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    let table = match owner {
        HotkeyOwner::Launcher => section(&mut doc, "launcher")?,
        HotkeyOwner::Notes => section(&mut doc, "notes")?,
        HotkeyOwner::Clipboard => section(&mut doc, "clipboard")?,
        HotkeyOwner::Command(id) => command_table(&mut doc, id)? as &mut dyn toml_edit::TableLike,
    };
    let key = match (owner, table.contains_key("hotkey_macos")) {
        (HotkeyOwner::Launcher, true) => "hotkey_macos",
        _ => "hotkey",
    };
    set_value(table, key, Value::from(hotkey));
    Ok(doc.to_string())
}

/// Creada si no existe.
fn section<'a>(
    doc: &'a mut toml_edit::DocumentMut,
    name: &str,
) -> Result<&'a mut dyn toml_edit::TableLike, String> {
    use toml_edit::{Item, Table};
    doc.entry(name)
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| format!("`{name}` no es una tabla"))
}

fn command_table<'a>(
    doc: &'a mut toml_edit::DocumentMut,
    id: &str,
) -> Result<&'a mut toml_edit::Table, String> {
    let (commands, index) = command_at(doc, id)?;
    Ok(commands.get_mut(index).expect("índice de `command_at`"))
}

fn command_at<'a>(
    doc: &'a mut toml_edit::DocumentMut,
    id: &str,
) -> Result<(&'a mut toml_edit::ArrayOfTables, usize), String> {
    use toml_edit::Item;
    doc.get_mut("command")
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|a| {
            let i = a
                .iter()
                .position(|t| t.get("id").and_then(Item::as_str) == Some(id))?;
            Some((a, i))
        })
        .ok_or_else(|| format!("el comando `{id}` no existe"))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub title: String,
    pub prompt: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub output: Output,
    pub hotkey: Option<String>,
}

impl Draft {
    /// Con el modelo y el esfuerzo que se usan de verdad; sin los suyos, los predeterminados de
    /// `config`. Un id desconocido se queda: guardar lo señala.
    pub fn resolved(self, registry: &'static Registry, config: &Config) -> Draft {
        let used = match self.model.as_deref().filter(|m| !m.is_empty()) {
            None => config.registry_default(),
            Some(id) => match registry.find(id) {
                Some(m) => m,
                None => return self,
            },
        };
        let chosen = self.effort.as_deref().unwrap_or(config.default_effort());
        Draft {
            model: self.model.map(|_| used.id.into()),
            effort: used.effort(chosen).map(String::from),
            ..self
        }
    }
}

/// Devuelve el texto y el id.
pub fn create_command(src: &str, draft: &Draft) -> Result<(String, String), String> {
    use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};
    let mut doc: DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    let commands = doc
        .entry("command")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or("`command` no es una lista de tablas")?;
    let id = fresh_id(commands, &draft.title);
    let mut table = Table::new();
    table.insert("id", toml_edit::value(id.as_str()));
    write_draft(&mut table, draft)?;
    commands.push(table);
    Ok((doc.to_string(), id))
}

fn fresh_id(commands: &toml_edit::ArrayOfTables, title: &str) -> String {
    let taken: HashSet<&str> = commands
        .iter()
        .filter_map(|t| t.get("id")?.as_str())
        .collect();
    free_id(title, |id| taken.contains(id))
}

/// El slug del título, con sufijo `-2`, `-3`… si `taken` ya lo usa.
pub(super) fn free_id(title: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = slug(title);
    std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|id| !taken(id))
        .expect("los sufijos no se acaban")
}

/// Lo que el editor no edita (`keywords`…) se copia con sus comentarios.
pub fn duplicate_command(src: &str, from: &str, draft: &Draft) -> Result<(String, String), String> {
    let mut doc: toml_edit::DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    let (commands, index) = command_at(&mut doc, from)?;
    let mut table = commands.get(index).expect("índice de `command_at`").clone();
    let id = fresh_id(commands, &draft.title);
    // Los comentarios de encima del original son suyos; el id nuevo, sin su comentario.
    table.decor_mut().clear();
    table.set_position(None);
    table.insert("id", toml_edit::value(id.as_str()));
    write_draft(&mut table, draft)?;
    commands.push(table);
    Ok((doc.to_string(), id))
}

/// También quita los comentarios de encima de su tabla.
pub fn delete_command(src: &str, id: &str) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    let (commands, index) = command_at(&mut doc, id)?;
    commands.remove(index);
    Ok(doc.to_string())
}

/// El id no cambia: lo usan los recientes y los atajos.
pub fn update_command(src: &str, id: &str, draft: &Draft) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    write_draft(command_table(&mut doc, id)?, draft)?;
    Ok(doc.to_string())
}

/// Si `id` ya no existe (se borró tras dejar su Borrador), crea uno: el Borrador gana. Si
/// `from` se borró, también crea uno. Devuelve el texto y el id del comando guardado.
pub fn save_command(
    src: &str,
    id: Option<&str>,
    from: Option<&str>,
    draft: &Draft,
) -> Result<(String, String), String> {
    // A nivel de toml, no de `Config`: una configuración con otro error no debe duplicar el comando.
    let exists = |id: &str| {
        (src.parse::<toml_edit::DocumentMut>())
            .is_ok_and(|mut doc| command_at(&mut doc, id).is_ok())
    };
    match (id, from) {
        (Some(id), _) if exists(id) => update_command(src, id, draft).map(|out| (out, id.into())),
        (None, Some(from)) if exists(from) => duplicate_command(src, from, draft),
        _ => create_command(src, draft),
    }
}

/// El id de un título: minúsculas sin tildes y guiones («Mejorar redacción» →
/// `mejorar-redaccion`); `comando` si no queda nada.
fn slug(title: &str) -> String {
    let folded: String = crate::launcher::fold(title)
        .chars()
        .map(|c| match c {
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    let slug = folded.split_whitespace().collect::<Vec<_>>().join("-");
    if slug.is_empty() {
        "comando".into()
    } else {
        slug
    }
}

/// Conserva el comentario de línea de cada valor y quita los opcionales vacíos; `keywords` y
/// demás no se tocan.
fn write_draft(table: &mut dyn toml_edit::TableLike, draft: &Draft) -> Result<(), String> {
    use toml_edit::Value;
    let title = draft.title.trim();
    if title.is_empty() {
        return Err("el comando necesita un nombre".into());
    }
    if draft.prompt.trim().is_empty() {
        return Err("el comando necesita un prompt".into());
    }
    set_value(table, "title", Value::from(title));
    let output = match draft.output {
        Output::Paste => "paste",
        Output::Copy => "copy",
    };
    let optional = [
        ("model", draft.model.as_deref()),
        ("effort", draft.effort.as_deref()),
        ("hotkey", draft.hotkey.as_deref()),
        ("output", Some(output)),
    ];
    for (key, value) in optional {
        match value.filter(|v| !v.is_empty()) {
            Some(v) => set_value(table, key, Value::from(v)),
            None => drop(table.remove(key)),
        }
    }
    set_value(table, "prompt", Value::from(draft.prompt.as_str()));
    Ok(())
}

/// Sin tocar comentarios ni formato.
pub fn set_status_icon_visible(src: &str, visible: bool) -> Result<String, String> {
    use toml_edit::{DocumentMut, Value};
    let mut doc: DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    set_value(section(&mut doc, "tray")?, "visible", Value::from(visible));
    Ok(doc.to_string())
}

/// Sin tocar comentarios ni formato.
pub fn set_default_model(src: &str, model: &str) -> Result<String, String> {
    if models::find(model).is_none() {
        return Err(format!("el modelo `{model}` no está en el registro"));
    }
    let mut doc: toml_edit::DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    set_value(doc.as_table_mut(), "default_model", model.into());
    Ok(doc.to_string())
}

/// Sin tocar comentarios ni formato.
pub fn set_default_effort(src: &str, effort: &str) -> Result<String, String> {
    check_effort(effort)?;
    let mut doc: toml_edit::DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    set_value(doc.as_table_mut(), "default_effort", effort.into());
    Ok(doc.to_string())
}

/// Cambia el valor de `key` conservando su comentario de línea, o lo añade al final.
fn set_value(table: &mut dyn toml_edit::TableLike, key: &str, new: toml_edit::Value) {
    match table.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
        // El mismo texto conserva su forma (`'''`, `"""`…).
        Some(value) if value.as_str().is_some() && value.as_str() == new.as_str() => {}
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

#[derive(Debug, Default, Clone)]
pub struct Inputs {
    pub selection: Option<String>,
    pub clipboard: Option<String>,
    /// PNG del clipboard: va adjunta al prompt y basta para llenar `{clipboard}`.
    pub image: Option<Vec<u8>>,
    /// La fuente que el usuario eligió para los `{selection|clipboard}`; sin ella, la primera.
    pub pick: Option<Marker>,
    /// Por nombre de argumento.
    pub arguments: HashMap<String, String>,
}

impl Inputs {
    pub fn resolve<'a>(&'a self, marker: &'a Marker) -> &'a Marker {
        match marker {
            Marker::Either(alts) => alts
                .iter()
                .find(|a| Some(*a) == self.pick.as_ref())
                .unwrap_or(&alts[0]),
            m => m,
        }
    }

    pub fn get<'a>(&'a self, marker: &'a Marker) -> Option<&'a str> {
        let value = match self.resolve(marker) {
            Marker::Selection => self.selection.as_deref(),
            Marker::Clipboard => self.clipboard.as_deref(),
            Marker::Either(_) => None,
            Marker::Argument(a) => (self.arguments.get(&a.name).map(String::as_str))
                .filter(|s| !s.is_empty())
                .or(a.default.as_deref()),
        };
        value.filter(|s| !s.is_empty())
    }

    /// Sin valor que lo llene: una imagen basta para `{clipboard}` aunque no haya texto.
    fn missing(&self, marker: &Marker) -> bool {
        self.get(marker).is_none()
            && !(*self.resolve(marker) == Marker::Clipboard && self.image.is_some())
    }
}

impl Command {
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

    pub fn resolved(&self, pick: Option<&Marker>) -> Vec<Marker> {
        let inputs = Inputs {
            pick: pick.cloned(),
            ..Inputs::default()
        };
        let mut out: Vec<Marker> = Vec::new();
        for m in self.markers() {
            let m = inputs.resolve(&m).clone();
            if !out.iter().any(|o| o.same(&m)) {
                out.push(m);
            }
        }
        out
    }

    pub fn reads(&self, pick: Option<&Marker>) -> Vec<Marker> {
        (self.resolved(pick).into_iter())
            .filter(|m| !matches!(m, Marker::Argument(_)))
            .collect()
    }

    // ponytail: una sola elección por comando; con dos `{a|b}` distintos manda el primero.
    pub fn sources(&self) -> Vec<&'static str> {
        (self.markers().into_iter())
            .find_map(|m| match m {
                Marker::Either(alts) => Some(alts),
                _ => None,
            })
            .map_or(vec![], |alts| {
                alts.iter().filter_map(Marker::source_id).collect()
            })
    }

    pub fn arguments(&self) -> Vec<Argument> {
        (self.markers().into_iter())
            .filter_map(|m| match m {
                Marker::Argument(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    /// `Err`: el primer marcador vacío. El texto insertado no se vuelve a interpretar.
    pub fn render_prompt(&self, inputs: &Inputs) -> Result<String, Marker> {
        let markers = self.markers();
        if let Some(m) = markers.iter().find(|m| inputs.missing(m)) {
            return Err(inputs.resolve(m).clone());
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

    pub fn registry_model(&self) -> &'static Model {
        self.registry_model
    }

    pub fn draft(&self) -> Draft {
        Draft {
            title: self.title.clone(),
            prompt: self.prompt.get_ref().clone(),
            model: self.model.as_ref().map(|_| self.registry_model.id.into()),
            effort: self.effort().map(str::to_string),
            output: self.output,
            hotkey: self.hotkey.clone(),
        }
    }

    /// El suyo o el predeterminado, aunque su modelo no lo admita.
    pub fn chosen_effort(&self) -> &'static str {
        self.chosen_effort
    }

    /// El que se usa de verdad. `None`: su modelo no admite ninguno.
    pub fn effort(&self) -> Option<&'static str> {
        self.registry_model.effort(self.chosen_effort)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::tests::{entry, registry};

    #[test]
    fn selection_o_clipboard_es_un_hueco_con_dos_fuentes_en_orden() {
        let prompt = |p: &str| {
            let src = format!("[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = {p:?}\n");
            Config::parse(&src).unwrap()
        };
        let c = prompt("Di {selection|clipboard} y {argument name=\"a|b\"}");
        let c = &c.commands[0];
        assert_eq!(
            c.markers()[0],
            Marker::Either(vec![Marker::Selection, Marker::Clipboard])
        );
        assert_eq!(c.sources(), ["selection", "clipboard"]);
        assert_eq!(c.arguments()[0].name, "a|b");
        assert_eq!(c.reads(None), [Marker::Selection]);
        assert_eq!(c.reads(Some(&Marker::Clipboard)), [Marker::Clipboard]);
        let c = prompt("{clipboard | selection}");
        assert_eq!(c.commands[0].sources(), ["clipboard", "selection"]);
        // Repetida, vacía o con una fuente ajena: queda literal y sin radios.
        for bad in [
            "{selection|selection}",
            "{selection|}",
            "{selection|argument}",
        ] {
            let c = prompt(bad);
            assert!(c.commands[0].sources().is_empty(), "{bad}");
            assert!(
                c.commands[0]
                    .markers()
                    .iter()
                    .all(|m| !matches!(m, Marker::Either(_)))
            );
        }
    }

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
        assert!(
            live.revalidate().unwrap().is_some(),
            "salvo con otro Registro de modelos"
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
            .edit(|src| set_hotkey(src, HotkeyOwner::Launcher, "Ctrl+Alt+J"))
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
    fn con_el_toml_invalido_en_disco_editar_falla_con_su_linea_y_no_toca_el_archivo() {
        let path = std::env::temp_dir().join(format!("zapdos-bad-{}.toml", std::process::id()));
        let live = ConfigHandle::new(path.clone());
        let draft = draft("Nuevo", "{selection}");
        let cases = [
            (format!("{VALID}\n[[command]]\nid = 3\n"), 26),
            (VALID.replace("\"claude-opus-5-5\"", "\"gpt-4o-mini\""), 13),
            (VALID.replace("visible = false", "visible = sí"), 8),
        ];
        for (bad, line) in cases {
            std::fs::write(&path, &bad).unwrap();
            let e = live
                .edit(|src| create_command(src, &draft).map(|(out, _)| out))
                .unwrap_err();
            assert!(e.contains(&format!("línea {line}:")), "{e}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn crear_un_comando_lo_anade_al_final_con_un_id_del_nombre_sin_colisiones() {
        let src = VALID.replace("[tray]\nvisible = false\n", "")
            + "\n[tray]  # al final\nvisible = true\n";
        let mut d = draft("Mejorar redacción", "Mejora:\n\n{selection}");
        d.model = Some("claude-opus-5-6".into());
        d.effort = Some("high".into());
        d.output = Output::Copy;
        d.hotkey = Some("Ctrl+Alt+M".into());
        let (out, id) = create_command(&src, &d).unwrap();
        assert_eq!(id, "mejorar-redaccion");
        // Tras el último comando: el resto, con sus comentarios, no cambia.
        let (commands, tray) = src.split_at(src.find("\n[tray]").unwrap());
        assert!(out.starts_with(commands) && out.ends_with(tray), "{out}");
        let c = Config::parse(&out).unwrap();
        let cmd = c.command("mejorar-redaccion").unwrap();
        assert_eq!(cmd.draft(), d);
        // Otro con el mismo nombre (sin el atajo, que ya está en uso).
        let again = Draft { hotkey: None, ..d };
        let (out, id) = create_command(&out, &again).unwrap();
        assert_eq!(id, "mejorar-redaccion-2");
        // El marcador que inserta el editor («Argument» del menú `{`) es un argumento.
        let (with_arg, _) =
            create_command(&out, &draft("Arg", r#"Di {argument name="idioma"}"#)).unwrap();
        let parsed = Config::parse(&with_arg).unwrap();
        let args = parsed.commands.last().unwrap().arguments();
        assert_eq!(
            args.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["idioma"]
        );
        let (_, id) = create_command(&out, &draft("¿¡ !?", "x")).unwrap();
        assert_eq!(id, "comando");
        let (_, id) = create_command(COMMENTED, &draft("  Fix  ", "x")).unwrap();
        assert_eq!(id, "fix-2", "«fix» ya existe");
    }

    #[test]
    fn guardar_un_borrador_de_un_comando_borrado_lo_crea_como_comando_nuevo() {
        let src = delete_command(VALID, "fix").unwrap();
        assert!(Config::parse(&src).unwrap().command("fix").is_none());
        let d = draft("Corregir a medias", "arregla {selection}");
        let (out, id) = save_command(&src, Some("fix"), None, &d).unwrap();
        assert_eq!(id, "corregir-a-medias");
        assert_eq!(
            Config::parse(&out).unwrap().command(&id).unwrap().draft(),
            d
        );
    }

    #[test]
    fn guardar_la_copia_de_un_comando_borrado_crea_un_comando_nuevo() {
        let src = delete_command(VALID, "fix").unwrap();
        let d = draft("Copia a medias", "arregla {selection}");
        let (out, id) = save_command(&src, None, Some("fix"), &d).unwrap();
        assert_eq!(id, "copia-a-medias");
        assert_eq!(
            Config::parse(&out).unwrap().command(&id).unwrap().draft(),
            d
        );
    }

    #[test]
    fn guardar_un_borrador_sobrescribe_el_comando_aunque_el_toml_haya_cambiado() {
        let src = VALID.replace("title = \"Corregir\"", "title = \"Editado a mano\"");
        let d = draft("Del editor", "lo último que escribí");
        let (out, id) = save_command(&src, Some("fix"), None, &d).unwrap();
        assert_eq!(id, "fix", "el id no cambia");
        let cfg = Config::parse(&out).unwrap();
        assert_eq!(cfg.command("fix").unwrap().draft(), d);
        assert_eq!(
            cfg.commands.len(),
            Config::parse(&src).unwrap().commands.len()
        );
    }

    #[test]
    fn editar_un_comando_cambia_sus_campos_en_su_sitio_sin_cambiar_el_id() {
        let src = VALID.replace("output = \"copy\"", "output = \"copy\"  # mío");
        let mut d = Config::parse(&src).unwrap().command("fix").unwrap().draft();
        d.title = "Corregir texto".into();
        d.output = Output::Paste;
        d.model = None;
        d.effort = None;
        d.hotkey = Some("Ctrl+Alt+F".into());
        let out = update_command(&src, "fix", &d).unwrap();
        let expected = src
            .replace("title = \"Corregir\"", "title = \"Corregir texto\"")
            .replace("model = \"claude-opus-5-5\"\neffort = \"high\"\n", "")
            .replace("\"copy\"  # mío", "\"paste\"  # mío")
            .replace(
                "keywords = [\"ortografía\"]\nstrip_code_fence = true\n",
                "keywords = [\"ortografía\"]\nstrip_code_fence = true\nhotkey = \"Ctrl+Alt+F\"\n",
            );
        assert_eq!(out, expected);
        // Sin esfuerzo propio muestra el predeterminado.
        d.effort = Some("medium".into());
        assert_eq!(
            Config::parse(&out).unwrap().command("fix").unwrap().draft(),
            d
        );
        assert!(update_command(&src, "nada", &d).is_err());
        // Un prompt sin cambios conserva su forma (`"""` con `\` en la semilla).
        let mut d = Config::parse(SEED)
            .unwrap()
            .command("explicar")
            .unwrap()
            .draft();
        d.title = "Explicar".into();
        let out = update_command(SEED, "explicar", &d).unwrap();
        // Guardar fija el esfuerzo que mostraba.
        assert_eq!(
            out,
            SEED.replace("\"Explicar de forma simple\"", "\"Explicar\"")
                .replace(
                    "en pocas frases.\n\n{selection}\"\"\"\n",
                    "en pocas frases.\n\n{selection}\"\"\"\neffort = \"medium\"\n"
                )
        );
    }

    #[test]
    fn guardar_sin_nombre_sin_prompt_o_con_un_modelo_o_esfuerzo_no_admitido_se_rechaza() {
        let path = std::env::temp_dir().join(format!("zapdos-reject-{}.toml", std::process::id()));
        std::fs::write(&path, VALID).unwrap();
        let live = ConfigHandle::new(path.clone());
        let mut bad = vec![draft(" ", "x"), draft("T", "\n")];
        let mut model = draft("T", "x");
        model.model = Some("gpt-4o-mini".into());
        let mut effort = draft("T", "x");
        effort.effort = Some("max".into());
        bad.extend([model, effort]);
        for d in bad {
            let created = live.edit(|src| create_command(src, &d).map(|(out, _)| out));
            assert!(created.is_err(), "{d:?}");
            assert!(
                live.edit(|src| update_command(src, "eco", &d)).is_err(),
                "{d:?}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), VALID);
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn duplicar_copia_el_comando_al_final_con_los_campos_del_editor_y_un_id_nuevo() {
        let src = VALID.replace("keywords = [", "# sinónimos\nkeywords = [");
        let mut d = Config::parse(&src).unwrap().command("fix").unwrap().draft();
        d.title = "Corregir (copia)".into();
        d.hotkey = None;
        let (out, id) = duplicate_command(&src, "fix", &d).unwrap();
        assert_eq!(id, "corregir-copia");
        // El original y el resto del archivo no cambian; la copia va detrás del último.
        assert!(out.starts_with(&src), "{out}");
        let c = Config::parse(&out).unwrap();
        let copy = c.command("corregir-copia").unwrap();
        assert_eq!(copy.draft(), d);
        assert_eq!(
            copy.keywords,
            ["ortografía"],
            "lo que no edita el editor se copia"
        );
        assert!(
            out.ends_with("# sinónimos\nkeywords = [\"ortografía\"]\nstrip_code_fence = true\n"),
            "{out}"
        );
        let (_, id) = duplicate_command(&out, "fix", &d).unwrap();
        assert_eq!(id, "corregir-copia-2");
        assert!(duplicate_command(&src, "nada", &d).is_err());
    }

    #[test]
    fn borrar_quita_solo_ese_comando_y_borrar_el_ultimo_deja_un_toml_valido() {
        let out = delete_command(COMMENTED, "fix").unwrap();
        assert_eq!(
            out,
            "# Mis atajos\n[launcher]\nhotkey = \"Alt+Space\"   # el de siempre\n\n[[command]]\nid = \"eco\"\ntitle = \"Eco\"\n"
        );
        let out = delete_command(&out, "eco").unwrap();
        let c = Config::parse(&out).unwrap();
        assert!(c.commands.is_empty());
        assert_eq!(c.launcher.effective_hotkey(), "Alt+Space");
        assert!(out.contains("# el de siempre"), "{out}");
        assert!(delete_command(&out, "eco").is_err());
    }

    #[test]
    fn un_ejemplo_borrado_no_vuelve_al_sembrar_otra_vez() {
        let dir = std::env::temp_dir().join(format!("zapdos-reseed-{}", std::process::id()));
        let path = dir.join("commands.toml");
        seed(&path).unwrap();
        let live = ConfigHandle::new(path.clone());
        live.edit(|src| delete_command(src, "explicar")).unwrap();
        seed(&path).unwrap();
        let config = live
            .reload()
            .unwrap()
            .unwrap_or_else(|| live.current().unwrap());
        assert!(config.command("explicar").is_none());
        assert_eq!(config.commands.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn draft(title: &str, prompt: &str) -> Draft {
        Draft {
            title: title.into(),
            prompt: prompt.into(),
            effort: Some("medium".into()),
            ..Draft::default()
        }
    }

    #[test]
    fn la_semilla_de_la_0_1_sin_tocar_se_sustituye_por_la_nueva_y_si_se_edito_no() {
        let dir = std::env::temp_dir().join(format!("zapdos-seed01-{}", std::process::id()));
        let path = dir.join("commands.toml");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, SEED_0_1).unwrap();
        seed(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SEED);
        let editada = SEED_0_1.replace("Alt+Space", "Ctrl+Alt+K");
        std::fs::write(&path, &editada).unwrap();
        seed(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), editada);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn development_shortcuts_leave_production_defaults_free() {
        let dir = std::env::temp_dir().join(format!("zapdos-dev-{}", std::process::id()));
        let path = dir.join("commands.toml");
        seed_with_profile(&path, true).unwrap();
        let config = ConfigHandle::new(path.clone()).reload().unwrap().unwrap();
        assert_eq!(config.launcher.effective_hotkey(), "Ctrl+Alt+Space");
        assert_eq!(config.notes.hotkey.as_deref(), Some("Ctrl+Alt+Cmd+N"));
        std::fs::write(&path, SEED).unwrap();
        seed_with_profile(&path, true).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), SEED);
        std::fs::remove_dir_all(dir).unwrap();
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
            .edit(|src| set_hotkey(src, HotkeyOwner::Launcher, "Ctrl+Alt+K"))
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
    fn elegir_el_esfuerzo_predeterminado_solo_cambia_su_valor_y_conserva_comentarios() {
        let src = format!("default_effort = \"low\"  # barato\n{COMMENTED}");
        let out = set_default_effort(&src, "high").unwrap();
        assert_eq!(out, src.replace("\"low\"", "\"high\""));
        assert_eq!(
            set_default_effort(COMMENTED, "high").unwrap(),
            format!("default_effort = \"high\"\n{COMMENTED}")
        );
        assert!(set_default_effort(COMMENTED, "max").is_err());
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
        let out = set_hotkey(COMMENTED, HotkeyOwner::Launcher, "Ctrl+Alt+K").unwrap();
        assert_eq!(
            out,
            COMMENTED.replace(r#""Alt+Space"   #"#, r#""Ctrl+Alt+K"   #"#)
        );
        let out = set_hotkey(COMMENTED, HotkeyOwner::Command("fix"), "Cmd+Shift+F13").unwrap();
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
        let out = set_hotkey(COMMENTED, HotkeyOwner::Command("eco"), "Ctrl+Alt+E").unwrap();
        assert!(
            out.ends_with("title = \"Eco\"\nhotkey = \"Ctrl+Alt+E\"\n"),
            "{out}"
        );
        let both = "[launcher]\nhotkey = \"Alt+Space\"\nhotkey_macos = \"Alt+K\"\n";
        assert_eq!(
            set_hotkey(both, HotkeyOwner::Launcher, "Ctrl+Alt+K").unwrap(),
            "[launcher]\nhotkey = \"Alt+Space\"\nhotkey_macos = \"Ctrl+Alt+K\"\n"
        );
        let none = set_hotkey(
            "[tray]\nvisible = true\n",
            HotkeyOwner::Launcher,
            "Ctrl+Alt+K",
        )
        .unwrap();
        assert!(
            none.contains("[launcher]\nhotkey = \"Ctrl+Alt+K\""),
            "{none}"
        );
    }

    #[test]
    fn guardar_el_atajo_de_un_comando_inexistente_falla() {
        assert!(set_hotkey(COMMENTED, HotkeyOwner::Command("nada"), "Ctrl+Alt+K").is_err());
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
        // El toml trae ids antiguos: valen como el más reciente de su línea.
        assert_eq!(cmd.registry_model().id, "claude-opus-5-6");
        assert_eq!(cmd.effort(), Some("high"));
        assert!(cmd.strip_code_fence);
        // Sin `model`, el predeterminado del archivo; sin `effort` ni `default_effort`, Medio.
        let eco = c.command("eco").unwrap();
        assert_eq!(eco.registry_model().id, "claude-sonnet-5-6");
        assert_eq!(c.registry_default().id, "claude-sonnet-5-6");
        assert_eq!(
            (c.default_effort(), eco.effort()),
            ("medium", Some("medium"))
        );
        assert_eq!(eco.output, Output::Paste);
    }

    #[test]
    fn sin_default_model_se_usa_haiku_y_el_icono_de_estado_es_visible() {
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
    fn un_esfuerzo_que_no_existe_es_un_error_con_su_linea() {
        let e = error(&VALID.replace("\"high\"", "\"max\""));
        assert_eq!(e.line, Some(14));
        assert!(e.message.contains("`max`"), "{e}");
        assert!(e.message.contains("low, medium, high"), "{e}");
        let e = error(&format!("\ndefault_effort = \"alto\"\n{VALID}"));
        assert_eq!(e.line, Some(2));
        assert!(e.message.contains("`alto`"), "{e}");
    }

    #[test]
    fn un_comando_sin_esfuerzo_usa_y_muestra_el_predeterminado_y_uno_propio_no_cambia() {
        let used = |level: &str| {
            let c = Config::parse(&set_default_effort(VALID, level).unwrap()).unwrap();
            let [fix, eco] = ["fix", "eco"].map(|id| c.command(id).unwrap().draft());
            assert_eq!(c.command("eco").unwrap().effort(), eco.effort.as_deref());
            (fix, eco.effort.unwrap())
        };
        let ((fix, eco), (same, other)) = (used("low"), used("high"));
        assert_eq!((eco.as_str(), other.as_str()), ("low", "high"));
        assert_eq!(fix.effort.as_deref(), Some("high"));
        assert_eq!(fix, same);
        let moved = set_default_model(VALID, "claude-haiku-5-5").unwrap();
        let moved = Config::parse(&moved).unwrap();
        assert_eq!(moved.command("fix").unwrap().draft(), fix);
    }

    #[test]
    fn un_comando_nuevo_guarda_los_predeterminados_con_los_que_empezo() {
        let src = set_default_effort(VALID, "low").unwrap();
        let new = Draft {
            title: "Nuevo".into(),
            prompt: "x".into(),
            ..Config::parse(&src).unwrap().new_draft()
        };
        assert_eq!(new.model.as_deref(), Some("claude-sonnet-5-6"));
        assert_eq!(new.effort.as_deref(), Some("low"));
        let (out, id) = create_command(&src, &new).unwrap();
        let out = set_default_model(&out, "claude-haiku-5-5").unwrap();
        let out = set_default_effort(&out, "high").unwrap();
        let saved = Config::parse(&out).unwrap();
        assert_eq!(saved.command(&id).unwrap().draft(), new);
    }

    fn future() -> &'static Registry {
        let mut opus = entry("claude-opus-9", "opus", "active", "2028-01-01");
        opus["capabilities"]["effort"]["high"]["supported"] = false.into();
        registry(vec![
            opus,
            entry("claude-sonnet-9", "sonnet", "active", "2028-01-01"),
            entry("claude-fable-5", "fable", "retired", "2026-01-01"),
        ])
    }

    #[test]
    fn comandos_y_predeterminado_pasan_al_modelo_mas_reciente_de_su_linea() {
        let c = Config::parse_with(VALID, future()).unwrap();
        assert_eq!(c.registry_default().id, "claude-sonnet-9");
        assert_eq!(
            c.command("eco").unwrap().registry_model().id,
            "claude-sonnet-9"
        );
        let fix = c.command("fix").unwrap();
        assert_eq!(fix.registry_model().id, "claude-opus-9");
        // `high` es válido, pero el nuevo no lo admite: usa y muestra el más cercano.
        assert_eq!(fix.effort(), Some("medium"));
        let shown = fix.draft();
        assert_eq!(shown.model.as_deref(), Some("claude-opus-9"));
        assert_eq!(shown.effort.as_deref(), Some("medium"));
    }

    #[test]
    fn un_borrador_antiguo_muestra_el_modelo_y_el_esfuerzo_que_se_usan() {
        let r = future();
        let src = set_default_effort(VALID, "low").unwrap();
        let config = Config::parse_with(&src, r).unwrap();
        let shown = |model: Option<&str>, effort: Option<&str>| {
            let d = Draft {
                model: model.map(String::from),
                effort: effort.map(String::from),
                ..Draft::default()
            };
            let d = d.resolved(r, &config);
            (d.model, d.effort)
        };
        let is =
            |model: Option<&str>, effort: &str| (model.map(String::from), Some(effort.to_string()));
        let opus = Some("claude-opus-5-5");
        let new_opus = Some("claude-opus-9");
        assert_eq!(shown(opus, Some("high")), is(new_opus, "medium"));
        // Sin esfuerzo (Borradores de antes), el predeterminado.
        assert_eq!(shown(opus, None), is(new_opus, "low"));
        assert_eq!(shown(None, None), is(None, "low"));
        for kept in [None, Some("claude-fable-5"), Some("gpt-4o-mini")] {
            assert_eq!(shown(kept, Some("high")), is(kept, "high"));
        }
    }

    #[test]
    fn un_modelo_retirado_sin_sucesor_no_invalida_la_configuracion_y_uno_nunca_publicado_si() {
        let src = VALID.replace("claude-opus-5-5", "claude-fable-5");
        let c = Config::parse_with(&src, future()).unwrap();
        let fix = c.command("fix").unwrap().registry_model();
        assert_eq!((fix.id, fix.available), ("claude-fable-5", false));
        assert!(c.command("eco").unwrap().registry_model().available);
        let src = VALID.replace("claude-opus-5-5", "claude-fable-99");
        let e = Config::parse_with(&src, future()).unwrap_err();
        assert_eq!(e.line, Some(13));
        assert!(
            e.message.contains("usa claude-opus-9, claude-sonnet-9"),
            "{e}"
        );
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
    fn un_atajo_repetido_es_un_error_con_la_linea_del_segundo_comando() {
        let src = "[launcher]\nhotkey = \"Alt+Space\"\n\n\
                   [[command]]\nid = \"a\"\ntitle = \"A\"\nhotkey = \"Ctrl+Alt+U\"\nprompt = \"x\"\n\n\
                   [[command]]\nid = \"b\"\ntitle = \"B\"\nhotkey = \"Control+Option+KeyU\"\nprompt = \"x\"\n";
        let e = error(src);
        assert_eq!(e.line, Some(11));
        assert_eq!(
            e.message,
            "el atajo `Control+Option+KeyU` de `b` ya lo usa «A»"
        );
        let launcher =
            "[[command]]\nid = \"a\"\ntitle = \"A\"\nhotkey = \"Option+Space\"\nprompt = \"x\"\n";
        assert_eq!(
            error(launcher).message,
            "el atajo `Option+Space` de `a` ya lo usa «Launcher»"
        );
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
        // Con selección, el clipboard no cuenta si el prompt no lo pide.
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

    #[test]
    fn notes_usa_alt_cmd_n_salvo_que_otro_atajo_ya_lo_tenga() {
        let cmd = |h: &str| {
            format!(
                "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"{{selection}}\"\nhotkey = \"{h}\"\n"
            )
        };
        assert_eq!(
            Config::parse("").unwrap().notes.hotkey.as_deref(),
            Some(DEFAULT_NOTES_HOTKEY)
        );
        // Un comando que ya lo usaba sigue siendo válido: Notes se queda sin atajo.
        assert_eq!(
            Config::parse(&cmd("Option+Command+N"))
                .unwrap()
                .notes
                .hotkey,
            None
        );
        let own = Config::parse("[notes]\nhotkey = \"Ctrl+Alt+N\"\n").unwrap();
        assert_eq!(own.notes.hotkey.as_deref(), Some("Ctrl+Alt+N"));
        // Uno explícito sí choca, como el del launcher.
        let clash = format!("[notes]\nhotkey = \"Ctrl+Alt+N\"\n{}", cmd("Ctrl+Alt+N"));
        assert!(
            Config::parse(&clash)
                .unwrap_err()
                .message
                .contains("Zapdos Notes")
        );
        assert!(Config::parse("[notes]\nhotkey = \"Alt+Space\"\n").is_err());
    }

    #[test]
    fn el_atajo_de_notes_crea_o_cambia_su_seccion() {
        let out = set_hotkey(
            "# mío\n[launcher]\nhotkey = \"Alt+Space\"\n",
            HotkeyOwner::Notes,
            "Ctrl+Alt+N",
        )
        .unwrap();
        assert!(out.starts_with("# mío\n[launcher]"));
        assert_eq!(
            Config::parse(&out).unwrap().notes.hotkey.as_deref(),
            Some("Ctrl+Alt+N")
        );
        let again = set_hotkey(&out, HotkeyOwner::Notes, "Ctrl+Alt+M").unwrap();
        assert_eq!(
            Config::parse(&again).unwrap().notes.hotkey.as_deref(),
            Some("Ctrl+Alt+M")
        );
    }

    #[test]
    fn el_historial_no_tiene_atajo_salvo_el_de_su_seccion() {
        assert_eq!(Config::parse("").unwrap().clipboard.hotkey, None);
        let out = set_hotkey("", HotkeyOwner::Clipboard, "Ctrl+Alt+V").unwrap();
        let config = Config::parse(&out).unwrap();
        assert_eq!(config.clipboard.hotkey.as_deref(), Some("Ctrl+Alt+V"));
        assert_eq!(config.hotkey_of(HotkeyOwner::Clipboard), Some("Ctrl+Alt+V"));
        let clash = "[clipboard]\nhotkey = \"Alt+Space\"\n";
        assert!(
            Config::parse(clash)
                .unwrap_err()
                .message
                .contains("Launcher")
        );
    }
}
