//! El JSON de AI Commands de Raycast. Importar (ticket 07): de JSON a comandos, plan de
//! conflictos por nombre y aplicación atómica sobre `commands.toml`. Exportar (ticket 08):
//! de comandos a JSON, con los campos de Zapdos que Raycast ignora.

use super::{Config, Output};
use crate::models;

/// Un comando leído del JSON, ya traducido a Zapdos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub title: String,
    /// Con los marcadores de Raycast intactos.
    pub prompt: String,
    /// Id del registro; `None` = el modelo predeterminado.
    pub model: Option<&'static str>,
    pub effort: Option<String>,
    pub output: Output,
    pub hotkey: Option<String>,
    pub warnings: Vec<Warning>,
}

/// Avisos de un comando importado, que se importa igual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// El `model` de Raycast no es un Claude del registro: pasa al predeterminado.
    DefaultModel(String),
    /// Un marcador que Zapdos no rellena (`{snippet}`…), tal cual: queda como texto literal.
    UnsupportedMarker(String),
    /// El atajo ya lo usa otro comando (o el launcher): se importa sin atajo.
    HotkeyTaken { hotkey: String, owner: String },
}

/// Lee el JSON entero o nada: cualquier error describe el objeto que falla. El esfuerzo de un
/// comando sin `model` se valida con el modelo predeterminado de `config`.
pub fn parse(json: &str, config: &Config) -> Result<Vec<Imported>, String> {
    use serde_json::Value;
    let value: Value =
        serde_json::from_str(json).map_err(|e| format!("El archivo no es un JSON válido: {e}"))?;
    let Value::Array(objects) = value else {
        return Err("El JSON debe ser una lista de comandos de Raycast".into());
    };
    objects
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let n = i + 1;
            let text = |key: &str| match o.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.clone())),
                Some(_) => Err(format!("El comando {n} tiene `{key}` que no es texto")),
            };
            let required = |key: &str| {
                text(key)?
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| format!("El comando {n} no tiene `{key}`"))
            };
            if !o.is_object() {
                return Err(format!("El comando {n} no es un objeto"));
            }
            let title = required("title")?.trim().to_string();
            let prompt = required("prompt")?;
            if let Some(name) = super::legacy_variable(&prompt) {
                return Err(format!(
                    "«{title}» usa `{{{{{name}}}}}`, que Zapdos no admite: usa `{{selection}}` o `{{clipboard}}`"
                ));
            }
            let mut warnings = Vec::new();
            let model = match text("model")? {
                None => None,
                Some(id) => match models::from_raycast(&id) {
                    Some(m) => Some(m),
                    None => {
                        warnings.push(Warning::DefaultModel(id));
                        None
                    }
                },
            };
            let effort = text("effort")?;
            if let Some(e) = &effort {
                let m = model.unwrap_or_else(|| config.registry_default());
                if !m.efforts.contains(&e.as_str()) {
                    return Err(format!(
                        "«{title}»: {} no admite el esfuerzo `{e}`: usa {}",
                        m.name,
                        m.efforts.join(", ")
                    ));
                }
            }
            // `output` (de Zapdos) manda: `outputBehavior` no distingue Copiar.
            let output = match (text("output")?, text("outputBehavior")?) {
                (Some(o), _) => match o.as_str() {
                    "paste" => Output::Paste,
                    "copy" => Output::Copy,
                    _ => {
                        return Err(format!(
                            "«{title}»: `output` es `{o}`: usa `paste` o `copy`"
                        ));
                    }
                },
                (None, Some(b)) if models::raycast_copies(&b) => Output::Copy,
                _ => Output::Paste,
            };
            warnings.extend(
                (super::unsupported_markers(&prompt).into_iter())
                    .map(|m| Warning::UnsupportedMarker(m.to_string())),
            );
            Ok(Imported {
                title,
                prompt,
                model: model.map(|m| m.id),
                effort,
                output,
                hotkey: text("hotkey")?,
                warnings,
            })
        })
        .collect()
}

/// Un comando en el JSON exportado: la forma de Raycast y, detrás, los campos de Zapdos que
/// Raycast ignora.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Exported<'a> {
    title: &'a str,
    prompt: &'a str,
    /// Sin modelo propio se omite: al importarlo sigue al predeterminado de quien importa.
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<&'static str>,
    /// Raycast solo documenta estos dos: Pegar → `replace-selection`, Copiar →
    /// `open-in-raycast` (el resultado queda en Raycast, no en el documento).
    output_behavior: &'static str,
    creativity: &'static str,
    output: Output,
    #[serde(skip_serializing_if = "Option::is_none")]
    effort: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hotkey: Option<&'a str>,
}

/// El JSON de todos los comandos (`id: None`) o de uno, con el nombre de archivo sugerido.
pub fn export(config: &Config, id: Option<&str>) -> Result<(String, String), String> {
    let (name, commands) = match id {
        None => (
            "zapdos-commands.json".into(),
            config.commands.iter().collect(),
        ),
        Some(id) => {
            let c = config
                .command(id)
                .ok_or_else(|| format!("No existe el comando `{id}`"))?;
            (format!("{}.json", c.title), vec![c])
        }
    };
    let exported: Vec<Exported> = commands
        .into_iter()
        .map(|c| Exported {
            title: &c.title,
            prompt: c.prompt.get_ref(),
            model: (c.model.as_ref()).and_then(|_| models::to_raycast(c.registry_model().id)),
            output_behavior: match c.output {
                Output::Paste => "replace-selection",
                Output::Copy => "open-in-raycast",
            },
            creativity: "none",
            output: c.output,
            effort: c.effort(),
            hotkey: c.hotkey.as_deref(),
        })
        .collect();
    let json = serde_json::to_string_pretty(&exported).map_err(|e| format!("{e}"))?;
    Ok((name, json))
}

/// La respuesta a «ya existe un comando con ese nombre».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Replace,
    /// Se importa con el sufijo « (2)» (o el siguiente libre).
    KeepBoth,
    Skip,
}

/// Lo que se escribirá: cada comando con su id, o los que sustituyen a uno existente.
#[derive(Debug)]
pub struct Plan {
    steps: Vec<(String, Imported)>,
    summary: Summary,
}

/// El resumen que ve el usuario al terminar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Comandos nuevos (también los de «Conservar ambos»).
    pub imported: usize,
    pub replaced: usize,
    pub skipped: usize,
    /// Importados o reemplazados que pasaron al modelo predeterminado.
    pub defaulted: usize,
    /// Los avisos de lo que se escribe, con el nombre del comando.
    pub warnings: Vec<(String, Warning)>,
}

impl Plan {
    pub fn summary(&self) -> &Summary {
        &self.summary
    }
}

impl Summary {
    /// Para el log: solo cuentas, nunca nombres ni prompts.
    pub fn counts(&self) -> String {
        format!(
            "importados={} reemplazados={} omitidos={} predeterminado={} avisos={}",
            self.imported,
            self.replaced,
            self.skipped,
            self.defaulted,
            self.warnings.len()
        )
    }

    /// El resumen que ve el usuario, con un aviso por línea.
    pub fn text(&self) -> String {
        let mut text = format!(
            "Importados: {}. Reemplazados: {}. Omitidos: {}. Pasados al modelo predeterminado: {}.",
            self.imported, self.replaced, self.skipped, self.defaulted
        );
        for (title, w) in &self.warnings {
            text += &match w {
                Warning::DefaultModel(id) => {
                    format!("\n«{title}»: `{id}` no está en Zapdos; usa el modelo predeterminado.")
                }
                Warning::UnsupportedMarker(m) => format!("\n«{title}»: `{m}` no se rellenará."),
                Warning::HotkeyTaken { hotkey, owner } => {
                    format!("\n«{title}»: `{hotkey}` ya lo usa «{owner}»; se importa sin atajo.")
                }
            };
        }
        text
    }
}

/// Decide qué se hace con cada comando. `ask(nombre)` solo se llama ante un nombre que ya
/// existe y devuelve la decisión y si vale para todos los conflictos siguientes.
pub fn plan(
    config: &Config,
    items: Vec<Imported>,
    mut ask: impl FnMut(&str) -> (Decision, bool),
) -> Plan {
    let mut ids: Vec<String> = config
        .commands
        .iter()
        .map(|c| c.id.get_ref().clone())
        .collect();
    // Nombre → id: los del archivo y los que ya se van a escribir.
    let mut titles: Vec<(String, String)> = (config.commands.iter())
        .map(|c| (c.title.clone(), c.id.get_ref().clone()))
        .collect();
    let mut steps: Vec<(String, Imported)> = Vec::new();
    let mut summary = Summary::default();
    let mut always = None;
    for mut item in items {
        let existing = titles
            .iter()
            .find(|(t, _)| *t == item.title)
            .map(|(_, id)| id.clone());
        // «Aplicar a todos»: la primera respuesta vale para los conflictos siguientes.
        let decision = existing.as_ref().map(|_| {
            always.unwrap_or_else(|| {
                let (d, all) = ask(&item.title);
                if all {
                    always = Some(d);
                }
                d
            })
        });
        match (existing, decision) {
            (_, Some(Decision::Skip)) => {
                summary.skipped += 1;
                continue;
            }
            (Some(id), Some(Decision::Replace)) => {
                // Si el reemplazado ya estaba en el plan (mismo JSON), su paso se sustituye
                // y no cuenta dos veces.
                let before = steps.len();
                steps.retain(|(planned, _)| *planned != id);
                if steps.len() == before {
                    summary.replaced += 1;
                }
                steps.push((id, item));
            }
            (_, keep) => {
                if keep == Some(Decision::KeepBoth) {
                    // La copia, como al duplicar, sin el atajo.
                    item.hotkey = None;
                    item.title = (2..)
                        .map(|n| format!("{} ({n})", item.title))
                        .find(|t| titles.iter().all(|(taken, _)| taken != t))
                        .expect("hay sufijos libres");
                }
                summary.imported += 1;
                let id = super::free_id(&item.title, |id| ids.iter().any(|t| t == id));
                ids.push(id.clone());
                titles.push((item.title.clone(), id.clone()));
                steps.push((id, item));
            }
        }
    }
    // Los atajos en uso: el launcher y los comandos que no se reemplazan; luego, en orden,
    // los que se importan. Uno repetido se descarta con aviso.
    let mut hotkeys: Vec<(String, String)> = std::iter::once((
        "Launcher".to_string(),
        config.launcher.effective_hotkey().to_string(),
    ))
    .chain(
        (config.commands.iter())
            .filter(|c| steps.iter().all(|(id, _)| id != c.id.get_ref()))
            .filter_map(|c| Some((c.title.clone(), c.hotkey.clone()?))),
    )
    .collect();
    for (_, item) in &mut steps {
        let Some(hotkey) = item.hotkey.take() else {
            continue;
        };
        match hotkeys.iter().find(|(_, h)| super::same_hotkey(h, &hotkey)) {
            Some((owner, _)) => item.warnings.push(Warning::HotkeyTaken {
                hotkey,
                owner: owner.clone(),
            }),
            None => {
                hotkeys.push((item.title.clone(), hotkey.clone()));
                item.hotkey = Some(hotkey);
            }
        }
    }
    for (_, item) in &steps {
        if item
            .warnings
            .iter()
            .any(|w| matches!(w, Warning::DefaultModel(_)))
        {
            summary.defaulted += 1;
        }
        (summary.warnings).extend(
            item.warnings
                .iter()
                .map(|w| (item.title.clone(), w.clone())),
        );
    }
    Plan { steps, summary }
}

/// El texto de `commands.toml` con el plan aplicado, sin tocar el resto del archivo. Todo o
/// nada: se escribe con `ConfigHandle::edit`, que valida antes de escribir.
pub fn apply(src: &str, plan: &Plan) -> Result<String, String> {
    use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};
    let mut doc: DocumentMut = src.parse().map_err(|e| format!("{e}"))?;
    let commands = doc
        .entry("command")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or("`command` no es una lista de tablas")?;
    for (id, item) in &plan.steps {
        let existing = commands
            .iter_mut()
            .find(|t| t.get("id").and_then(Item::as_str) == Some(id.as_str()));
        let table = match existing {
            // Reemplazar: se conserva la línea del id (y su comentario).
            Some(t) => {
                let keys: Vec<String> = t.iter().map(|(k, _)| k.to_string()).collect();
                keys.iter()
                    .filter(|k| *k != "id")
                    .for_each(|k| drop(t.remove(k)));
                t
            }
            None => {
                let mut t = Table::new();
                t["id"] = value(id.as_str());
                commands.push(t);
                commands.iter_mut().last().expect("recién añadida")
            }
        };
        table["title"] = value(item.title.as_str());
        if let Some(m) = item.model {
            table["model"] = value(m);
        }
        if let Some(e) = &item.effort {
            table["effort"] = value(e.as_str());
        }
        if item.output == Output::Copy {
            table["output"] = value("copy");
        }
        if let Some(h) = &item.hotkey {
            table["hotkey"] = value(h.as_str());
        }
        table["prompt"] = value(item.prompt.as_str());
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMPROVE_WRITING: &str = include_str!("../../fixtures/improve-writing.json");

    #[test]
    fn el_ejemplo_del_usuario_pasa_al_modelo_predeterminado_con_pegar_y_aviso() {
        let items = parse(IMPROVE_WRITING, &cfg()).unwrap();
        assert_eq!(items.len(), 1);
        let c = &items[0];
        assert_eq!(c.title, "Improve Writing");
        assert!(
            c.prompt
                .starts_with("# Instrucciones\n\nMejora la redacción")
        );
        assert!(c.prompt.ends_with("## Texto a mejorar\n\n{selection}"));
        assert_eq!(c.model, None);
        assert_eq!(c.output, Output::Paste);
        assert_eq!((c.effort.as_deref(), c.hotkey.as_deref()), (None, None));
        assert_eq!(
            c.warnings,
            [Warning::DefaultModel("google-gemini-3.8-flash".into())]
        );
    }

    #[test]
    fn modelo_claude_salida_que_copia_y_extras_de_zapdos_se_respetan() {
        let json = r#"[{"title": "T", "prompt": "{clipboard} {snippet} {browser-tab} {\"x\": 1} {argument name=\"Idioma\"}",
            "model": "anthropic-claude-sonnet-5-5", "outputBehavior": "copy-to-clipboard",
            "effort": "high", "hotkey": "Ctrl+Alt+T", "icon": "star", "creativity": "low",
            "highlightEdits": false, "promptTemplateMentionFormat": "qualified-v1", "tags": ["a"]}]"#;
        let c = &parse(json, &cfg()).unwrap()[0];
        assert_eq!(c.model, Some("claude-sonnet-5-5"));
        assert_eq!(c.output, Output::Copy);
        assert_eq!(c.effort.as_deref(), Some("high"));
        assert_eq!(c.hotkey.as_deref(), Some("Ctrl+Alt+T"));
        assert_eq!(
            c.warnings,
            [
                Warning::UnsupportedMarker("{snippet}".into()),
                Warning::UnsupportedMarker("{browser-tab}".into())
            ]
        );
        let paste = parse(
            r#"[{"title": "T", "prompt": "p", "outputBehavior": "replace-selection"}]"#,
            &cfg(),
        );
        assert_eq!(paste.unwrap()[0].output, Output::Paste);
    }

    #[test]
    fn un_json_invalido_o_un_comando_sin_title_o_prompt_da_un_error_claro() {
        let err = |json: &str| parse(json, &cfg()).unwrap_err();
        assert!(err("[{").contains("no es un JSON válido"), "{}", err("[{"));
        assert!(err("{}").contains("lista"));
        let second = r#"[{"title": "A", "prompt": "a"}, {"prompt": "b"}]"#;
        assert_eq!(err(second), "El comando 2 no tiene `title`");
        assert_eq!(
            err(r#"[{"title": "A", "prompt": " "}]"#),
            "El comando 1 no tiene `prompt`"
        );
        assert!(err(r#"[{"title": "A", "prompt": "{{input}}"}]"#).contains("«A»"));
        assert!(err(r#"[{"title": "A", "prompt": "a", "effort": "max"}]"#).contains("`max`"));
    }

    fn cfg() -> Config {
        Config::parse(SRC).unwrap()
    }

    const SRC: &str = r#"# Mis comandos
default_model = "claude-sonnet-5-5"

[[command]]
id = "fix"   # el mío
title = "Corregir"
prompt = "Corrige: {selection}"

[[command]]
id = "eco"
title = "Eco"
prompt = "{clipboard}"
"#;

    fn item(title: &str) -> Imported {
        Imported {
            title: title.into(),
            prompt: format!("{title}: {{selection}}"),
            model: Some("claude-opus-5-5"),
            effort: None,
            output: Output::Copy,
            hotkey: None,
            warnings: vec![],
        }
    }

    /// Importa `titles` sobre `SRC` respondiendo `answer` a cada pregunta; devuelve la config
    /// resultante, el resumen y cuántas veces se preguntó.
    fn import(titles: &[&str], answer: (Decision, bool)) -> (Config, Summary, usize) {
        let config = Config::parse(SRC).unwrap();
        let mut asked = 0;
        let plan = plan(&config, titles.iter().map(|t| item(t)).collect(), |_| {
            asked += 1;
            answer
        });
        let out = apply(SRC, &plan).unwrap();
        assert!(out.starts_with("# Mis comandos\n"), "{out}");
        assert!(
            out.contains("id = \"fix\"   # el mío") || answer.0 == Decision::Replace,
            "{out}"
        );
        (Config::parse(&out).unwrap(), plan.summary().clone(), asked)
    }

    fn titles(config: &Config) -> Vec<&str> {
        config.commands.iter().map(|c| c.title.as_str()).collect()
    }

    #[test]
    fn sin_conflictos_se_anaden_con_un_id_nuevo_y_sus_campos() {
        let (c, s, asked) = import(&["Traducir al inglés"], (Decision::Skip, false));
        assert_eq!(asked, 0);
        assert_eq!(titles(&c), ["Corregir", "Eco", "Traducir al inglés"]);
        let new = c.command("traducir-al-ingles").unwrap();
        assert_eq!(new.registry_model().id, "claude-opus-5-5");
        assert_eq!(new.output, Output::Copy);
        assert_eq!(new.prompt.get_ref(), "Traducir al inglés: {selection}");
        assert_eq!((s.imported, s.replaced, s.skipped), (1, 0, 0));
    }

    #[test]
    fn reemplazar_conserva_el_id_y_la_posicion() {
        for all in [false, true] {
            let (c, s, asked) = import(&["Eco", "Corregir"], (Decision::Replace, all));
            assert_eq!(asked, if all { 1 } else { 2 });
            assert_eq!(titles(&c), ["Corregir", "Eco"]);
            assert_eq!(
                c.command("eco").unwrap().prompt.get_ref(),
                "Eco: {selection}"
            );
            assert_eq!(c.command("fix").unwrap().output, Output::Copy);
            assert_eq!((s.imported, s.replaced, s.skipped), (0, 2, 0));
        }
    }

    #[test]
    fn conservar_ambos_anade_el_sufijo_2_y_si_existe_el_siguiente() {
        for all in [false, true] {
            let (c, s, asked) = import(&["Eco", "Eco"], (Decision::KeepBoth, all));
            assert_eq!(asked, if all { 1 } else { 2 });
            assert_eq!(titles(&c), ["Corregir", "Eco", "Eco (2)", "Eco (3)"]);
            assert!(c.command("eco-2").is_some() && c.command("eco-3").is_some());
            assert_eq!(c.command("eco").unwrap().prompt.get_ref(), "{clipboard}");
            assert_eq!((s.imported, s.replaced, s.skipped), (2, 0, 0));
        }
    }

    #[test]
    fn omitir_no_toca_el_existente_y_aplicar_a_todos_no_vuelve_a_preguntar() {
        for all in [false, true] {
            let (c, s, asked) = import(&["Eco", "Nuevo", "Corregir"], (Decision::Skip, all));
            assert_eq!(asked, if all { 1 } else { 2 });
            assert_eq!(titles(&c), ["Corregir", "Eco", "Nuevo"]);
            assert_eq!(c.command("eco").unwrap().prompt.get_ref(), "{clipboard}");
            assert_eq!((s.imported, s.replaced, s.skipped), (1, 0, 2));
        }
    }

    #[test]
    fn el_resumen_cuenta_los_que_pasan_al_predeterminado_y_los_avisos() {
        let config = Config::parse(SRC).unwrap();
        let items = parse(IMPROVE_WRITING, &cfg()).unwrap();
        let p = plan(&config, items, |_| unreachable!());
        let c = Config::parse(&apply(SRC, &p).unwrap()).unwrap();
        let new = c.command("improve-writing").unwrap();
        assert_eq!(new.model, None, "sin `model`: sigue al predeterminado");
        assert_eq!(new.registry_model().id, "claude-sonnet-5-5");
        assert_eq!(new.output, Output::Paste);
        let s = p.summary();
        assert_eq!((s.imported, s.defaulted), (1, 1));
        assert_eq!(
            s.warnings,
            [(
                "Improve Writing".to_string(),
                Warning::DefaultModel("google-gemini-3.8-flash".into())
            )]
        );
        assert_eq!(
            s.text(),
            "Importados: 1. Reemplazados: 0. Omitidos: 0. Pasados al modelo predeterminado: 1.\n\
             «Improve Writing»: `google-gemini-3.8-flash` no está en Zapdos; usa el modelo predeterminado."
        );
        assert_eq!(
            s.counts(),
            "importados=1 reemplazados=0 omitidos=0 predeterminado=1 avisos=1"
        );
    }

    const FULL: &str = r#"default_model = "claude-sonnet-5-5"

[[command]]
id = "fix"
title = "Corregir"
model = "claude-opus-5-5"
effort = "high"
output = "copy"
hotkey = "Ctrl+Alt+F"
prompt = 'Corrige en {argument name="Idioma" default="español"}: {selection}'

[[command]]
id = "eco"
title = "Eco"
prompt = "{clipboard}"
"#;

    #[test]
    fn exportar_e_importar_da_los_mismos_comandos() {
        let config = Config::parse(FULL).unwrap();
        let (name, json) = export(&config, None).unwrap();
        assert_eq!(name, "zapdos-commands.json");
        let back = parse(&json, &cfg()).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(
            back[0],
            Imported {
                title: "Corregir".into(),
                prompt: r#"Corrige en {argument name="Idioma" default="español"}: {selection}"#
                    .into(),
                model: Some("claude-opus-5-5"),
                effort: Some("high".into()),
                output: Output::Copy,
                hotkey: Some("Ctrl+Alt+F".into()),
                warnings: vec![],
            }
        );
        // Sin modelo propio sigue sin él: al importar, el predeterminado de quien importa.
        assert_eq!((back[1].model, back[1].output), (None, Output::Paste));
        assert_eq!((&back[1].effort, &back[1].hotkey), (&None, &None));
    }

    #[test]
    fn exportar_uno_lo_nombra_y_sin_extras_de_zapdos_se_importa_como_de_raycast() {
        let config = Config::parse(FULL).unwrap();
        let (name, json) = export(&config, Some("fix")).unwrap();
        assert_eq!(name, "Corregir.json");
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let o = &value[0];
        assert_eq!(value.as_array().unwrap().len(), 1);
        assert_eq!(o["model"], "anthropic-claude-opus-5-5");
        assert_eq!(o["outputBehavior"], "open-in-raycast");
        assert_eq!(o["creativity"], "none");
        // Lo que Raycast lee: sin `output`, `effort` ni `hotkey`.
        for key in ["output", "effort", "hotkey"] {
            value[0].as_object_mut().unwrap().remove(key);
        }
        let c = &parse(&value.to_string(), &cfg()).unwrap()[0];
        assert_eq!(
            (c.model, c.output),
            (Some("claude-opus-5-5"), Output::Paste)
        );
        assert!(c.warnings.is_empty());
        let (_, eco) = export(&config, Some("eco")).unwrap();
        let eco: serde_json::Value = serde_json::from_str(&eco).unwrap();
        assert_eq!(eco[0]["outputBehavior"], "replace-selection");
        assert!(eco[0].get("model").is_none());
        assert_eq!(
            export(&config, Some("nada")).unwrap_err(),
            "No existe el comando `nada`"
        );
    }

    const WITH_HOTKEYS: &str = r#"[launcher]
hotkey = "Alt+Space"

[[command]]
id = "eco"
title = "Eco"
hotkey = "Ctrl+Alt+E"
prompt = "{clipboard}"
"#;

    /// Importa `items` (nombre, atajo) sobre `WITH_HOTKEYS` respondiendo `answer`: devuelve
    /// cada comando con su atajo y el resumen.
    fn import_hotkeys(
        items: &[(&str, &str)],
        answer: Decision,
    ) -> (Vec<(String, Option<String>)>, Summary) {
        let config = Config::parse(WITH_HOTKEYS).unwrap();
        let items = (items.iter())
            .map(|(t, h)| Imported {
                hotkey: Some(h.to_string()),
                ..item(t)
            })
            .collect();
        let p = plan(&config, items, |_| (answer, true));
        let out = Config::parse(&apply(WITH_HOTKEYS, &p).unwrap()).unwrap();
        let commands = (out.commands.iter())
            .map(|c| (c.title.clone(), c.hotkey.clone()))
            .collect();
        (commands, p.summary().clone())
    }

    fn with(title: &str, hotkey: Option<&str>) -> (String, Option<String>) {
        (title.into(), hotkey.map(String::from))
    }

    #[test]
    fn conservar_ambos_importa_la_copia_sin_atajo_como_duplicar() {
        let (commands, s) = import_hotkeys(&[("Eco", "Ctrl+Alt+F")], Decision::KeepBoth);
        assert_eq!(
            commands,
            [with("Eco", Some("Ctrl+Alt+E")), with("Eco (2)", None)]
        );
        assert!(s.warnings.is_empty());
    }

    #[test]
    fn un_atajo_importado_que_ya_se_usa_se_descarta_con_aviso() {
        let items = [
            ("A", "Control+Option+KeyE"),
            ("B", "Alt+Space"),
            ("C", "Ctrl+Alt+C"),
            ("D", "Ctrl+Alt+C"),
        ];
        let (commands, s) = import_hotkeys(&items, Decision::Skip);
        assert_eq!(
            commands,
            [
                with("Eco", Some("Ctrl+Alt+E")),
                with("A", None),
                with("B", None),
                with("C", Some("Ctrl+Alt+C")),
                with("D", None),
            ]
        );
        assert_eq!(s.imported, 4);
        assert_eq!(
            s.text(),
            "Importados: 4. Reemplazados: 0. Omitidos: 0. Pasados al modelo predeterminado: 0.\n\
             «A»: `Control+Option+KeyE` ya lo usa «Eco»; se importa sin atajo.\n\
             «B»: `Alt+Space` ya lo usa «Launcher»; se importa sin atajo.\n\
             «D»: `Ctrl+Alt+C` ya lo usa «C»; se importa sin atajo."
        );
        // Reemplazar libera el atajo del reemplazado.
        let (commands, s) = import_hotkeys(&[("Eco", "Ctrl+Alt+E")], Decision::Replace);
        assert_eq!(commands, [with("Eco", Some("Ctrl+Alt+E"))]);
        assert!(s.warnings.is_empty());
    }

    #[test]
    fn el_esfuerzo_sin_model_se_valida_con_el_predeterminado_del_toml() {
        let json = r#"[{"title": "A", "prompt": "a", "effort": "max"}]"#;
        let err = parse(json, &Config::parse(SRC).unwrap()).unwrap_err();
        assert!(err.starts_with("«A»: Claude Sonnet 5.5 no admite"), "{err}");
    }

    #[test]
    fn un_output_de_zapdos_desconocido_rechaza_la_importacion() {
        let json = r#"[{"title": "A", "prompt": "a", "output": "tirar"}]"#;
        assert!(parse(json, &cfg()).unwrap_err().contains("`tirar`"));
    }

    #[test]
    fn la_importacion_es_atomica_un_error_no_cambia_el_toml() {
        let path = std::env::temp_dir().join(format!("zapdos-import-{}.toml", std::process::id()));
        std::fs::write(&path, SRC).unwrap();
        let live = super::super::ConfigHandle::new(path.clone());
        live.reload().unwrap();
        let bad = r#"[{"title": "A", "prompt": "a"}, {"title": "B"}]"#;
        let r = live.edit(|src| {
            let config = Config::parse(src).unwrap();
            let p = plan(&config, parse(bad, &config)?, |_| unreachable!());
            apply(src, &p)
        });
        assert_eq!(r.unwrap_err(), "El comando 2 no tiene `prompt`");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SRC);
        std::fs::remove_file(&path).unwrap();
    }
}
