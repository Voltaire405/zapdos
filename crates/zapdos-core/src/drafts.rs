//! Borradores: los cambios sin guardar de un editor de comandos que se dejó. Uno por comando
//! editado, uno por comando duplicado y uno para el comando nuevo, en `drafts.json` junto a
//! `commands.toml`.

use crate::config::Draft;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// Qué editor deja el Borrador: la clave con que se guarda y se reabre. La UI la recibe tal cual
/// en la fila (`DraftKey` en `keys.ts`, espejo a mano) y la devuelve para descartarlo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Key {
    /// Editar el comando `id`.
    Command { id: String },
    /// Duplicar el comando `from`: uno por comando de origen, aparte del comando nuevo.
    Copy { from: String },
    /// «Crear comando».
    New,
}

impl Key {
    /// La clave del editor abierto con `id` (editar), `from` (duplicar) o ninguno (comando nuevo).
    pub fn of(id: Option<&str>, from: Option<&str>) -> Key {
        match (id, from) {
            (Some(id), _) => Key::Command { id: id.into() },
            (None, Some(from)) => Key::Copy { from: from.into() },
            (None, None) => Key::New,
        }
    }
}

/// El texto de la clave (el id de la fila del launcher: `borrador:<clave>`).
impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Key::Command { id } => f.write_str(id),
            Key::Copy { from } => write!(f, ":copia:{from}"),
            Key::New => f.write_str(":nuevo"),
        }
    }
}

/// El título de la fila cuando el formulario aún no tiene nombre.
const UNTITLED: &str = "Comando sin nombre";

/// Un Borrador: el formulario del editor y el título con que lo muestra el launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub key: Key,
    pub title: String,
    pub draft: Draft,
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    /// Los Borradores de `path` (el archivo y su carpeta se crean al guardar el primero).
    pub fn new(path: impl Into<PathBuf>) -> Store {
        Store { path: path.into() }
    }

    /// Un archivo ilegible equivale a no tener Borradores: se avisa en el log y se copia a
    /// `drafts.json.corrupto` antes de que el siguiente guardado lo reemplace.
    fn read(&self) -> Vec<Entry> {
        let Ok(json) = std::fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        serde_json::from_str(&json).unwrap_or_else(|e| {
            eprintln!("zapdos: borradores ilegibles, se ignoran: {e}");
            let _ = std::fs::copy(&self.path, self.path.with_extension("json.corrupto"));
            Vec::new()
        })
    }

    /// Escribe en un archivo temporal y lo renombra: un corte a mitad nunca lo deja truncado.
    fn write(&self, entries: &[Entry]) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(entries).map_err(io::Error::other)?;
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, &self.path)
    }

    /// Del último guardado al primero.
    pub fn list(&self) -> Vec<Entry> {
        self.read()
    }

    pub fn get(&self, key: &Key) -> Option<Entry> {
        self.read().into_iter().find(|e| e.key == *key)
    }

    /// Guarda `draft` como el Borrador de `key`, reemplazando el que hubiera, y lo sube al primer
    /// lugar de la lista.
    pub fn save(&self, key: &Key, draft: &Draft) -> io::Result<()> {
        let title = draft.title.trim();
        let entry = Entry {
            key: key.clone(),
            title: if title.is_empty() { UNTITLED } else { title }.into(),
            draft: draft.clone(),
        };
        let mut entries = self.read();
        entries.retain(|e| e.key != *key);
        entries.insert(0, entry);
        self.write(&entries)
    }

    /// Quita el Borrador de `key`; sin él, no hace nada (y no escribe).
    pub fn discard(&self, key: &Key) -> io::Result<()> {
        let mut entries = self.read();
        let before = entries.len();
        entries.retain(|e| e.key != *key);
        if entries.len() == before {
            return Ok(());
        }
        self.write(&entries)
    }

    /// Al dejar el editor: `form` es un Borrador si difiere de `saved` (lo guardado del
    /// comando, o el formulario vacío si es nuevo); si coincide, no queda ninguno.
    pub fn keep(&self, key: &Key, saved: &Draft, form: &Draft) -> io::Result<()> {
        if form == saved {
            self.discard(key)
        } else {
            self.save(key, form)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("zapdos-drafts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Store::new(dir.join("drafts.json"))
    }

    fn cmd(id: &str) -> Key {
        Key::Command { id: id.into() }
    }

    fn form(title: &str, prompt: &str) -> Draft {
        Draft {
            title: title.into(),
            prompt: prompt.into(),
            ..Draft::default()
        }
    }

    #[test]
    fn guarda_y_lista_con_el_titulo_del_formulario() {
        let s = store("guarda");
        assert!(s.list().is_empty());
        s.save(&cmd("corregir"), &form("Corregir", "arregla {selection}"))
            .unwrap();
        let all = s.list();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].key, cmd("corregir"));
        assert_eq!(all[0].title, "Corregir");
        assert_eq!(all[0].draft.prompt, "arregla {selection}");
        assert_eq!(s.get(&cmd("corregir")), Some(all[0].clone()));
        assert_eq!(s.get(&cmd("otro")), None);
    }

    #[test]
    fn un_formulario_sin_nombre_se_lista_como_sin_nombre() {
        let s = store("sin-nombre");
        s.save(&Key::New, &form("  ", "algo")).unwrap();
        assert_eq!(s.list()[0].title, "Comando sin nombre");
    }

    #[test]
    fn uno_por_comando_mas_el_nuevo_y_guardar_de_nuevo_reemplaza() {
        let s = store("varios");
        s.save(&cmd("a"), &form("A", "uno")).unwrap();
        s.save(&cmd("b"), &form("B", "dos")).unwrap();
        s.save(&Key::New, &form("Nuevo", "tres")).unwrap();
        s.save(&cmd("a"), &form("A", "uno otra vez")).unwrap();
        // El último guardado va primero.
        let keys: Vec<_> = s.list().into_iter().map(|e| e.key).collect();
        assert_eq!(keys, [cmd("a"), Key::New, cmd("b")]);
        assert_eq!(s.get(&cmd("a")).unwrap().draft.prompt, "uno otra vez");
    }

    #[test]
    fn descartar_quita_solo_ese_borrador() {
        let s = store("descartar");
        s.save(&cmd("a"), &form("A", "uno")).unwrap();
        s.save(&cmd("b"), &form("B", "dos")).unwrap();
        s.discard(&cmd("a")).unwrap();
        s.discard(&cmd("no-existe")).unwrap();
        let keys: Vec<_> = s.list().into_iter().map(|e| e.key).collect();
        assert_eq!(keys, [cmd("b")]);
    }

    #[test]
    fn sobrevive_a_recargar() {
        let s = store("recarga");
        s.save(&cmd("a"), &form("A", "uno")).unwrap();
        let again = Store::new(s.path.clone());
        assert_eq!(again.get(&cmd("a")).unwrap().draft.prompt, "uno");
    }

    #[test]
    fn un_archivo_ilegible_es_no_tener_borradores_y_se_puede_seguir_guardando() {
        let s = store("ilegible");
        std::fs::create_dir_all(s.path.parent().unwrap()).unwrap();
        std::fs::write(&s.path, "{ esto no es json").unwrap();
        assert!(s.list().is_empty());
        s.save(&cmd("a"), &form("A", "uno")).unwrap();
        assert_eq!(s.list().len(), 1);
    }

    #[test]
    fn mantener_guarda_si_difiere_de_lo_guardado_y_borra_si_coincide() {
        let s = store("mantener");
        let saved = form("A", "uno");
        s.keep(&cmd("a"), &saved, &form("A", "uno editado"))
            .unwrap();
        assert_eq!(s.get(&cmd("a")).unwrap().draft.prompt, "uno editado");
        // Volvió a coincidir con lo guardado: no queda nada.
        s.keep(&cmd("a"), &saved, &saved).unwrap();
        assert_eq!(s.get(&cmd("a")), None);
        // Sin cambios y sin borrador previo: tampoco se escribe nada.
        s.keep(&cmd("b"), &saved, &saved).unwrap();
        assert!(s.list().is_empty());
    }

    #[test]
    fn la_clave_distingue_editar_duplicar_y_crear() {
        assert_eq!(Key::of(Some("fix"), None), cmd("fix"));
        assert_eq!(Key::of(Some("fix"), Some("otro")), cmd("fix"));
        assert_eq!(Key::of(None, Some("fix")), Key::Copy { from: "fix".into() });
        assert_eq!(Key::of(None, None), Key::New);
        // La UI la recibe etiquetada, y el id de la fila usa su texto.
        let json = serde_json::to_value(Key::Copy { from: "fix".into() }).unwrap();
        assert_eq!(json, serde_json::json!({"type": "copy", "from": "fix"}));
        assert_eq!(Key::Copy { from: "fix".into() }.to_string(), ":copia:fix");
        assert_eq!(Key::New.to_string(), ":nuevo");
    }
}
