//! Launcher: búsqueda difusa de comandos y uso reciente.

use crate::config::{Command, Inputs, Marker};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;

/// Uso reciente: el último uso de cada comando (segundos Unix), en un archivo local.
// ponytail: solo recencia, sin frecuencia; añadir un contador si el orden no convence.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Recents(HashMap<String, u64>);

impl Recents {
    /// Un archivo ilegible o ausente equivale a no tener recientes.
    pub fn parse(src: &str) -> Recents {
        serde_json::from_str(src).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("un mapa de strings serializa siempre")
    }

    pub fn record(&mut self, id: &str, now: u64) {
        self.0.insert(id.to_string(), now);
    }

    fn last(&self, id: &str) -> u64 {
        self.0.get(id).copied().unwrap_or(0)
    }
}

/// Orden de los comandos para `query`, por coincidencia y luego por uso reciente
/// (índices en `commands`). Con la búsqueda vacía, todos y los recientes primero.
pub fn rank(commands: &[Command], query: &str, recents: &Recents) -> Vec<usize> {
    let query = fold(query.trim());
    let mut scored: Vec<(u8, usize)> = commands
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let fields = [c.title.as_str(), c.id.get_ref()]
                .into_iter()
                .chain(c.keywords.iter().map(String::as_str));
            fields
                .map(|f| score(&fold(f), &query))
                .max()
                .flatten()
                .map(|s| (s, i))
        })
        .collect();
    // Estable: a igual puntuación y recencia, el orden de `commands.toml`.
    scored.sort_by_key(|&(s, i)| Reverse((s, recents.last(commands[i].id.get_ref()))));
    scored.into_iter().map(|(_, i)| i).collect()
}

/// Si una fila fija del launcher («Ajustes»…) aparece para `query`, con el fuzzy de `rank`.
pub fn fixed_row_matches(title: &str, query: &str) -> bool {
    score(&fold(title), &fold(query.trim())).is_some()
}

/// Si una fila del launcher se puede ejecutar con lo capturado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowState {
    /// Todos los marcadores del prompt tienen texto.
    Ready,
    /// Solo falta el argumento: Enter o Tab abren el campo.
    NeedsArgument,
    /// Falta la selección o el clipboard («requiere selección»).
    Disabled,
}

pub fn row_state(command: &Command, inputs: &Inputs) -> RowState {
    match command.missing(inputs)[..] {
        [] => RowState::Ready,
        [Marker::Argument] => RowState::NeedsArgument,
        _ => RowState::Disabled,
    }
}

/// Caracteres de la vista previa de la franja de contexto (más «…» si se corta).
pub const PREVIEW_CHARS: usize = 120;

/// La franja de contexto: origen del texto capturado y su vista previa.
pub fn context(inputs: &Inputs, app: &str) -> (String, String) {
    fn nonempty(s: &Option<String>) -> Option<&str> {
        s.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }
    let (label, text) = match (nonempty(&inputs.selection), nonempty(&inputs.clipboard)) {
        (Some(s), _) => (format!("Selección · {app}"), s),
        (None, Some(c)) => ("Clipboard".to_string(), c),
        (None, None) => return ("Sin texto".to_string(), String::new()),
    };
    let mut preview: String = text.chars().take(PREVIEW_CHARS).collect();
    if text.chars().nth(PREVIEW_CHARS).is_some() {
        preview.push('…');
    }
    (label, preview)
}

/// Minúsculas y sin tildes, para comparar como escribe el usuario.
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            c => c,
        })
        .collect()
}

/// Cuánto coincide `query` con `text` (ya plegados): prefijo > inicio de palabra >
/// subcadena > subsecuencia; `None` si no coincide.
fn score(text: &str, query: &str) -> Option<u8> {
    if text.starts_with(query) {
        return Some(4);
    }
    if text.split_whitespace().any(|w| w.starts_with(query)) {
        return Some(3);
    }
    if text.contains(query) {
        return Some(2);
    }
    let mut chars = text.chars();
    query.chars().all(|q| chars.any(|c| c == q)).then_some(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Inputs};

    fn config(commands: &[(&str, &str, &str)]) -> Config {
        let mut src = String::new();
        for (id, title, keywords) in commands {
            src += &format!(
                "[[command]]\nid = \"{id}\"\ntitle = \"{title}\"\n\
                 prompt = \"{{selection}}\"\nkeywords = [{keywords}]\n"
            );
        }
        Config::parse(&src).unwrap()
    }

    fn ids(config: &Config, order: Vec<usize>) -> Vec<&str> {
        order
            .into_iter()
            .map(|i| config.commands[i].id.get_ref().as_str())
            .collect()
    }

    #[test]
    fn dos_o_tres_letras_encuentran_el_comando_por_titulo_id_o_keyword() {
        let c = config(&[
            ("fix", "Corregir ortografía", ""),
            ("translate", "Traducir al inglés", "\"english\""),
            ("tone", "Tono formal", ""),
        ]);
        assert_eq!(
            ids(&c, rank(&c.commands, "cor", &Recents::default())),
            ["fix"]
        );
        assert_eq!(
            ids(&c, rank(&c.commands, "eng", &Recents::default())),
            ["translate"]
        );
        assert_eq!(
            ids(&c, rank(&c.commands, "FIX", &Recents::default())),
            ["fix"]
        );
        // Sin tildes también: «ortografia» encuentra «ortografía».
        assert_eq!(
            ids(&c, rank(&c.commands, "ortografia", &Recents::default())),
            ["fix"]
        );
    }

    #[test]
    fn una_fila_fija_se_busca_con_el_mismo_fuzzy_que_los_comandos() {
        assert!(fixed_row_matches("Ajustes", ""));
        assert!(fixed_row_matches("Ajustes", "aju"));
        assert!(fixed_row_matches("Ajustes", "AJS"));
        assert!(!fixed_row_matches("Ajustes", "traducir"));
    }

    #[test]
    fn con_la_busqueda_vacia_los_recientes_van_primero_y_desempatan_las_coincidencias() {
        let c = config(&[
            ("fix", "Corregir", ""),
            ("tone", "Tono formal", ""),
            ("translate", "Traducir", ""),
        ]);
        let mut recents = Recents::parse("not json");
        recents.record("translate", 100);
        recents.record("fix", 200);
        assert_eq!(
            ids(&c, rank(&c.commands, "", &recents)),
            ["fix", "translate", "tone"]
        );
        // «t» es prefijo de los dos títulos: gana el usado hace menos.
        recents.record("translate", 300);
        assert_eq!(
            ids(&c, rank(&c.commands, "t", &recents)),
            ["translate", "tone"]
        );
        // El archivo local conserva el orden.
        let reloaded = Recents::parse(&recents.to_json());
        assert_eq!(
            ids(&c, rank(&c.commands, "", &reloaded)),
            ["translate", "fix", "tone"]
        );
    }

    fn with_prompt(prompt: &str) -> Config {
        Config::parse(&format!(
            "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"{prompt}\"\n"
        ))
        .unwrap()
    }

    #[test]
    fn sin_su_marcador_el_comando_se_deshabilita_y_si_solo_falta_el_argumento_lo_pide() {
        let none = Inputs::default();
        let selected = Inputs {
            selection: Some("hola".into()),
            ..Inputs::default()
        };
        let only_selection = with_prompt("{selection}");
        let only_argument = with_prompt("{argument}");
        let both = with_prompt("{selection} {argument}");
        let fixed = with_prompt("Di hola");
        let state = |c: &Config, i| row_state(&c.commands[0], i);
        assert_eq!(state(&only_selection, &none), RowState::Disabled);
        assert_eq!(state(&only_selection, &selected), RowState::Ready);
        assert_eq!(state(&only_argument, &selected), RowState::NeedsArgument);
        assert_eq!(state(&both, &none), RowState::Disabled);
        assert_eq!(state(&both, &selected), RowState::NeedsArgument);
        assert_eq!(state(&fixed, &none), RowState::Ready);
    }

    #[test]
    fn la_franja_dice_de_donde_sale_el_texto() {
        let both = Inputs {
            selection: Some("  la selección\n".into()),
            clipboard: Some("copiado".into()),
            argument: None,
        };
        let clip = Inputs {
            selection: Some(String::new()),
            clipboard: Some("copiado".into()),
            argument: None,
        };
        assert_eq!(
            context(&both, "TextEdit"),
            (
                "Selección · TextEdit".to_string(),
                "la selección".to_string()
            )
        );
        assert_eq!(
            context(&clip, "TextEdit"),
            ("Clipboard".to_string(), "copiado".to_string())
        );
        assert_eq!(
            context(&Inputs::default(), "TextEdit"),
            ("Sin texto".to_string(), String::new())
        );
        let long = Inputs {
            selection: Some("x".repeat(500)),
            ..Inputs::default()
        };
        assert_eq!(context(&long, "A").1.chars().count(), PREVIEW_CHARS + 1);
    }
}
