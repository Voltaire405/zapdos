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

/// Lo que el usuario elige en el launcher: una variante por clase de elección. La UI lo envía
/// tal cual (`Choice` en `keys.ts`, escrito a mano como espejo); una elección mal formada falla
/// al deserializarse.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Choice {
    /// Ejecutar un comando: sus argumentos por nombre y la fuente de `{selection|clipboard}`.
    Run {
        id: String,
        arguments: HashMap<String, String>,
        source: Option<String>,
    },
    /// Tab: abrir el chat.
    Chat,
    Notes,
    /// Pegar, pegar como texto plano o copiar una entrada del Historial del portapapeles.
    Paste {
        entry: String,
        action: PasteAction,
    },
    Create,
    Import,
    /// Exportar todos los comandos, o solo `command`.
    Export {
        command: Option<String>,
    },
    Settings,
    /// Abrir un Borrador en el editor (`key`: el id del comando, o la clave del nuevo).
    Draft {
        key: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteAction {
    Paste,
    Plain,
    Copy,
}

/// La clase de una fila del launcher, que la UI recibe en `kind` y de la que decide qué hace
/// Enter (`Row.enter` lleva su etiqueta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    Command,
    Draft,
    Notes,
    Clipboard,
    Create,
    Import,
    Export,
    Settings,
}

impl RowKind {
    /// La etiqueta de la acción de Enter sobre una fila de esta clase.
    pub fn enter_label(self) -> &'static str {
        match self {
            RowKind::Command => "Ejecutar",
            RowKind::Draft => "Abrir borrador",
            RowKind::Notes => "Abrir Notes",
            RowKind::Clipboard => "Abrir historial",
            RowKind::Create => "Crear comando",
            RowKind::Import => "Importar",
            RowKind::Export => "Exportar",
            RowKind::Settings => "Abrir Ajustes",
        }
    }
}

/// Una fila que ordena `rank`: un comando (índice en `commands`) o una fila fija del launcher
/// («Crear comando», «Ajustes»…; índice en `fixed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Command(usize),
    Fixed(usize),
}

/// Orden de las filas para `query`: por coincidencia y luego por uso reciente, comandos y filas
/// fijas (por su título) juntos. Con la búsqueda vacía, todos: los recientes primero, luego los
/// comandos en el orden de `commands.toml` y al final las fijas en el de `fixed`.
pub fn rank(commands: &[Command], fixed: &[&str], query: &str, recents: &Recents) -> Vec<Hit> {
    let query = fold(query.trim());
    let best = |fields: &mut dyn Iterator<Item = &str>| {
        fields.map(|f| score(&fold(f), &query)).max().flatten()
    };
    let mut scored: Vec<(u8, u64, Hit)> =
        (commands.iter().enumerate())
            .filter_map(|(i, c)| {
                let mut fields = [c.title.as_str(), c.id.get_ref()]
                    .into_iter()
                    .chain(c.keywords.iter().map(String::as_str));
                let s = best(&mut fields)?;
                Some((s, recents.last(c.id.get_ref()), Hit::Command(i)))
            })
            .chain((fixed.iter().enumerate()).filter_map(|(i, title)| {
                Some((best(&mut std::iter::once(*title))?, 0, Hit::Fixed(i)))
            }))
            .collect();
    // Estable: a igual puntuación y recencia, el orden de entrada (comandos, luego fijas).
    scored.sort_by_key(|&(s, last, _)| Reverse((s, last)));
    scored.into_iter().map(|(_, _, hit)| hit).collect()
}

/// Con la búsqueda vacía: cuántas de las primeras filas de `hits` (salida de `rank`) son
/// «Sugerencias», los hasta 5 comandos usados más recientemente, del más al menos reciente
/// (`rank` ya los pone primero y en ese orden). 0 si no se ha usado ninguno.
pub fn suggestions(commands: &[Command], hits: &[Hit], recents: &Recents) -> usize {
    hits.iter()
        .take(5)
        .take_while(|h| matches!(h, Hit::Command(i) if recents.last(commands[*i].id.get_ref()) > 0))
        .count()
}

/// Las entradas del comando, una por tipo y en el orden del prompt, para el badge de su fila:
/// `selection`, `clipboard`, `either` (`{selection|clipboard}`) y `argument`.
pub fn uses(command: &Command) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for m in command.markers() {
        let kind = match m {
            Marker::Selection => "selection",
            Marker::Clipboard => "clipboard",
            Marker::Either(_) => "either",
            Marker::Argument(_) => "argument",
        };
        if !out.contains(&kind) {
            out.push(kind);
        }
    }
    out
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
/// subcadena > subsecuencia que empieza en una palabra («ajs» → «ajustes»); `None` si no
/// coincide. La subsecuencia suelta no cuenta: «cre» no es «tradu(c)i(r) al ingl(e)s».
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
    let mut rest = query.chars();
    let first = rest.next()?;
    (text.char_indices())
        .filter(|&(i, c)| {
            c == first
                && text[..i]
                    .chars()
                    .next_back()
                    .is_none_or(char::is_whitespace)
        })
        .any(|(i, c)| {
            let mut chars = text[i + c.len_utf8()..].chars();
            rest.clone().all(|q| chars.any(|c| c == q))
        })
        .then_some(1)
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

    /// Los ids de los comandos en el orden de `rank` (sin filas fijas).
    fn ids<'a>(config: &'a Config, query: &str, recents: &Recents) -> Vec<&'a str> {
        rank(&config.commands, &[], query, recents)
            .into_iter()
            .map(|hit| match hit {
                Hit::Command(i) => config.commands[i].id.get_ref().as_str(),
                Hit::Fixed(_) => unreachable!("sin filas fijas"),
            })
            .collect()
    }

    #[test]
    fn dos_o_tres_letras_encuentran_el_comando_por_titulo_id_o_keyword() {
        let c = config(&[
            ("fix", "Corregir ortografía", ""),
            ("translate", "Traducir al inglés", "\"english\""),
            ("tone", "Tono formal", ""),
        ]);
        assert_eq!(ids(&c, "cor", &Recents::default()), ["fix"]);
        assert_eq!(ids(&c, "eng", &Recents::default()), ["translate"]);
        assert_eq!(ids(&c, "FIX", &Recents::default()), ["fix"]);
        // Sin tildes también: «ortografia» encuentra «ortografía».
        assert_eq!(ids(&c, "ortografia", &Recents::default()), ["fix"]);
    }

    #[test]
    fn una_fila_fija_se_ordena_junto_a_los_comandos_por_coincidencia() {
        let c = config(&[
            ("translate", "Traducir al inglés", ""),
            ("explain", "Explicar de forma simple", ""),
            ("recrear", "Recrear imagen", ""),
        ]);
        let fixed = ["Zapdos Notes", "Crear comando", "Ajustes"];
        let rank = |q| rank(&c.commands, &fixed, q, &Recents::default());
        // «cre»: el prefijo de «Crear comando» antes que la subcadena de «Recrear»; las
        // letras sueltas de «Traducir…» y «Explicar…» no cuentan.
        assert_eq!(rank("cre"), [Hit::Fixed(1), Hit::Command(2)]);
        assert_eq!(rank("aju"), [Hit::Fixed(2)]);
        assert_eq!(rank("AJS"), [Hit::Fixed(2)]);
        assert_eq!(rank("traducir"), [Hit::Command(0)]);
        // Vacía: los comandos y después las fijas, cada uno en su orden.
        assert_eq!(rank("").len(), 6);
        assert_eq!(rank("")[3..], [Hit::Fixed(0), Hit::Fixed(1), Hit::Fixed(2)]);
    }

    #[test]
    fn la_subsecuencia_empieza_en_una_palabra() {
        assert_eq!(score("ajustes", "ajs"), Some(1));
        assert_eq!(score("traducir al ingles", "tai"), Some(1));
        assert_eq!(score("traducir al ingles", "cre"), None);
        assert_eq!(score("explicar de forma simple", "cre"), None);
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
        assert_eq!(ids(&c, "", &recents), ["fix", "translate", "tone"]);
        // «t» es prefijo de los dos títulos: gana el usado hace menos.
        recents.record("translate", 300);
        assert_eq!(ids(&c, "t", &recents), ["translate", "tone"]);
        // El archivo local conserva el orden.
        let reloaded = Recents::parse(&recents.to_json());
        assert_eq!(ids(&c, "", &reloaded), ["translate", "fix", "tone"]);
    }

    #[test]
    fn las_sugerencias_son_los_cinco_usados_mas_recientes() {
        let c = config(&[
            ("a", "A", ""),
            ("b", "B", ""),
            ("c", "C", ""),
            ("d", "D", ""),
            ("e", "E", ""),
            ("f", "F", ""),
            ("g", "G", ""),
        ]);
        let n = |r: &Recents| suggestions(&c.commands, &rank(&c.commands, &[], "", r), r);
        // Sin usos: ninguna sugerencia, solo comandos.
        assert_eq!(n(&Recents::default()), 0);
        let mut r = Recents::default();
        r.record("c", 10);
        r.record("a", 20);
        assert_eq!(n(&r), 2);
        // Seis usados: solo los cinco más recientes; el más antiguo vuelve a «Comandos».
        for (i, id) in ["b", "d", "e", "f"].iter().enumerate() {
            r.record(id, 30 + i as u64);
        }
        assert_eq!(n(&r), 5);
        assert_eq!(ids(&c, "", &r)[..5], ["f", "e", "d", "b", "a"]);
    }

    fn with_prompt(prompt: &str) -> Config {
        Config::parse(&format!(
            "[[command]]\nid = \"c\"\ntitle = \"C\"\nprompt = \"{prompt}\"\n"
        ))
        .unwrap()
    }

    #[test]
    fn el_badge_dice_que_entradas_usa_el_comando() {
        let uses = |prompt| uses(&with_prompt(prompt).commands[0]);
        assert_eq!(uses("Corrige: {selection}"), ["selection"]);
        assert_eq!(uses("Resume: {clipboard}"), ["clipboard"]);
        assert_eq!(uses("Resume {selection|clipboard}"), ["either"]);
        assert_eq!(
            uses("{clipboard} {selection} {argument} {selection}"),
            ["clipboard", "selection", "argument"]
        );
        assert_eq!(uses("Di {argument}"), ["argument"]);
        assert!(uses("Di hola").is_empty());
    }

    #[test]
    fn la_eleccion_llega_tipada_con_los_datos_de_su_variante() {
        let run: Choice = serde_json::from_str(
            r#"{"type":"run","id":"fix","arguments":{"idioma":"fr"},"source":"clipboard"}"#,
        )
        .unwrap();
        assert_eq!(
            run,
            Choice::Run {
                id: "fix".into(),
                arguments: HashMap::from([("idioma".into(), "fr".into())]),
                source: Some("clipboard".into()),
            }
        );
        let paste: Choice =
            serde_json::from_str(r#"{"type":"paste","entry":"e1","action":"plain"}"#).unwrap();
        assert_eq!(
            paste,
            Choice::Paste {
                entry: "e1".into(),
                action: PasteAction::Plain
            }
        );
        let export: Choice = serde_json::from_str(r#"{"type":"export","command":null}"#).unwrap();
        assert_eq!(export, Choice::Export { command: None });
        let draft: Choice = serde_json::from_str(r#"{"type":"draft","key":":nuevo"}"#).unwrap();
        assert_eq!(
            draft,
            Choice::Draft {
                key: ":nuevo".into()
            }
        );
        for (json, choice) in [
            (r#"{"type":"notes"}"#, Choice::Notes),
            (r#"{"type":"chat"}"#, Choice::Chat),
            (r#"{"type":"create"}"#, Choice::Create),
            (r#"{"type":"import"}"#, Choice::Import),
            (r#"{"type":"settings"}"#, Choice::Settings),
        ] {
            assert_eq!(serde_json::from_str::<Choice>(json).unwrap(), choice);
        }
    }

    #[test]
    fn una_eleccion_mal_formada_no_se_deserializa() {
        for bad in [
            r#"{"type":"teleport"}"#,                         // variante desconocida
            r#"{"id":"fix","arguments":{}}"#,                 // sin tipo
            r#"{"type":"run","arguments":{},"source":null}"#, // run sin id
            r#"{"type":"run","id":"fix","arguments":["a"]}"#, // argumentos que no son un mapa
            r#"{"type":"paste","entry":"e1"}"#,               // pegar sin acción
            r#"{"type":"paste","entry":"e1","action":"explode"}"#, // acción desconocida
            r#"{"type":"paste","action":"paste"}"#,           // pegar sin entrada
            r#"{"type":"draft"}"#,                            // borrador sin clave
        ] {
            assert!(serde_json::from_str::<Choice>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn cada_tipo_de_fila_trae_la_etiqueta_de_su_enter() {
        let labels: Vec<_> = [
            RowKind::Command,
            RowKind::Draft,
            RowKind::Notes,
            RowKind::Clipboard,
            RowKind::Create,
            RowKind::Import,
            RowKind::Export,
            RowKind::Settings,
        ]
        .map(RowKind::enter_label)
        .into();
        assert_eq!(
            labels,
            [
                "Ejecutar",
                "Abrir borrador",
                "Abrir Notes",
                "Abrir historial",
                "Crear comando",
                "Importar",
                "Exportar",
                "Abrir Ajustes"
            ]
        );
        assert_eq!(
            serde_json::to_string(&RowKind::Clipboard).unwrap(),
            r#""clipboard""#
        );
    }
}
