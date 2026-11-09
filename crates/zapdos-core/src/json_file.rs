use serde::de::DeserializeOwned;
use std::io;
use std::path::Path;

/// Un corte a mitad nunca deja el archivo truncado.
pub(crate) fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

/// El ilegible se copia a `<archivo>.corrupto`: la próxima escritura lo reemplazaría sin rastro.
pub(crate) fn read_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    let json = std::fs::read_to_string(path).unwrap_or_default();
    if json.trim().is_empty() {
        return T::default();
    }
    serde_json::from_str(&json).unwrap_or_else(|e| {
        eprintln!("zapdos: {} ilegible, se ignora: {e}", path.display());
        let mut aside = path.as_os_str().to_owned();
        aside.push(".corrupto");
        let _ = std::fs::copy(path, aside);
        T::default()
    })
}
