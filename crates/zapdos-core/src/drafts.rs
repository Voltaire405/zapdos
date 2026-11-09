//! Borradores: los cambios sin guardar de un editor de comandos que se dejó. Uno por comando
//! editado (clave = su id) y uno para el comando nuevo (`NEW`), en `drafts.json` junto a
//! `commands.toml`.

use crate::config::Draft;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// La clave del Borrador del comando nuevo. Un id de comando es un slug (sin `:`), así que no
/// choca con ninguno.
pub const NEW: &str = ":nuevo";

/// La clave del Borrador de la copia (Duplicar) de `from`: una por comando de origen, aparte
/// del comando nuevo. Un id es un slug (sin `:`), así que no choca con ninguno.
pub fn copy_key(from: &str) -> String {
    format!(":copia:{from}")
}

/// El título de la fila cuando el formulario aún no tiene nombre.
const UNTITLED: &str = "Comando sin nombre";

/// Un Borrador: el formulario del editor y el título con que lo muestra el launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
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

    pub fn get(&self, key: &str) -> Option<Entry> {
        self.read().into_iter().find(|e| e.key == key)
    }

    /// Guarda `draft` como el Borrador de `key`, reemplazando el que hubiera, y lo sube al primer
    /// lugar de la lista.
    pub fn save(&self, key: &str, draft: &Draft) -> io::Result<()> {
        let title = draft.title.trim();
        let entry = Entry {
            key: key.into(),
            title: if title.is_empty() { UNTITLED } else { title }.into(),
            draft: draft.clone(),
        };
        let mut entries = self.read();
        entries.retain(|e| e.key != key);
        entries.insert(0, entry);
        self.write(&entries)
    }

    /// Quita el Borrador de `key`; sin él, no hace nada (y no escribe).
    pub fn discard(&self, key: &str) -> io::Result<()> {
        let mut entries = self.read();
        let before = entries.len();
        entries.retain(|e| e.key != key);
        if entries.len() == before {
            return Ok(());
        }
        self.write(&entries)
    }

    /// Al dejar el editor: `form` es un Borrador si difiere de `saved` (lo guardado del
    /// comando, o el formulario vacío si es nuevo); si coincide, no queda ninguno.
    pub fn keep(&self, key: &str, saved: &Draft, form: &Draft) -> io::Result<()> {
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
        s.save("corregir", &form("Corregir", "arregla {selection}"))
            .unwrap();
        let all = s.list();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].key, "corregir");
        assert_eq!(all[0].title, "Corregir");
        assert_eq!(all[0].draft.prompt, "arregla {selection}");
        assert_eq!(s.get("corregir"), Some(all[0].clone()));
        assert_eq!(s.get("otro"), None);
    }

    #[test]
    fn un_formulario_sin_nombre_se_lista_como_sin_nombre() {
        let s = store("sin-nombre");
        s.save(NEW, &form("  ", "algo")).unwrap();
        assert_eq!(s.list()[0].title, "Comando sin nombre");
    }

    #[test]
    fn uno_por_comando_mas_el_nuevo_y_guardar_de_nuevo_reemplaza() {
        let s = store("varios");
        s.save("a", &form("A", "uno")).unwrap();
        s.save("b", &form("B", "dos")).unwrap();
        s.save(NEW, &form("Nuevo", "tres")).unwrap();
        s.save("a", &form("A", "uno otra vez")).unwrap();
        // El último guardado va primero.
        let keys: Vec<_> = s.list().into_iter().map(|e| e.key).collect();
        assert_eq!(keys, ["a", NEW, "b"]);
        assert_eq!(s.get("a").unwrap().draft.prompt, "uno otra vez");
    }

    #[test]
    fn descartar_quita_solo_ese_borrador() {
        let s = store("descartar");
        s.save("a", &form("A", "uno")).unwrap();
        s.save("b", &form("B", "dos")).unwrap();
        s.discard("a").unwrap();
        s.discard("no-existe").unwrap();
        let keys: Vec<_> = s.list().into_iter().map(|e| e.key).collect();
        assert_eq!(keys, ["b"]);
    }

    #[test]
    fn sobrevive_a_recargar() {
        let s = store("recarga");
        s.save("a", &form("A", "uno")).unwrap();
        let again = Store::new(s.path.clone());
        assert_eq!(again.get("a").unwrap().draft.prompt, "uno");
    }

    #[test]
    fn un_archivo_ilegible_es_no_tener_borradores_y_se_puede_seguir_guardando() {
        let s = store("ilegible");
        std::fs::create_dir_all(s.path.parent().unwrap()).unwrap();
        std::fs::write(&s.path, "{ esto no es json").unwrap();
        assert!(s.list().is_empty());
        s.save("a", &form("A", "uno")).unwrap();
        assert_eq!(s.list().len(), 1);
    }

    #[test]
    fn mantener_guarda_si_difiere_de_lo_guardado_y_borra_si_coincide() {
        let s = store("mantener");
        let saved = form("A", "uno");
        s.keep("a", &saved, &form("A", "uno editado")).unwrap();
        assert_eq!(s.get("a").unwrap().draft.prompt, "uno editado");
        // Volvió a coincidir con lo guardado: no queda nada.
        s.keep("a", &saved, &saved).unwrap();
        assert_eq!(s.get("a"), None);
        // Sin cambios y sin borrador previo: tampoco se escribe nada.
        s.keep("b", &saved, &saved).unwrap();
        assert!(s.list().is_empty());
    }
}
