//! Launcher: búsqueda difusa de comandos y uso reciente.

use crate::config::{Command, Marker};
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

/// Si una fila fija del launcher («Crear comando») coincide con `query`, con el mismo fuzzy
/// que los comandos. Con la búsqueda vacía, siempre.
pub fn matches(title: &str, query: &str) -> bool {
    score(&fold(title), &fold(query.trim())).is_some()
}

/// Qué hace Enter sobre una fila. El launcher abre sin leer nada: si la selección o el
/// clipboard quedan vacíos se avisa al ejecutar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowState {
    Ready,
    /// El prompt usa el argumento: Enter o Tab abren el campo.
    NeedsArgument,
}

pub fn row_state(command: &Command) -> RowState {
    match command.markers().contains(&Marker::Argument) {
        true => RowState::NeedsArgument,
        false => RowState::Ready,
    }
}

/// La franja del launcher: qué leerá el comando al ejecutarlo («Usa: selección»); vacía
/// si solo usa el argumento o nada.
pub fn uses(command: &Command) -> String {
    let read: Vec<&str> = (command.markers().into_iter())
        .filter_map(|m| match m {
            Marker::Selection => Some("selección"),
            Marker::Clipboard => Some("clipboard"),
            Marker::Argument => None,
        })
        .collect();
    match read.is_empty() {
        true => String::new(),
        false => format!("Usa: {}", read.join(", ")),
    }
}

/// Minúsculas y sin tildes, para comparar como escribe el usuario.
pub(crate) fn fold(s: &str) -> String {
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
    use crate::config::Config;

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

    #[test]
    fn las_filas_fijas_se_buscan_con_el_mismo_fuzzy() {
        assert!(matches("Crear comando", ""));
        assert!(matches("Crear comando", "crea"));
        assert!(matches("Crear comando", "comando"));
        assert!(matches("Crear comando", "crcm"));
        assert!(!matches("Crear comando", "traducir"));
    }

    fn with_prompt(prompt: &str) -> Config {
        Config::parse(&format!(
            "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"{prompt}\"\n"
        ))
        .unwrap()
    }

    #[test]
    fn la_fila_pide_el_argumento_si_el_prompt_lo_usa_y_nunca_se_deshabilita() {
        let state = |prompt| row_state(&with_prompt(prompt).commands[0]);
        assert_eq!(state("{selection}"), RowState::Ready);
        assert_eq!(state("{clipboard}"), RowState::Ready);
        assert_eq!(state("Di hola"), RowState::Ready);
        assert_eq!(state("{argument}"), RowState::NeedsArgument);
        assert_eq!(state("{selection} {argument}"), RowState::NeedsArgument);
    }

    #[test]
    fn la_franja_dice_que_leera_el_comando() {
        let uses = |prompt| uses(&with_prompt(prompt).commands[0]);
        assert_eq!(uses("Corrige: {selection}"), "Usa: selección");
        assert_eq!(uses("Resume: {clipboard}"), "Usa: clipboard");
        assert_eq!(
            uses("{clipboard} {selection} {argument}"),
            "Usa: clipboard, selección"
        );
        assert_eq!(uses("Di {argument}"), "");
        assert_eq!(uses("Di hola"), "");
    }
}
