//! Editor de comandos (ticket 05): una vista más de la ventana main. Lee el comando de la
//! configuración vigente y guarda por `ConfigHandle` (toml_edit, recarga y rearme al
//! instante); la UI nunca escribe el toml.

use super::{applied, current_config, launcher, recorder};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use zapdos_core::config::{
    ConfigHandle, Draft, Output, create_command, duplicate_command, update_command,
};
use zapdos_core::models::{self, MODELS};

#[derive(Serialize)]
pub struct View {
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
    let existing = |id: &str| {
        (config.command(id))
            .map(|c| c.draft())
            .ok_or_else(|| format!("El comando `{id}` no existe"))
    };
    let draft = match (&id, &from) {
        (Some(id), _) => existing(id)?,
        (None, Some(from)) => {
            let original = existing(from)?;
            Draft {
                title: format!("{} (copia)", original.title),
                hotkey: None,
                ..original
            }
        }
        (None, None) => Draft {
            title: String::new(),
            prompt: String::new(),
            model: None,
            effort: None,
            output: Output::Paste,
            hotkey: None,
        },
    };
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
    let r = save(&app, id, from, &draft);
    match &r {
        Ok(id) => {
            eprintln!("zapdos: comando guardado id={id}");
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
    let handle = app
        .try_state::<ConfigHandle>()
        .ok_or("No se encontró commands.toml")?;
    let config = current_config(app).ok_or("No hay una configuración válida")?;
    if let Some(hotkey) = &draft.hotkey {
        recorder::validate_command(app, &config, id.as_deref().unwrap_or(""), hotkey)?;
    }
    let mut saved = id.clone().unwrap_or_default();
    let written = handle.edit(|src| {
        let created = match (&id, &from) {
            (Some(id), _) => return update_command(src, id, draft),
            (None, Some(from)) => duplicate_command(src, from, draft),
            (None, None) => create_command(src, draft),
        };
        created.map(|(out, created)| {
            saved = created;
            out
        })
    })?;
    if let Some(config) = written {
        applied(app, &config);
    }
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
