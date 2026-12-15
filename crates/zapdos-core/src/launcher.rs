use crate::config::{Argument, Command, Marker};
use crate::drafts;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;

/// Segundos Unix.
// ponytail: solo recencia, sin frecuencia; añadir un contador si el orden no convence.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Recents(HashMap<String, u64>);

impl Recents {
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

/// La UI lo envía tal cual: `Choice` en `keys.ts` es su espejo a mano. Crear, Ajustes y abrir un
/// Borrador no están: la UI los resuelve sola.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Choice {
    /// `source`: la elegida para `{selection|clipboard}`.
    Run {
        id: String,
        arguments: HashMap<String, String>,
        source: Option<String>,
    },
    /// Tab: abrir el chat.
    Chat,
    Application {
        id: String,
    },
    Notes,
    /// `entry`: el id de una entrada del Historial del portapapeles.
    Paste {
        entry: String,
        action: PasteAction,
    },
    Import,
    /// `None`: todos los comandos.
    Export {
        command: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteAction {
    Paste,
    Plain,
    Copy,
}

/// De ella decide la UI qué hace Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    Command,
    Draft,
    Application,
    Notes,
    Clipboard,
    Create,
    Import,
    Export,
    Settings,
}

impl RowKind {
    pub fn enter_label(self) -> &'static str {
        match self {
            RowKind::Command => "Ejecutar",
            RowKind::Draft => "Abrir borrador",
            RowKind::Application => "Abrir aplicación",
            RowKind::Notes => "Abrir Notes",
            RowKind::Clipboard => "Abrir historial",
            RowKind::Create => "Crear comando",
            RowKind::Import => "Importar",
            RowKind::Export => "Exportar",
            RowKind::Settings => "Abrir Ajustes",
        }
    }
}

/// El nombre de Finder puede estar traducido. También se busca por el nombre del paquete.
pub struct Application {
    pub title: String,
    pub alias: String,
    pub path: std::path::PathBuf,
}

/// Índice en la lista correspondiente de esta apertura del launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Command(usize),
    Fixed(usize),
    Draft(usize),
    Application(usize),
}

/// El atajo va con la sintaxis de `commands.toml` (`Cmd+,`); el orden de entrada es el de la
/// lista vacía.
pub struct Fixed {
    pub id: &'static str,
    pub title: &'static str,
    pub hotkey: Option<String>,
    pub kind: RowKind,
}

/// Una fila del launcher tal como la recibe la vista.
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub id: String,
    pub title: String,
    /// Atajo con los símbolos de macOS (`⌃⌥U`).
    pub hotkey: Option<String>,
    pub provider: String,
    pub model: String,
    pub arguments: Vec<Argument>,
    pub uses: Vec<&'static str>,
    /// Las fuentes entre las que elige el usuario (radios); vacío si el prompt no tiene `{a|b}`.
    pub sources: Vec<&'static str>,
    /// Solo en la primera fila de cada sección, y solo con la búsqueda vacía.
    pub section: Option<&'static str>,
    pub draft: Option<drafts::Key>,
    pub kind: RowKind,
    pub enter: &'static str,
}

impl Row {
    fn plain(id: String, title: String, kind: RowKind, section: Option<&'static str>) -> Row {
        Row {
            id,
            title,
            hotkey: None,
            provider: String::new(),
            model: String::new(),
            arguments: vec![],
            uses: vec![],
            sources: vec![],
            section,
            draft: None,
            kind,
            enter: kind.enter_label(),
        }
    }

    fn of_command(c: &Command, section: Option<&'static str>) -> Row {
        let model = c.registry_model();
        Row {
            hotkey: c.hotkey.as_deref().map(symbols),
            provider: model.provider.to_string(),
            model: model.id.to_string(),
            arguments: c.arguments(),
            uses: uses(c),
            sources: c.sources(),
            ..Row::plain(
                c.id.get_ref().clone(),
                c.title.clone(),
                RowKind::Command,
                section,
            )
        }
    }

    fn of_draft(d: &drafts::Entry, section: Option<&'static str>) -> Row {
        Row {
            draft: Some(d.key.clone()),
            ..Row::plain(
                format!("borrador:{}", d.key),
                d.title.clone(),
                RowKind::Draft,
                section,
            )
        }
    }
}

/// Las filas finales del launcher para `query`, sin E/S. Con la búsqueda vacía: los Borradores
/// primero (sección «Borradores»), luego, si ya se usó algún comando, «Sugerencias» (los 5 más
/// recientes) y «Comandos», y al final las filas fijas en su orden. Al buscar no hay secciones y
/// Borradores, comandos, aplicaciones y filas fijas se ordenan por coincidencia y recencia.
pub fn rows(
    commands: &[Command],
    fixed: &[Fixed],
    drafts: &[drafts::Entry],
    applications: &[Application],
    recents: &Recents,
    query: &str,
) -> Vec<Row> {
    let searching = !query.trim().is_empty();
    let ranked: &[drafts::Entry] = if searching { drafts } else { &[] };
    let fixed_ids: Vec<(&str, &str)> = fixed.iter().map(|f| (f.id, f.title)).collect();
    let draft_titles: Vec<&str> = ranked.iter().map(|d| d.title.as_str()).collect();
    let apps = if searching { applications } else { &[] };
    let hits = rank(commands, &fixed_ids, &draft_titles, apps, query, recents);
    let suggested = if searching {
        0
    } else {
        suggestions(commands, &fixed_ids, &hits, recents)
    };
    let leading = if searching { &[][..] } else { drafts };
    let mut rows: Vec<Row> = (leading.iter().enumerate())
        .map(|(n, d)| Row::of_draft(d, (n == 0).then_some("Borradores")))
        .collect();
    rows.extend(hits.into_iter().enumerate().map(|(n, hit)| {
        let section = match n {
            _ if suggested == 0 => None,
            0 => Some("Sugerencias"),
            n if n == suggested => Some("Comandos"),
            _ => None,
        };
        match hit {
            Hit::Command(i) => Row::of_command(&commands[i], section),
            Hit::Fixed(i) => {
                let f = &fixed[i];
                let mut row = Row::plain(f.id.into(), f.title.into(), f.kind, section);
                row.hotkey = f.hotkey.as_deref().map(symbols);
                row
            }
            Hit::Application(i) => Row::plain(
                format!("app:{i}"),
                applications[i].title.clone(),
                RowKind::Application,
                None,
            ),
            Hit::Draft(i) => Row::of_draft(&ranked[i], section),
        }
    }));
    rows
}

/// `Ctrl+Alt+K` → `⌃⌥K`, como lo escribe macOS.
pub fn symbols(hotkey: &str) -> String {
    hotkey
        .split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "⌃".into(),
            "shift" => "⇧".into(),
            "alt" | "option" => "⌥".into(),
            "super" | "cmd" | "command" | "meta" | "cmdorctrl" | "commandorcontrol" => "⌘".into(),
            _ if part.len() == 1 => part.to_ascii_uppercase(),
            // `KeyU`/`Digit1` (nombres de código) se muestran como U/1.
            _ => match part.strip_prefix("Key").or(part.strip_prefix("Digit")) {
                Some(k) if k.len() == 1 => k.to_ascii_uppercase(),
                _ => part.to_string(),
            },
        })
        .collect()
}

/// Orden de las filas para `query`: por coincidencia y luego por uso reciente, comandos, filas
/// fijas y Borradores (por su título) juntos. Con la búsqueda vacía, todos: los recientes primero,
/// luego los comandos en el orden de `commands.toml`, las fijas en el de `fixed` y los Borradores.
fn rank(
    commands: &[Command],
    fixed: &[(&str, &str)],
    drafts: &[&str],
    applications: &[Application],
    query: &str,
    recents: &Recents,
) -> Vec<Hit> {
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
            .chain((fixed.iter().enumerate()).filter_map(|(i, (id, title))| {
                Some((
                    best(&mut std::iter::once(*title))?,
                    recents.last(id),
                    Hit::Fixed(i),
                ))
            }))
            .chain((drafts.iter().enumerate()).filter_map(|(i, title)| {
                Some((best(&mut std::iter::once(*title))?, 0, Hit::Draft(i)))
            }))
            .chain(applications.iter().enumerate().filter_map(|(i, app)| {
                let score = best(&mut [app.title.as_str(), app.alias.as_str()].into_iter())?;
                Some((score, 0, Hit::Application(i)))
            }))
            .collect();
    // Estable: a igual puntuación y recencia, el orden de entrada (comandos, fijas, Borradores).
    scored.sort_by_key(|&(s, last, _)| Reverse((s, last)));
    scored.into_iter().map(|(_, _, hit)| hit).collect()
}

/// Cuántas de las primeras filas de `hits` son «Sugerencias»: `rank` ya pone primero los usados,
/// del más al menos reciente.
fn suggestions(
    commands: &[Command],
    fixed: &[(&str, &str)],
    hits: &[Hit],
    recents: &Recents,
) -> usize {
    let used = |h: &Hit| match *h {
        Hit::Command(i) => recents.last(commands[i].id.get_ref()) > 0,
        Hit::Fixed(i) => recents.last(fixed[i].0) > 0,
        Hit::Draft(_) | Hit::Application(_) => false,
    };
    hits.iter().take(5).take_while(|h| used(h)).count()
}

/// Para el badge de la fila.
fn uses(command: &Command) -> Vec<&'static str> {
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

/// `text` y `query` ya plegados. La subsecuencia debe empezar en una palabra: «cre» no es
/// «tradu(c)i(r) al ingl(e)s».
fn score(text: &str, query: &str) -> Option<u8> {
    if text == query && !query.is_empty() {
        return Some(5);
    }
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

    #[test]
    fn aplicaciones_solo_al_buscar_por_nombre_localizado_o_de_paquete() {
        let apps = [Application {
            title: "Música".into(),
            alias: "Audio".into(),
            path: "/Applications/Audio.app".into(),
        }];
        let c = config(&[("buscar", "Música para estudiar", "")]);
        let search = |q| rows(&c.commands, &[], &[], &apps, &Recents::default(), q);
        assert_eq!(ids_of(&search("  ")), ["buscar"]);
        assert_eq!(ids_of(&search("aud")), ["app:0"]);
        let found = search("MUSICA");
        assert_eq!(ids_of(&found), ["app:0", "buscar"]);
        assert_eq!(found[0].enter, "Abrir aplicación");
        assert_eq!(found[0].kind, RowKind::Application);
        assert!(found[0].uses.is_empty());
        assert!(search("xyz").is_empty());
    }

    fn ids<'a>(config: &'a Config, query: &str, recents: &Recents) -> Vec<&'a str> {
        rank(&config.commands, &[], &[], &[], query, recents)
            .into_iter()
            .map(|hit| match hit {
                Hit::Command(i) => config.commands[i].id.get_ref().as_str(),
                Hit::Fixed(_) | Hit::Draft(_) | Hit::Application(_) => {
                    unreachable!("sin filas fijas ni Borradores")
                }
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
        assert_eq!(ids(&c, "ortografia", &Recents::default()), ["fix"]);
    }

    #[test]
    fn una_fila_fija_se_ordena_junto_a_los_comandos_por_coincidencia() {
        let c = config(&[
            ("translate", "Traducir al inglés", ""),
            ("explain", "Explicar de forma simple", ""),
            ("recrear", "Recrear imagen", ""),
        ]);
        let fixed = [
            ("n", "Zapdos Notes"),
            ("c", "Crear comando"),
            ("a", "Ajustes"),
        ];
        let rank = |q| rank(&c.commands, &fixed, &[], &[], q, &Recents::default());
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
        let n = |r: &Recents| {
            suggestions(
                &c.commands,
                &[],
                &rank(&c.commands, &[], &[], &[], "", r),
                r,
            )
        };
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

    fn config_with_hotkey(commands: &[(&str, &str, Option<&str>)]) -> Config {
        let mut src = String::new();
        for (id, title, hotkey) in commands {
            src += &format!(
                "[[command]]\nid = \"{id}\"\ntitle = \"{title}\"\nprompt = \"{{selection}}\"\n"
            );
            if let Some(h) = hotkey {
                src += &format!("hotkey = \"{h}\"\n");
            }
        }
        Config::parse(&src).unwrap()
    }

    fn fixed() -> Vec<Fixed> {
        let row = |id, title, hotkey: Option<&str>, kind| Fixed {
            id,
            title,
            hotkey: hotkey.map(String::from),
            kind,
        };
        vec![
            row(
                "zapdos:notas",
                "Zapdos Notes",
                Some("Alt+Cmd+N"),
                RowKind::Notes,
            ),
            row("zapdos:crear", "Crear comando", None, RowKind::Create),
            row(
                "zapdos:ajustes",
                "Ajustes",
                Some("Cmd+,"),
                RowKind::Settings,
            ),
        ]
    }

    fn draft(key: drafts::Key, title: &str) -> drafts::Entry {
        drafts::Entry {
            key,
            title: title.into(),
            draft: Default::default(),
        }
    }

    fn command(id: &str) -> drafts::Key {
        drafts::Key::Command { id: id.into() }
    }

    fn ids_of(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.id.as_str()).collect()
    }

    fn sections(rows: &[Row]) -> Vec<(&str, &str)> {
        (rows.iter())
            .filter_map(|r| Some((r.section?, r.id.as_str())))
            .collect()
    }

    #[test]
    fn con_la_busqueda_vacia_van_los_comandos_y_despues_las_fijas_en_su_orden() {
        let c = config_with_hotkey(&[
            ("fix", "Corregir", Some("Ctrl+Alt+U")),
            ("tone", "Tono", None),
        ]);
        let rows = rows(&c.commands, &fixed(), &[], &[], &Recents::default(), "");
        assert_eq!(
            ids_of(&rows),
            [
                "fix",
                "tone",
                "zapdos:notas",
                "zapdos:crear",
                "zapdos:ajustes"
            ]
        );
        // Sin nada usado ni Borradores, ninguna sección.
        assert!(sections(&rows).is_empty());
        let got: Vec<_> = (rows.iter())
            .map(|r| (r.kind, r.enter, r.hotkey.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                (RowKind::Command, "Ejecutar", Some("⌃⌥U")),
                (RowKind::Command, "Ejecutar", None),
                (RowKind::Notes, "Abrir Notes", Some("⌥⌘N")),
                (RowKind::Create, "Crear comando", None),
                (RowKind::Settings, "Abrir Ajustes", Some("⌘,")),
            ]
        );
    }

    #[test]
    fn al_buscar_las_fijas_se_ordenan_con_los_comandos_por_coincidencia() {
        let c = config(&[
            ("translate", "Traducir al inglés", ""),
            ("recrear", "Recrear imagen", ""),
        ]);
        let rows = rows(&c.commands, &fixed(), &[], &[], &Recents::default(), "cre");
        assert_eq!(ids_of(&rows), ["zapdos:crear", "recrear"]);
        assert_eq!(
            ids_of(&super::rows(
                &c.commands,
                &fixed(),
                &[],
                &[],
                &Recents::default(),
                "ajs"
            )),
            ["zapdos:ajustes"]
        );
    }

    #[test]
    fn con_la_busqueda_vacia_los_borradores_van_primero_en_su_seccion() {
        let c = config(&[("fix", "Corregir", ""), ("tone", "Tono", "")]);
        let drafts = [
            draft(command("fix"), "Corregir v2"),
            draft(drafts::Key::New, "Comando sin nombre"),
        ];
        let rows = rows(&c.commands, &fixed(), &drafts, &[], &Recents::default(), "");
        assert_eq!(
            ids_of(&rows)[..4],
            ["borrador:fix", "borrador::nuevo", "fix", "tone"]
        );
        // El encabezado va solo sobre el primero; sin usos no hay «Sugerencias» ni «Comandos».
        assert_eq!(sections(&rows), [("Borradores", "borrador:fix")]);
        assert_eq!(rows[0].kind, RowKind::Draft);
        assert_eq!(rows[0].enter, "Abrir borrador");
        assert_eq!(rows[0].draft, Some(command("fix")));
        assert_eq!(rows[2].draft, None);
    }

    #[test]
    fn al_buscar_los_borradores_se_rankean_por_titulo_con_lo_demas() {
        let c = config(&[("fix", "Corregir", ""), ("tone", "Tono", "")]);
        let drafts = [
            draft(command("tone"), "Corregir tono"),
            draft(drafts::Key::New, "Otro"),
        ];
        let rows = rows(
            &c.commands,
            &fixed(),
            &drafts,
            &[],
            &Recents::default(),
            "corr",
        );
        // Prefijo en «Corregir» y en «Corregir tono»: el comando va antes por orden de entrada.
        assert_eq!(ids_of(&rows), ["fix", "borrador:tone"]);
        assert!(sections(&rows).is_empty());
    }

    #[test]
    fn las_secciones_solo_salen_con_la_busqueda_vacia_y_algo_usado() {
        let c = config(&[("a", "A", ""), ("b", "B", ""), ("c", "C", "")]);
        let mut recents = Recents::default();
        recents.record("b", 10);
        let rows_for = |q, d: &[drafts::Entry]| rows(&c.commands, &fixed(), d, &[], &recents, q);
        assert_eq!(
            sections(&rows_for("", &[])),
            [("Sugerencias", "b"), ("Comandos", "a")]
        );
        assert!(sections(&rows_for("b", &[])).is_empty());
        let with_draft = rows_for("", &[draft(command("a"), "A v2")]);
        assert_eq!(
            sections(&with_draft),
            [
                ("Borradores", "borrador:a"),
                ("Sugerencias", "b"),
                ("Comandos", "a")
            ]
        );
    }

    #[test]
    fn una_fila_fija_usada_tambien_es_sugerencia() {
        let c = config(&[("a", "A", ""), ("b", "B", "")]);
        let mut recents = Recents::default();
        recents.record("b", 10);
        recents.record("zapdos:notas", 20);
        let rows = rows(&c.commands, &fixed(), &[], &[], &recents, "");
        assert_eq!(
            sections(&rows),
            [("Sugerencias", "zapdos:notas"), ("Comandos", "a")]
        );
        assert_eq!(ids_of(&rows)[..3], ["zapdos:notas", "b", "a"]);
    }

    #[test]
    fn tras_borrar_un_comando_sus_filas_y_secciones_desaparecen() {
        let mut config = config(&[("a", "A", ""), ("b", "B", "")]);
        let mut recents = Recents::default();
        recents.record("b", 10);
        let rows = |c: &Config| rows(&c.commands, &fixed(), &[], &[], &recents, "");
        assert_eq!(ids_of(&rows(&config))[..2], ["b", "a"]);
        // `b` era el único usado: sin él no queda ninguna sección, aunque el reciente siga.
        config.commands.retain(|c| c.id.get_ref() != "b");
        let after = rows(&config);
        assert_eq!(ids_of(&after)[..2], ["a", "zapdos:notas"]);
        assert!(!ids_of(&after).contains(&"b"));
        assert!(sections(&after).is_empty());
    }

    #[test]
    fn la_fila_se_serializa_con_lo_que_la_ui_espera() {
        let c = config(&[("fix", "Corregir", "")]);
        let rows = rows(
            &c.commands,
            &[],
            &[draft(drafts::Key::New, "Comando sin nombre")],
            &[],
            &Recents::default(),
            "",
        );
        let json = serde_json::to_value(&rows).unwrap();
        assert_eq!(json[0]["id"], "borrador::nuevo");
        assert_eq!(json[0]["kind"], "draft");
        assert_eq!(json[0]["enter"], "Abrir borrador");
        assert_eq!(json[0]["section"], "Borradores");
        assert_eq!(json[0]["draft"], serde_json::json!({"type": "new"}));
        assert_eq!(json[1]["kind"], "command");
        assert_eq!(json[1]["uses"], serde_json::json!(["selection"]));
        assert_eq!(json[1]["draft"], serde_json::Value::Null);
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
        for (json, choice) in [
            (
                r#"{"type":"application","id":"app:0"}"#,
                Choice::Application { id: "app:0".into() },
            ),
            (r#"{"type":"notes"}"#, Choice::Notes),
            (r#"{"type":"chat"}"#, Choice::Chat),
            (r#"{"type":"import"}"#, Choice::Import),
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
        ] {
            assert!(serde_json::from_str::<Choice>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn cada_tipo_de_fila_trae_la_etiqueta_de_su_enter() {
        let labels: Vec<_> = [
            RowKind::Command,
            RowKind::Draft,
            RowKind::Application,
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
                "Abrir aplicación",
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
