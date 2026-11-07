//! API keys en el llavero: generic password con service `zapdos` y account `<provider.id>`.
//! El único sitio que lee y escribe keys; la app y el spike pasan por aquí.

use std::collections::HashMap;
use std::path::Path;
use zapdos_core::config::Provider;

/// Llavero: service `zapdos`, account = id del proveedor.
pub const SERVICE: &str = "zapdos";
/// Solo en depuración: directorio con una key de prueba por proveedor (`<dir>/<id>`, 0600).
/// Los e2e la usan porque cada compilación cambia el cdhash y el llavero volvería a pedir
/// la contraseña.
const TEST_KEYS_ENV: &str = "ZAPDOS_TEST_KEYS_DIR";

/// La key del proveedor si la requiere (`None` si no hay). Solo «no existe» cuenta como
/// falta de key; otro error (diálogo denegado…) se devuelve. Leerla puede abrir el diálogo
/// del llavero. Si el proveedor no tiene key de prueba, se sigue con el llavero.
pub fn read_key(p: &Provider) -> Result<Option<String>, String> {
    let id = p.id.get_ref();
    if !p.requires_key {
        return Ok(None);
    }
    if let (true, Ok(dir)) = (cfg!(debug_assertions), std::env::var(TEST_KEYS_ENV))
        && let Some(key) = key_from_test_dir(Path::new(&dir), id)
    {
        return Ok(Some(key));
    }
    match keyring::Entry::new(SERVICE, id).and_then(|e| e.get_password()) {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("no se pudo leer la key de `{id}`: {e}")),
    }
}

/// Guarda (o sustituye) la key del proveedor `id`.
pub fn save_key(id: &str, key: &str) -> Result<(), String> {
    keyring::Entry::new(SERVICE, id)
        .and_then(|e| e.set_password(key))
        .map_err(|e| format!("no se pudo guardar en el llavero: {e}"))
}

/// Si hay key en el llavero, sin leer su valor: la búsqueda solo carga atributos, así no
/// abre el diálogo del llavero para las keys guardadas con `security`.
pub fn has_key(id: &str) -> bool {
    if keyring::Entry::store_status().is_err() {
        return false;
    }
    let spec = HashMap::from([("service", SERVICE), ("user", id)]);
    keyring_core::Entry::search(&spec).is_ok_and(|found| !found.is_empty())
}

fn key_from_test_dir(dir: &Path, id: &str) -> Option<String> {
    let key = std::fs::read_to_string(dir.join(id)).ok()?;
    Some(key.trim().to_string()).filter(|k| !k.is_empty())
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_key_de_prueba_se_lee_de_un_archivo_por_proveedor() {
        let dir = std::env::temp_dir().join(format!("zapdos-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("anthropic"), "sk-ant-FAKE\n").unwrap();
        std::fs::write(dir.join("vacia"), "\n").unwrap();
        assert_eq!(
            super::key_from_test_dir(&dir, "anthropic").as_deref(),
            Some("sk-ant-FAKE")
        );
        assert_eq!(super::key_from_test_dir(&dir, "vacia"), None);
        assert_eq!(super::key_from_test_dir(&dir, "openai"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
