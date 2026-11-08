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
}
