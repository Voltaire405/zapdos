//! Log rotativo por tamaño. Solo recibe líneas ya saneadas: nunca textos, resultados ni keys
//! (el `Report` de la Invocación no los lleva).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// Tamaño máximo de cada archivo del log de la app.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

pub struct RotatingLog {
    path: PathBuf,
    max: u64,
    /// Serializa escritura y rotación entre hilos.
    lock: Mutex<()>,
}

impl RotatingLog {
    pub fn new(path: PathBuf, max: u64) -> Self {
        RotatingLog {
            path,
            max,
            lock: Mutex::new(()),
        }
    }

    /// Añade `line`; si el archivo pasaría de `max`, antes lo mueve a `<path>.1` (se pierde
    /// el `.1` anterior). Los errores de E/S se ignoran: el log nunca tumba la app.
    pub fn write(&self, line: &str) {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let size = fs::metadata(&self.path).map_or(0, |m| m.len());
        if size > 0 && size + line.len() as u64 + 1 > self.max {
            let mut old = self.path.clone().into_os_string();
            old.push(".1");
            let _ = fs::rename(&self.path, old);
        }
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_log_rota_por_tamano_y_conserva_un_archivo_anterior() {
        let dir = std::env::temp_dir().join(format!("zapdos-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log = RotatingLog::new(dir.join("zapdos.log"), 100);
        for i in 0..10 {
            log.write(&format!("línea {i:02} con relleno hasta treinta"));
        }
        let size = |name: &str| std::fs::metadata(dir.join(name)).unwrap().len();
        assert!(size("zapdos.log") <= 100);
        assert!(size("zapdos.log.1") <= 100);
        let current = std::fs::read_to_string(dir.join("zapdos.log")).unwrap();
        assert!(
            current.ends_with("línea 09 con relleno hasta treinta\n"),
            "{current}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
