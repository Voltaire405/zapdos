//! Registro de modelos (ADR-0004): los únicos modelos que Zapdos ofrece y las opciones que
//! admite cada uno. Viene con cada versión de la app; el usuario no lo amplía.

/// Un modelo del registro.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// Id de la API.
    pub id: &'static str,
    /// Nombre visible.
    pub name: &'static str,
    /// Proveedor que lo sirve; también es la cuenta de su key en el llavero.
    pub provider: &'static str,
    /// Esfuerzos de razonamiento que admite (`output_config.effort`).
    pub efforts: &'static [&'static str],
    /// Si acepta `temperature`. Ninguno lo hace: un valor no por defecto devuelve 400.
    pub temperature: bool,
}

const EFFORTS: &[&str] = &["low", "medium", "high"];

/// ponytail: constante en Rust en vez de un toml embebido; mismo efecto, sin parser.
pub const MODELS: [Model; 3] = [
    Model {
        id: "claude-opus-5-5",
        name: "Claude Opus 5.5",
        provider: "anthropic",
        efforts: EFFORTS,
        temperature: false,
    },
    Model {
        id: "claude-sonnet-5-5",
        name: "Claude Sonnet 5.5",
        provider: "anthropic",
        efforts: EFFORTS,
        temperature: false,
    },
    Model {
        id: "claude-haiku-5-5",
        name: "Claude Haiku 5.5",
        provider: "anthropic",
        efforts: EFFORTS,
        temperature: false,
    },
];

/// El modelo predeterminado si `commands.toml` no fija `default_model`.
pub const DEFAULT_MODEL: &str = "claude-haiku-5-5";

/// El modelo del registro con ese id.
pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// Ids del campo `model` de Raycast para los modelos del registro: los valores de `AI.Model`
/// en los tipos de `@raycast/api` 2.11.1, el mismo espacio de ids que un export real
/// (`google-gemini-3.8-flash` = `AI.Model["Google_Gemini_3.8_Flash"]`).
const RAYCAST: [(&str, &str); 3] = [
    ("anthropic-claude-opus-5-5", "claude-opus-5-5"),
    ("anthropic-claude-sonnet-5-5", "claude-sonnet-5-5"),
    ("anthropic-claude-haiku-5-5", "claude-haiku-5-5"),
];

/// El modelo del registro para un `model` de Raycast, o para un id del registro (un JSON
/// exportado por Zapdos). `None`: no es un Claude del registro.
pub fn from_raycast(id: &str) -> Option<&'static Model> {
    let id = RAYCAST
        .iter()
        .find(|(r, _)| *r == id)
        .map_or(id, |(_, z)| z);
    find(id)
}

/// El `model` de Raycast para un id del registro (el inverso de `from_raycast`).
pub fn to_raycast(id: &str) -> Option<&'static str> {
    RAYCAST.iter().find(|(_, z)| *z == id).map(|(r, _)| *r)
}

/// Si un `outputBehavior` de Raycast copia el resultado; el resto pega. El manual solo
/// documenta `open-in-raycast` y `replace-selection`, que pegan.
pub fn raycast_copies(output_behavior: &str) -> bool {
    output_behavior.contains("copy")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_registro_lista_opus_sonnet_y_haiku_con_esfuerzos_y_sin_temperatura() {
        let ids: Vec<_> = MODELS.iter().map(|m| m.id).collect();
        assert_eq!(
            ids,
            ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]
        );
        for m in &MODELS {
            assert_eq!(m.provider, "anthropic");
            assert_eq!(m.efforts, ["low", "medium", "high"]);
            assert!(!m.temperature, "{}", m.id);
        }
        assert_eq!(find(DEFAULT_MODEL).unwrap().name, "Claude Haiku 5.5");
        assert_eq!(find("gpt-4o-mini"), None);
    }

    #[test]
    fn los_ids_de_raycast_de_claude_se_traducen_al_registro_y_el_resto_no() {
        let id = |r: &str| from_raycast(r).map(|m| m.id);
        assert_eq!(id("anthropic-claude-opus-5-5"), Some("claude-opus-5-5"));
        assert_eq!(id("anthropic-claude-sonnet-5-5"), Some("claude-sonnet-5-5"));
        assert_eq!(id("anthropic-claude-haiku-5-5"), Some("claude-haiku-5-5"));
        assert_eq!(id("claude-sonnet-5-5"), Some("claude-sonnet-5-5"));
        assert_eq!(id("anthropic-claude-sonnet-5"), None);
        assert_eq!(id("google-gemini-3.8-flash"), None);
    }
}
