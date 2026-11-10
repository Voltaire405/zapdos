//! API keys en el llavero: generic password con service `zapdos` y account `<provider.id>`.
//! El único sitio que lee y escribe keys; la app y el spike pasan por aquí.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub const SERVICE: &str = "zapdos";
/// Solo en depuración: directorio con una key de prueba por proveedor (`<dir>/<id>`, 0600).
/// Los e2e la usan porque cada compilación cambia el cdhash y el llavero volvería a pedir
/// la contraseña.
const TEST_KEYS_ENV: &str = "ZAPDOS_TEST_KEYS_DIR";
/// Solo en depuración: otra account para la key, para que los e2e de Ajustes nunca pisen
/// la key real.
const ACCOUNT_ENV: &str = "ZAPDOS_KEY_ACCOUNT";

pub fn account(id: &str) -> String {
    zapdos_core::debug_env(ACCOUNT_ENV).unwrap_or_else(|| id.to_string())
}

/// Las keys ya leídas, por account. Advertencia: una key cambiada fuera de Zapdos (`security`,
/// Acceso a Llaveros) no se ve hasta reiniciar la app.
static READ: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn cached<T>(f: impl FnOnce(&mut HashMap<String, String>) -> T) -> T {
    f(READ
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default())
}

/// La primera lectura puede abrir el diálogo del llavero; las siguientes salen de memoria.
pub fn read_key(id: &str) -> Result<Option<String>, String> {
    let id = &account(id);
    if let Some(dir) = zapdos_core::debug_env(TEST_KEYS_ENV)
        && let Some(key) = key_from_test_dir(Path::new(&dir), id)
    {
        return Ok(Some(key));
    }
    if let Some(key) = cached(|c| c.get(id).cloned()) {
        return Ok(Some(key));
    }
    match keyring::Entry::new(SERVICE, id).and_then(|e| e.get_password()) {
        Ok(key) => Ok(Some(cached(|c| c.entry(id.clone()).or_insert(key).clone()))),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("no se pudo leer la key de `{id}`: {e}")),
    }
}

pub fn save_key(id: &str, key: &str) -> Result<(), String> {
    let id = account(id);
    keyring::Entry::new(SERVICE, &id)
        .and_then(|e| e.set_password(key))
        .map_err(|e| format!("no se pudo guardar en el llavero: {e}"))?;
    cached(|c| c.insert(id, key.to_string()));
    Ok(())
}

pub fn delete_key(id: &str) -> Result<(), String> {
    let id = account(id);
    cached(|c| c.remove(&id));
    match keyring::Entry::new(SERVICE, &id).and_then(|e| e.delete_credential()) {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("no se pudo borrar del llavero: {e}")),
    }
}

/// Si hay key en el llavero, sin leer su valor: la búsqueda solo carga atributos, así no
/// abre el diálogo del llavero para las keys guardadas con `security`.
pub fn has_key(id: &str) -> bool {
    if keyring::Entry::store_status().is_err() {
        return false;
    }
    let id = account(id);
    let spec = HashMap::from([("service", SERVICE), ("user", id.as_str())]);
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
