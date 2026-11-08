//! Zapdos Notes: cada nota es `<id>.md` en una carpeta, legible y versionable fuera de Zapdos;
//! `notes.json` guarda lo que no es texto (fijada, cuándo se abrió, cuándo se borró y la nota
//! vigente). Borrar mueve el archivo a `.trash/`, de donde se restaura durante `TRASH_DAYS`.
//! El id es estable (milisegundos de creación): el título sale de la primera línea y cambia al
//! escribir, así que nunca nombra el archivo.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// Días que una nota borrada se puede restaurar antes de purgarse.
const TRASH_DAYS: u64 = 30;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const INDEX: &str = "notes.json";
const TRASH: &str = ".trash";
const UNTITLED: &str = "Sin título";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    #[serde(default)]
    current: Option<String>,
    #[serde(default)]
    notes: BTreeMap<String, Meta>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Meta {
    #[serde(default)]
    pinned: bool,
    /// Milisegundos Unix de la última vez que se abrió.
    #[serde(default)]
    opened: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deleted: Option<u64>,
}

/// Una nota en una lista: la de notas o la de borradas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub chars: usize,
    pub pinned: bool,
    /// Cuándo se abrió (en la papelera, cuándo se borró), en milisegundos Unix.
    pub at: u64,
}

/// El título de una nota: su primera línea con texto, sin las marcas de título de markdown.
pub fn title(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty());
    match line.map(|l| l.trim_start_matches('#').trim()) {
        Some(t) if !t.is_empty() => t.chars().take(120).collect(),
        _ => UNTITLED.into(),
    }
}

/// Un id llega del WebView: solo dígitos, letras y guiones, para que nunca salga de la carpeta.
fn valid(id: &str) -> io::Result<&str> {
    let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    ok.then_some(id)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "id de nota no válido"))
}

/// Escribe en un archivo temporal y lo renombra: un corte a mitad nunca deja la nota truncada.
fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Las notas de `dir` (se crea al escribir la primera).
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    fn path(&self, id: &str) -> io::Result<PathBuf> {
        Ok(self.dir.join(format!("{}.md", valid(id)?)))
    }

    fn trashed(&self, id: &str) -> io::Result<PathBuf> {
        Ok(self
            .dir
            .join(TRASH)
            .join(self.path(id)?.file_name().expect("nombre de nota")))
    }

    /// Un `notes.json` ilegible se copia a `notes.json.corrupto` antes de que la próxima escritura
    /// lo reemplace: las fijadas se pierden, pero no sin rastro.
    fn index(&self) -> Index {
        let path = self.dir.join(INDEX);
        let json = std::fs::read_to_string(&path).unwrap_or_default();
        if json.trim().is_empty() {
            return Index::default();
        }
        serde_json::from_str(&json).unwrap_or_else(|_| {
            let _ = std::fs::copy(&path, path.with_extension("json.corrupto"));
            Index::default()
        })
    }

    fn save_index(&self, index: &Index) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let json = serde_json::to_vec_pretty(index).map_err(io::Error::other)?;
        write_atomic(&self.dir.join(INDEX), &json)
    }

    fn edit_index<T>(&self, f: impl FnOnce(&mut Index) -> T) -> io::Result<T> {
        let mut index = self.index();
        let out = f(&mut index);
        self.save_index(&index)?;
        Ok(out)
    }

    /// Los ids de los `.md` de `dir`.
    fn ids(dir: &Path) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return vec![];
        };
        let id =
            |e: std::fs::DirEntry| Some(e.file_name().to_str()?.strip_suffix(".md")?.to_string());
        entries
            .flatten()
            .filter_map(id)
            .filter(|id| valid(id).is_ok())
            .collect()
    }

    /// Los `.md` de `dir` con su texto.
    fn scan(dir: &Path) -> Vec<(String, String)> {
        let read = |id: String| {
            let text = std::fs::read_to_string(dir.join(format!("{id}.md"))).ok()?;
            Some((id, text))
        };
        Self::ids(dir).into_iter().filter_map(read).collect()
    }

    fn summary(id: String, text: &str, pinned: bool, at: u64) -> Summary {
        Summary {
            title: title(text),
            chars: text.chars().count(),
            pinned,
            at,
            id,
        }
    }

    /// Las notas: primero las fijadas y, dentro de cada grupo, la abierta más recientemente.
    pub fn list(&self) -> Vec<Summary> {
        let index = self.index();
        let mut out: Vec<Summary> = Self::scan(&self.dir)
            .into_iter()
            .map(|(id, text)| {
                let (pinned, opened) = index
                    .notes
                    .get(&id)
                    .map_or((false, 0), |m| (m.pinned, m.opened));
                Self::summary(id, &text, pinned, opened)
            })
            .collect();
        out.sort_by(|a, b| (b.pinned, b.at, &b.id).cmp(&(a.pinned, a.at, &a.id)));
        out
    }

    /// Las borradas, la última primero. Purga las de más de `TRASH_DAYS`.
    pub fn trash(&self, now: u64) -> io::Result<Vec<Summary>> {
        let mut index = self.index();
        let mut changed = false;
        let mut out = vec![];
        for (id, text) in Self::scan(&self.dir.join(TRASH)) {
            // Sin fecha (índice perdido o archivo movido a mano): los días cuentan desde ahora.
            let meta = index.notes.entry(id.clone()).or_default();
            changed |= meta.deleted.is_none();
            let (deleted, pinned) = (*meta.deleted.get_or_insert(now), meta.pinned);
            if now.saturating_sub(deleted) > TRASH_DAYS * DAY_MS {
                std::fs::remove_file(self.trashed(&id)?)?;
                index.notes.remove(&id);
                changed = true;
                continue;
            }
            out.push(Self::summary(id, &text, pinned, deleted));
        }
        if changed {
            self.save_index(&index)?;
        }
        out.sort_by(|a, b| (b.at, &b.id).cmp(&(a.at, &a.id)));
        Ok(out)
    }

    /// La nota vigente (la última abierta), si sigue existiendo.
    pub fn current(&self) -> Option<String> {
        let id = self.index().current?;
        self.path(&id).ok()?.exists().then_some(id)
    }

    /// Una nota nueva y vacía, que pasa a ser la vigente.
    pub fn create(&self, now: u64) -> io::Result<String> {
        std::fs::create_dir_all(&self.dir)?;
        let mut ms = now;
        while self.path(&ms.to_string())?.exists() || self.trashed(&ms.to_string())?.exists() {
            ms += 1;
        }
        let id = ms.to_string();
        write_atomic(&self.path(&id)?, b"")?;
        self.open(&id, now)?;
        Ok(id)
    }

    /// El texto de la nota; la marca como abierta ahora y como la vigente.
    pub fn open(&self, id: &str, now: u64) -> io::Result<String> {
        let text = std::fs::read_to_string(self.path(id)?)?;
        self.edit_index(|i| {
            i.notes.entry(id.into()).or_default().opened = now;
            i.current = Some(id.into());
        })?;
        Ok(text)
    }

    /// Guarda el texto de una nota que existe (borrada no: la papelera manda).
    pub fn save(&self, id: &str, text: &str) -> io::Result<()> {
        let path = self.path(id)?;
        if !path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "la nota ya no existe",
            ));
        }
        write_atomic(&path, text.as_bytes())
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.index().notes.get(id).is_some_and(|m| m.pinned)
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> io::Result<()> {
        valid(id)?;
        self.edit_index(|i| i.notes.entry(id.into()).or_default().pinned = pinned)
    }

    /// Mueve la nota a la papelera.
    pub fn delete(&self, id: &str, now: u64) -> io::Result<()> {
        self.delete_many(&[id.to_string()], now)
    }

    /// Todas a la papelera.
    pub fn delete_all(&self, now: u64) -> io::Result<()> {
        self.delete_many(&Self::ids(&self.dir), now)
    }

    /// Mueve las notas a la papelera y anota cuándo con una sola escritura del índice.
    fn delete_many(&self, ids: &[String], now: u64) -> io::Result<()> {
        std::fs::create_dir_all(self.dir.join(TRASH))?;
        let mut moved = vec![];
        let result = ids.iter().try_for_each(|id| {
            std::fs::rename(self.path(id)?, self.trashed(id)?)?;
            moved.push(id);
            Ok(())
        });
        // Lo ya movido queda anotado aunque una falle a mitad.
        self.edit_index(|i| {
            for id in moved {
                i.notes.entry(id.clone()).or_default().deleted = Some(now);
                if i.current.as_ref() == Some(id) {
                    i.current = None;
                }
            }
        })?;
        result
    }

    /// Saca la nota de la papelera y la abre.
    pub fn restore(&self, id: &str, now: u64) -> io::Result<String> {
        let path = self.path(id)?;
        if path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "ya existe una nota con ese id",
            ));
        }
        std::fs::rename(self.trashed(id)?, path)?;
        self.edit_index(|i| i.notes.entry(id.into()).or_default().deleted = None)?;
        self.open(id, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("zapdos-notes-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Store::new(dir)
    }

    #[test]
    fn el_titulo_es_la_primera_linea_con_texto_sin_almohadillas() {
        assert_eq!(
            title("\n\n## Glosario de negocio\ntexto"),
            "Glosario de negocio"
        );
        assert_eq!(title("  \n#\n"), UNTITLED);
        assert_eq!(title(""), UNTITLED);
        assert_eq!(title("```rust\nfn x() {}"), "```rust");
    }

    #[test]
    fn crear_guardar_y_reabrir_conserva_el_texto_en_un_md() {
        let s = store("crear");
        let id = s.create(1_000).unwrap();
        s.save(&id, "# Hola\n\n- [ ] tarea").unwrap();
        assert_eq!(
            std::fs::read_to_string(s.dir.join(format!("{id}.md"))).unwrap(),
            "# Hola\n\n- [ ] tarea"
        );
        assert_eq!(s.open(&id, 2_000).unwrap(), "# Hola\n\n- [ ] tarea");
        assert_eq!(s.current(), Some(id.clone()));
        let list = s.list();
        assert_eq!(list.len(), 1);
        assert_eq!(
            (list[0].title.as_str(), list[0].chars, list[0].at),
            ("Hola", 19, 2_000)
        );
    }

    #[test]
    fn dos_notas_en_el_mismo_milisegundo_no_se_pisan() {
        let s = store("ids");
        let a = s.create(5).unwrap();
        let b = s.create(5).unwrap();
        assert_ne!(a, b);
        assert_eq!(s.list().len(), 2);
    }

    #[test]
    fn la_lista_pone_las_fijadas_primero_y_luego_la_mas_reciente() {
        let s = store("orden");
        let viejo = s.create(1).unwrap();
        let fijada = s.create(2).unwrap();
        let nuevo = s.create(3).unwrap();
        s.set_pinned(&fijada, true).unwrap();
        let ids: Vec<_> = s.list().into_iter().map(|n| n.id).collect();
        assert_eq!(ids, [fijada, nuevo, viejo]);
    }

    #[test]
    fn borrar_va_a_la_papelera_y_restaurar_la_devuelve() {
        let s = store("papelera");
        let id = s.create(1).unwrap();
        s.save(&id, "importante").unwrap();
        s.delete(&id, 10).unwrap();
        assert!(s.list().is_empty());
        assert_eq!(s.current(), None);
        assert!(
            s.save(&id, "pisado").is_err(),
            "una borrada no se sobrescribe"
        );
        let trash = s.trash(20).unwrap();
        assert_eq!((trash[0].id.as_str(), trash[0].at), (id.as_str(), 10));
        assert_eq!(s.restore(&id, 30).unwrap(), "importante");
        assert!(s.trash(40).unwrap().is_empty());
        assert_eq!(s.list().len(), 1);
    }

    #[test]
    fn la_papelera_purga_lo_borrado_hace_mas_de_treinta_dias() {
        let s = store("purga");
        let id = s.create(1).unwrap();
        s.delete(&id, 0).unwrap();
        assert_eq!(s.trash(TRASH_DAYS * DAY_MS).unwrap().len(), 1);
        assert!(s.trash(TRASH_DAYS * DAY_MS + 1).unwrap().is_empty());
        assert!(!s.dir.join(TRASH).join(format!("{id}.md")).exists());
    }

    #[test]
    fn una_borrada_sin_fecha_en_el_indice_no_se_purga() {
        let s = store("sin-fecha");
        std::fs::create_dir_all(s.dir.join(TRASH)).unwrap();
        std::fs::write(s.dir.join(TRASH).join("42.md"), "a mano").unwrap();
        let now = 100 * TRASH_DAYS * DAY_MS;
        let trash = s.trash(now).unwrap();
        assert_eq!((trash[0].id.as_str(), trash[0].at), ("42", now));
        assert_eq!(
            s.trash(now + DAY_MS).unwrap().len(),
            1,
            "la fecha quedó guardada"
        );
    }

    #[test]
    fn un_indice_ilegible_se_guarda_aparte_antes_de_reescribirse() {
        let s = store("corrupto");
        let id = s.create(1).unwrap();
        std::fs::write(s.dir.join(INDEX), "{roto").unwrap();
        s.set_pinned(&id, true).unwrap();
        assert_eq!(
            std::fs::read_to_string(s.dir.join("notes.json.corrupto")).unwrap(),
            "{roto"
        );
        assert!(s.list()[0].pinned);
    }

    #[test]
    fn borrar_todas_las_deja_en_la_papelera() {
        let s = store("todas");
        s.create(1).unwrap();
        s.create(2).unwrap();
        s.delete_all(3).unwrap();
        assert!(s.list().is_empty());
        assert_eq!(s.trash(4).unwrap().len(), 2);
    }

    #[test]
    fn un_id_con_ruta_no_sale_de_la_carpeta() {
        let s = store("ruta");
        for id in ["../commands", "a/b", "", ".trash"] {
            assert!(s.save(id, "x").is_err(), "{id}");
            assert!(s.open(id, 1).is_err(), "{id}");
            assert!(s.delete(id, 1).is_err(), "{id}");
        }
    }
}
