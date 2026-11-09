//! Editor de comandos (ticket 05): una vista más de la ventana main. Lee el comando de la
//! configuración vigente y guarda por `ConfigHandle` (toml_edit, recarga y rearme al
//! instante); la UI nunca escribe el toml.

use super::{config_path, current_config, edit_config, launcher, recorder};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use zapdos_core::config::{Config, Draft, save_command as save_in_toml};
use zapdos_core::drafts::{self, Store};
use zapdos_core::models::{self, MODELS};

/// Serializa las lecturas y escrituras de `drafts.json` (cada una lee y reescribe el archivo).
static DRAFTS: Mutex<()> = Mutex::new(());

/// Los Borradores (`drafts.json`, junto a `commands.toml`) para `f`, con el archivo bloqueado.
pub fn with_drafts<T>(app: &AppHandle, f: impl FnOnce(&Store) -> T) -> Option<T> {
    let path = config_path(app)?.with_file_name("drafts.json");
    let _lock = DRAFTS.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&Store::new(path)))
}

/// La clave del Borrador del editor: el id del comando, o la del comando nuevo.
fn draft_key(id: &Option<String>) -> &str {
    id.as_deref().unwrap_or(drafts::NEW)
}

#[derive(Serialize)]
pub struct View {
    /// Lo que muestra el formulario: el Borrador si lo hay, si no lo guardado.
    draft: Draft,
    /// El atajo con los símbolos de macOS (`⌃⌥U`).
    hotkey_label: Option<String>,
    models: Vec<ModelInfo>,
    /// El modelo predeterminado de la configuración, para «Predeterminado (…)».
    default_model: ModelInfo,
}

#[derive(Serialize)]
struct ModelInfo {
    id: &'static str,
    name: &'static str,
    efforts: &'static [&'static str],
}

impl From<&'static models::Model> for ModelInfo {
    fn from(m: &'static models::Model) -> Self {
        ModelInfo {
            id: m.id,
            name: m.name,
            efforts: m.efforts,
        }
    }
}

/// Al dejar el editor: el Borrador de `id` (o del comando nuevo). Una copia (Duplicar) no deja
/// Borrador: solo hay uno de comando nuevo, y guardarla ahí pisaría el de verdad.
fn keep_draft(
    store: &Store,
    id: &Option<String>,
    from: &Option<String>,
    saved: &Draft,
    form: &Draft,
) -> std::io::Result<()> {
    if from.is_some() {
        return Ok(());
    }
    store.keep(draft_key(id), saved, form)
}

/// El comando `id` para editarlo, una copia de `from` sin atajo (Duplicar, sin guardar aún)
/// o uno vacío (los dos `None`: «Crear comando»).
#[tauri::command]
pub fn editor_state(
    app: AppHandle,
    id: Option<String>,
    from: Option<String>,
) -> Result<View, String> {
    let config = current_config(&app).ok_or("No hay una configuración válida")?;
    if cfg!(debug_assertions) {
        let copy = from
            .as_deref()
            .map_or(String::new(), |f| format!(" copia={f}"));
        eprintln!(
            "zapdos: editor id={}{copy}",
            id.as_deref().unwrap_or("nuevo")
        );
    }
    let saved = baseline(&config, &id, &from)?;
    // «Editar» y «Crear comando» retoman su Borrador; una copia (Duplicar) parte de lo guardado.
    let resumed = from
        .is_none()
        .then(|| with_drafts(&app, |s| s.get(draft_key(&id))).flatten())
        .flatten();
    let draft = resumed.map_or_else(|| saved.clone(), |e| e.draft);
    let default = (config.default_model.as_ref())
        .and_then(|m| models::find(m.get_ref()))
        .or_else(|| models::find(models::DEFAULT_MODEL))
        .expect("el predeterminado está en el registro");
    Ok(View {
        hotkey_label: draft.hotkey.as_deref().map(crate::hotkey::symbols),
        draft,
        models: MODELS.iter().map(ModelInfo::from).collect(),
        default_model: default.into(),
    })
}

/// Lo guardado del comando `id`, una copia de `from` sin atajo (Duplicar, sin guardar aún) o el
/// formulario vacío (los dos `None`: «Crear comando», o `id` si el comando se borró: su
/// Borrador sigue como el de un comando nuevo).
fn baseline(config: &Config, id: &Option<String>, from: &Option<String>) -> Result<Draft, String> {
    Ok(match (id, from) {
        (Some(id), _) => config
            .command(id)
            .map_or_else(Draft::default, |c| c.draft()),
        (None, Some(from)) => {
            let original = (config.command(from))
                .map(|c| c.draft())
                .ok_or_else(|| format!("El comando `{from}` no existe"))?;
            Draft {
                title: format!("{} (copia)", original.title),
                hotkey: None,
                ..original
            }
        }
        (None, None) => Draft::default(),
    })
}

/// El formulario del editor abierto, tal como lo entrega la UI en cada cambio: así un atajo
/// puede dejarlo como Borrador sin esperar a la vista.
struct Form {
    id: Option<String>,
    from: Option<String>,
    draft: Draft,
}

static FORM: Mutex<Option<Form>> = Mutex::new(None);

fn form() -> std::sync::MutexGuard<'static, Option<Form>> {
    FORM.lock().unwrap_or_else(|e| e.into_inner())
}

/// El editor entrega su formulario cada vez que cambia.
#[tauri::command]
pub fn editor_form(id: Option<String>, from: Option<String>, draft: Draft) {
    *form() = Some(Form { id, from, draft });
}

/// El formulario ya no vale (el editor se cerró o se abrió otro).
pub fn forget_form() {
    *form() = None;
}

/// El editor abierto, si lo hay (`launcher::EDITING`).
pub struct OpenForm {
    /// Difiere de lo guardado, o hay un Borrador que dejar al día: hay algo que escribir.
    pub unsaved: bool,
}

pub fn open_form(app: &AppHandle) -> Option<OpenForm> {
    if !launcher::EDITING.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let guard = form();
    let Some(f) = guard.as_ref() else {
        return Some(OpenForm { unsaved: false });
    };
    let config = current_config(app)?;
    let unsaved = baseline(&config, &f.id, &f.from).is_ok_and(|saved| {
        f.draft != saved
            || (f.from.is_none()
                && with_drafts(app, |s| s.get(draft_key(&f.id)))
                    .flatten()
                    .is_some())
    });
    Some(OpenForm { unsaved })
}

/// Un atajo deja el editor abierto: su formulario queda como Borrador (si difiere de lo guardado).
pub fn keep_open_form(app: &AppHandle) {
    let Some(f) = form().take() else { return };
    if let Err(e) = keep_form(app, &f.id, &f.from, &f.draft) {
        eprintln!("zapdos: atajo: {e}");
    }
}

/// Esc o ←: el editor se deja. Si el formulario difiere de lo guardado queda como Borrador; si
/// no, no queda ninguno. Una copia (Duplicar) no deja Borrador ni toca el del comando nuevo.
#[tauri::command]
pub fn leave_editor(
    app: AppHandle,
    id: Option<String>,
    from: Option<String>,
    draft: Draft,
) -> Result<(), String> {
    forget_form();
    keep_form(&app, &id, &from, &draft)
}

/// Deja `draft` como Borrador del editor `id`/`from` si difiere de lo guardado.
fn keep_form(
    app: &AppHandle,
    id: &Option<String>,
    from: &Option<String>,
    draft: &Draft,
) -> Result<(), String> {
    let config = current_config(app).ok_or("No hay una configuración válida")?;
    let saved = baseline(&config, id, from)?;
    with_drafts(app, |s| keep_draft(s, id, from, &saved, draft))
        .ok_or("No se encontró la carpeta de configuración")?
        .map_err(|e| {
            eprintln!("zapdos: borrador sin guardar: {e}");
            format!("No se pudo guardar el borrador: {e}")
        })
}

/// ⌘Enter: crea (`id` vacío; copia de `from` si duplica) o actualiza el comando y vuelve al
/// launcher con la config nueva. Con el toml inválido en disco no escribe nada y el error
/// trae la línea. `async`: rearmar los atajos necesita el hilo principal libre.
#[tauri::command]
pub async fn save_command(
    app: AppHandle,
    id: Option<String>,
    from: Option<String>,
    draft: Draft,
) -> Result<String, String> {
    let key = from.is_none().then(|| draft_key(&id).to_string());
    let r = save(&app, id, from, &draft);
    match &r {
        Ok(id) => {
            eprintln!("zapdos: comando guardado id={id}");
            // Guardar descarta su Borrador (el de una copia no es el del comando nuevo).
            if let Some(key) = key {
                let _ = with_drafts(&app, |s| s.discard(&key));
            }
            launcher::open(&app);
        }
        Err(e) => eprintln!("zapdos: comando sin guardar: {e}"),
    }
    r
}

fn save(
    app: &AppHandle,
    id: Option<String>,
    from: Option<String>,
    draft: &Draft,
) -> Result<String, String> {
    let config = current_config(app).ok_or("No hay una configuración válida")?;
    if let Some(hotkey) = &draft.hotkey {
        recorder::validate_command(app, &config, id.as_deref().unwrap_or(""), hotkey)?;
    }
    let mut saved = String::new();
    edit_config(app, |src| {
        save_in_toml(src, id.as_deref(), from.as_deref(), draft).map(|(out, id)| {
            saved = id;
            out
        })
    })?;
    Ok(saved)
}

/// Solo en depuración (`zapdos --editor=<new|id>:<json>`): guarda como ⌘Enter en el editor.
pub fn debug(app: &AppHandle, order: &str) {
    let Some((target, json)) = order.split_once(':') else {
        return eprintln!("zapdos: orden de editor desconocida");
    };
    let draft: Draft = match serde_json::from_str(json) {
        Ok(d) => d,
        Err(e) => return eprintln!("zapdos: editor: JSON inválido: {e}"),
    };
    let id = (target != "new").then(|| target.to_string());
    // Como abrir el editor: el launcher deja de elegir. Guardar lo reabre cuando su
    // Invocación ya terminó; en la UI media el tiempo de escribir.
    launcher::leave_launcher(app.state());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        // Sin editor en la UI, un error no lo deja abierto: se vuelve al launcher, como ←.
        if tauri::async_runtime::block_on(save_command(app.clone(), id, None, draft)).is_err() {
            launcher::open(&app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(title: &str) -> Draft {
        Draft {
            title: title.into(),
            ..Draft::default()
        }
    }

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("zapdos-editor-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Store::new(dir.join("drafts.json"))
    }

    #[test]
    fn el_editor_de_un_comando_que_ya_no_existe_parte_del_formulario_vacio() {
        let config = Config::parse("").unwrap();
        let saved = baseline(&config, &Some("borrado".into()), &None).unwrap();
        assert_eq!(saved, Draft::default());
    }

    #[test]
    fn una_copia_modificada_no_pisa_el_borrador_del_comando_nuevo() {
        let s = store("copia");
        s.save(drafts::NEW, &form("Nuevo a medias")).unwrap();
        let (original, copy) = (form("Corregir"), form("Corregir (copia)"));
        // Esc sobre una copia con cambios: no queda Borrador (solo hay uno de comando nuevo).
        keep_draft(&s, &None, &Some("fix".into()), &copy, &form("Otra cosa")).unwrap();
        assert_eq!(s.list().len(), 1);
        assert_eq!(s.get(drafts::NEW).unwrap().title, "Nuevo a medias");
        // Sin copia (Editar), el Borrador sí queda bajo el id del comando.
        keep_draft(&s, &Some("fix".into()), &None, &original, &form("Editado")).unwrap();
        assert_eq!(s.get("fix").unwrap().title, "Editado");
    }
}
