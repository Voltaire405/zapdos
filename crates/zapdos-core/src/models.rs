//! El Registro de modelos: el más reciente de cada Línea de modelos según el catálogo del
//! Proveedor o, hasta tenerlo, según el que trae la app. El usuario no lo amplía.

use crate::json_file::{read_or_default, write_atomic};
use crate::llm::{Timeouts, fetch_models};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;
use std::sync::{LazyLock, RwLock};
use toml::value::Datetime;

#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// Id de la API.
    pub id: &'static str,
    pub name: &'static str,
    /// También es la cuenta de su key en el llavero.
    pub provider: &'static str,
    /// Esfuerzos de razonamiento que admite (`output_config.effort`).
    pub efforts: &'static [&'static str],
    /// `None`: el Proveedor no lo asigna a ninguna, y no se ofrece.
    pub line: Option<&'static str>,
    /// Es el que ofrece su línea.
    pub available: bool,
}

impl Model {
    /// El nivel que se usa de verdad con `chosen`, uno de `EFFORTS`: el admitido más cercano y,
    /// entre dos iguales, el menor. `None`: este modelo no admite ninguno.
    pub fn effort(&self, chosen: &str) -> Option<&'static str> {
        let rank = |level: &str| EFFORTS.iter().position(|e| *e == level).unwrap_or_default();
        (self.efforts.iter().copied()).min_by_key(|e| rank(e).abs_diff(rank(chosen)))
    }

    pub fn unavailable_message(&self) -> String {
        format!("{} ya no está disponible: elige otro modelo", self.name)
    }
}

/// Los únicos que ofrece Zapdos, aunque el Proveedor declare más, de menor a mayor.
pub const EFFORTS: &[&str] = &["low", "medium", "high"];

pub const DEFAULT_EFFORT: &str = "medium";

const PROVIDER: &str = "anthropic";

pub const DEFAULT_MODEL: &str = "claude-haiku-5-5";

/// Id, nombre y línea; el primero de cada línea es el que se ofrece sin catálogo. Los demás
/// solo dicen la línea de un id antiguo.
const EMBEDDED: [(&str, &str, &str); 5] = [
    ("claude-opus-5-6", "Claude Opus 5.6", "opus"),
    ("claude-sonnet-5-6", "Claude Sonnet 5.6", "sonnet"),
    ("claude-haiku-5-5", "Claude Haiku 5.5", "haiku"),
    ("claude-opus-5-5", "Claude Opus 5.5", "opus"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5", "sonnet"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Lifecycle {
    Active,
    Deprecated,
    Retired,
    /// Una etapa que esta versión no conoce: no se ofrece.
    #[serde(other)]
    Unknown,
}

/// Fecha RFC 3339. ponytail: ordena por fecha y hora sin normalizar el desfase; el Proveedor
/// siempre usa `Z`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
struct Released(Datetime);

impl TryFrom<String> for Released {
    type Error = toml::value::DatetimeParseError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse().map(Released)
    }
}

impl From<Released> for String {
    fn from(r: Released) -> String {
        r.0.to_string()
    }
}

/// Lo que Zapdos usa del `ModelInfo` de `GET /v1/models`; `models.json` tiene la misma forma.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    id: String,
    display_name: String,
    line: Option<String>,
    lifecycle: Lifecycle,
    created_at: Released,
    capabilities: Option<Capabilities>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Capabilities {
    effort: Option<EffortLevels>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct EffortLevels {
    low: Option<Support>,
    medium: Option<Support>,
    high: Option<Support>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Support {
    supported: bool,
}

impl Info {
    fn efforts(&self) -> Vec<&'static str> {
        let Some(e) = self.capabilities.as_ref().and_then(|c| c.effort.as_ref()) else {
            return vec![];
        };
        (EFFORTS.iter().zip([&e.low, &e.medium, &e.high]))
            .filter(|(_, s)| s.as_ref().is_some_and(|s| s.supported))
            .map(|(name, _)| *name)
            .collect()
    }
}

/// El que ofrece `line`: el más reciente activo o, sin ninguno, el más reciente en desuso. A
/// igual fecha, el primero de la lista.
fn newest<'a>(catalog: &'a [Info], line: &str) -> Option<&'a Info> {
    [Lifecycle::Active, Lifecycle::Deprecated]
        .iter()
        .find_map(|stage| {
            (catalog.iter().rev())
                .filter(|m| m.line.as_deref() == Some(line) && m.lifecycle == *stage)
                .max_by_key(|m| &m.created_at)
        })
}

/// Una entrada ilegible no descarta las demás. Un catálogo que no ofrece nada es un error.
pub fn parse_catalog(json: &str) -> Result<Vec<Info>, String> {
    let body: serde_json::Value =
        serde_json::from_str(json).map_err(|_| "catálogo de modelos ilegible")?;
    let catalog: Vec<Info> = (body["data"].as_array())
        .ok_or("catálogo de modelos ilegible")?
        .iter()
        .filter_map(|m| Info::deserialize(m).ok())
        .collect();
    match offers_any(&catalog) {
        true => Ok(catalog),
        false => Err("catálogo de modelos vacío".into()),
    }
}

fn offers_any(catalog: &[Info]) -> bool {
    (catalog.iter()).any(|m| {
        m.line
            .as_deref()
            .is_some_and(|l| newest(catalog, l).is_some())
    })
}

pub struct Registry {
    /// Vacío: aún no hay catálogo del Proveedor.
    catalog: &'static [Info],
    /// El catálogo y, detrás, los de la app que no trae.
    models: Vec<Model>,
}

impl Registry {
    /// Vive hasta cerrar la app: así `Model` se comparte como `&'static`. El catálogo cambia
    /// unas pocas veces al año y solo se crea otro si cambió.
    fn new(catalog: Vec<Info>) -> &'static Registry {
        let catalog: &'static [Info] = Box::leak(catalog.into_boxed_slice());
        let mut models: Vec<Model> = (catalog.iter())
            .map(|m| Model {
                id: &m.id,
                name: &m.display_name,
                provider: PROVIDER,
                efforts: Box::leak(m.efforts().into_boxed_slice()),
                line: m.line.as_deref(),
                available: (m.line.as_deref())
                    .and_then(|l| newest(catalog, l))
                    .is_some_and(|n| n.id == m.id),
            })
            .collect();
        for (id, name, line) in EMBEDDED {
            if models.iter().any(|m| m.id == id) {
                continue;
            }
            let first = !models.iter().any(|m| m.line == Some(line));
            models.push(Model {
                id,
                name,
                provider: PROVIDER,
                efforts: EFFORTS,
                line: Some(line),
                available: catalog.is_empty() && first,
            });
        }
        Box::leak(Box::new(Registry { catalog, models }))
    }

    /// El que trae la app.
    pub fn embedded() -> &'static Registry {
        static EMBEDDED: LazyLock<&Registry> = LazyLock::new(|| Registry::new(vec![]));
        *EMBEDDED
    }

    /// `None` si el catálogo no cambió. Los que `catalog` ya no trae (otra key, otra
    /// organización) quedan como retirados: un Comando que los use no invalida la configuración.
    fn updated(&self, mut catalog: Vec<Info>) -> Option<&'static Registry> {
        for old in self.catalog {
            if !catalog.iter().any(|m| m.id == old.id) {
                catalog.push(Info {
                    lifecycle: Lifecycle::Retired,
                    ..old.clone()
                });
            }
        }
        (catalog != self.catalog).then(|| Registry::new(catalog))
    }

    pub fn offered(&'static self) -> impl Iterator<Item = &'static Model> {
        self.models.iter().filter(|m| m.available)
    }

    /// El que se usa de verdad con `id`: el que ofrece su línea. Si no ofrece ninguno, el propio
    /// `id`, no disponible. `None`: el Proveedor nunca lo publicó.
    pub fn find(&'static self, id: &str) -> Option<&'static Model> {
        let known = self.models.iter().find(|m| m.id == id)?;
        self.offered()
            .find(|m| m.line == known.line)
            .or(Some(known))
    }

    pub fn default_model(&'static self) -> &'static Model {
        self.find(DEFAULT_MODEL)
            .expect("la app trae el predeterminado")
    }

    /// Los de un selector: `selected` figura aunque ya no se ofrezca.
    pub fn choices(&'static self, selected: Option<&'static Model>) -> Vec<&'static Model> {
        let mut models: Vec<_> = self.offered().collect();
        models.extend(selected.filter(|s| !models.iter().any(|m| m.id == s.id)));
        models
    }

    /// Pregunta al Proveedor y, si el catálogo cambió, lo guarda en `path` y devuelve el Registro
    /// nuevo. Con `Err` sigue valiendo este.
    pub fn refresh(
        &self,
        base_url: &str,
        key: &str,
        timeouts: Timeouts,
        path: &Path,
    ) -> Result<Option<&'static Registry>, String> {
        let new = self.updated(fetch_models(base_url, key, timeouts)?);
        // Sin poder guardarlo vale igual hasta cerrar la app.
        if let Some(Err(e)) = new.map(|r| r.save(path)) {
            eprintln!("zapdos: registro de modelos sin guardar: {e}");
        }
        Ok(new)
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(self.catalog).map_err(io::Error::other)?;
        write_atomic(path, &json)
    }

    /// Sin un catálogo guardado que ofrezca algo, el que trae la app.
    pub fn load(path: &Path) -> &'static Registry {
        let catalog: Vec<Info> = read_or_default(path);
        match offers_any(&catalog) {
            true => Registry::new(catalog),
            false => Registry::embedded(),
        }
    }
}

static CURRENT: LazyLock<RwLock<&Registry>> = LazyLock::new(|| RwLock::new(Registry::embedded()));

pub fn current() -> &'static Registry {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

/// Los tests no la llaman: corren en paralelo y usan su propio `Registry`.
pub fn install(registry: &'static Registry) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = registry;
}

pub fn find(id: &str) -> Option<&'static Model> {
    current().find(id)
}

/// Raycast nombra los modelos de Claude (`AI.Model` en `@raycast/api`) con este prefijo sobre
/// el id de la API: `anthropic-claude-opus-5-6`.
const RAYCAST_PREFIX: &str = "anthropic-";

/// También acepta un id del registro: así lo trae un JSON exportado por Zapdos.
pub fn from_raycast(id: &str) -> Option<&'static Model> {
    find(id.strip_prefix(RAYCAST_PREFIX).unwrap_or(id)).filter(|m| m.available)
}

pub fn to_raycast(id: &str) -> String {
    format!("{RAYCAST_PREFIX}{id}")
}

/// El manual de Raycast solo documenta `open-in-raycast` y `replace-selection`, que pegan.
pub fn raycast_copies(output_behavior: &str) -> bool {
    output_behavior.contains("copy")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Con los tres esfuerzos.
    pub(crate) fn entry(id: &str, line: &str, lifecycle: &str, date: &str) -> Value {
        let yes = json!({"supported": true});
        json!({
            "type": "model", "id": id, "display_name": format!("Nombre de {id}"),
            "line": line, "lifecycle": lifecycle, "created_at": format!("{date}T00:00:00Z"),
            "capabilities": {"effort": {"low": yes, "medium": yes, "high": yes, "max": yes}},
        })
    }

    pub(crate) fn registry(entries: Vec<Value>) -> &'static Registry {
        Registry::new(catalog(entries))
    }

    fn catalog(entries: Vec<Value>) -> Vec<Info> {
        parse_catalog(&json!({"data": entries}).to_string()).unwrap()
    }

    fn offered(r: &'static Registry) -> Vec<&'static str> {
        r.offered().map(|m| m.id).collect()
    }

    #[test]
    fn sin_catalogo_se_ofrecen_los_que_trae_la_app_y_un_id_antiguo_avanza() {
        let r = Registry::embedded();
        assert_eq!(
            offered(r),
            ["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"]
        );
        for m in r.offered() {
            assert_eq!(
                (m.provider, m.efforts),
                ("anthropic", &["low", "medium", "high"][..])
            );
        }
        assert_eq!(r.default_model().name, "Claude Haiku 5.5");
        assert_eq!(r.find("claude-opus-5-5").unwrap().id, "claude-opus-5-6");
        assert_eq!(r.find("gpt-4o-mini"), None);
    }

    #[test]
    fn de_cada_linea_se_ofrece_solo_el_activo_mas_reciente() {
        let r = registry(vec![
            entry("opus-7", "opus", "active", "2027-01-02"),
            entry("opus-7-bis", "opus", "active", "2027-01-02"),
            entry("nuevo-1", "linea-nueva", "active", "2026-01-01"),
            entry("opus-8", "opus", "deprecated", "2027-06-01"),
            entry("opus-6", "opus", "active", "2026-01-02"),
        ]);
        // A igual fecha, el primero. Los que trae la app no se ofrecen con un catálogo.
        assert_eq!(offered(r), ["opus-7", "nuevo-1"]);
        for old in ["opus-6", "opus-8", "claude-opus-5-5"] {
            assert_eq!(r.find(old).unwrap().id, "opus-7", "{old}");
        }
        assert_eq!(r.find("claude-opus-99"), None);
    }

    #[test]
    fn una_linea_sin_activos_ofrece_el_mas_reciente_en_desuso() {
        let r = registry(vec![
            entry("a", "opus", "deprecated", "2026-01-01"),
            entry("b", "opus", "deprecated", "2026-02-01"),
            entry("c", "opus", "retired", "2026-03-01"),
        ]);
        assert_eq!(offered(r), ["b"]);
        assert_eq!(r.find("c").unwrap().id, "b");
    }

    #[test]
    fn un_modelo_sin_sucesor_se_conoce_pero_no_esta_disponible() {
        let mut no_line = entry("suelto", "x", "active", "2026-01-01");
        no_line["line"] = Value::Null;
        let r = registry(vec![
            entry("opus-7", "opus", "active", "2026-01-01"),
            entry("viejo", "fable", "retired", "2026-01-01"),
            entry("raro", "otra", "congelado", "2026-01-01"),
            no_line,
        ]);
        assert_eq!(offered(r), ["opus-7"]);
        // `claude-haiku-5-5` solo lo conoce la app: el catálogo no ofrece su línea.
        for id in ["viejo", "raro", "suelto", "claude-haiku-5-5"] {
            let m = r.find(id).unwrap();
            assert_eq!((m.id, m.available), (id, false));
        }
        let old = r.find("viejo").unwrap();
        assert_eq!(
            old.unavailable_message(),
            "Nombre de viejo ya no está disponible: elige otro modelo"
        );
        // Un selector lo muestra solo si es el elegido.
        let ids = |s| r.choices(s).iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids(Some(old)), ["opus-7", "viejo"]);
        assert_eq!(ids(r.find("opus-7")), ["opus-7"]);
    }

    #[test]
    fn cada_modelo_ofrece_los_esfuerzos_que_declara_y_los_campos_nulos_no_molestan() {
        let mut partial = entry("parcial", "a", "active", "2026-01-01");
        partial["capabilities"]["effort"] = json!({
            "supported": true, "low": {"supported": true}, "medium": {"supported": false},
            "high": null, "xhigh": {"supported": true}, "max": {"supported": true},
        });
        partial["campo_nuevo"] = json!({"x": [1]});
        let mut none = entry("sin", "b", "active", "2026-01-01");
        none["capabilities"] = Value::Null;
        let r = registry(vec![partial, none]);
        assert_eq!(r.find("parcial").unwrap().efforts, ["low"]);
        assert!(r.find("sin").unwrap().efforts.is_empty());
    }

    #[test]
    fn un_esfuerzo_no_admitido_pasa_al_mas_cercano_y_entre_dos_iguales_al_menor() {
        for (admits, low, medium, high) in [
            (&["low", "medium", "high"][..], "low", "medium", "high"),
            (&["low", "high"], "low", "low", "high"),
            (&["medium", "high"], "medium", "medium", "high"),
            (&["low", "medium"], "low", "medium", "medium"),
            (&["high"], "high", "high", "high"),
        ] {
            let mut m = entry("m", "opus", "active", "2026-01-01");
            for level in EFFORTS {
                m["capabilities"]["effort"][level]["supported"] = admits.contains(level).into();
            }
            let m = registry(vec![m]).find("m").unwrap();
            let used = ["low", "medium", "high"].map(|e| m.effort(e).unwrap());
            assert_eq!(used, [low, medium, high], "{admits:?}");
        }
        let mut none = entry("sin", "opus", "active", "2026-01-01");
        none["capabilities"] = Value::Null;
        let none = registry(vec![none]).find("sin").unwrap();
        assert_eq!(none.effort("medium"), None);
    }

    #[test]
    fn una_entrada_ilegible_no_descarta_las_demas_y_un_catalogo_que_no_ofrece_nada_es_error() {
        let good = entry("ok", "opus", "active", "2026-01-01");
        let bad_date = entry("mala", "opus", "active", "ayer");
        let r = registry(vec![json!({"id": 3}), json!("x"), bad_date, good]);
        assert_eq!(offered(r), ["ok"]);
        assert_eq!(r.find("mala"), None);
        let retired = json!({"data": [entry("r", "opus", "retired", "2026-01-01")]}).to_string();
        for bad in ["<html>", "{}", r#"{"data": []}"#, &retired] {
            assert!(parse_catalog(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn otro_catalogo_solo_crea_un_registro_si_cambia_y_recuerda_los_que_desaparecen() {
        let opus = || entry("opus-7", "opus", "active", "2026-01-01");
        let fable = entry("fable-7", "fable", "active", "2026-01-01");
        let r = registry(vec![opus(), fable.clone()]);
        assert!(r.updated(catalog(vec![opus(), fable])).is_none());
        let less = r.updated(catalog(vec![opus()])).unwrap();
        assert_eq!(offered(less), ["opus-7"]);
        assert!(!less.find("fable-7").unwrap().available);
        assert!(less.updated(catalog(vec![opus()])).is_none());
    }

    #[test]
    fn un_fallo_mantiene_el_ultimo_catalogo_tambien_tras_reiniciar() {
        let path = std::env::temp_dir().join(format!("zapdos-refresh-{}.json", std::process::id()));
        let body = json!({"data": [entry("opus-7", "opus", "active", "2027-01-01")]}).to_string();
        let ask = |r: &Registry, status, body: &str| {
            let body: &'static str = body.to_string().leak();
            let (url, _server) = crate::llm::fake_server::serve_once(status, body);
            r.refresh(&url, "k", Timeouts::default(), &path)
        };
        let first = ask(Registry::embedded(), "200 OK", &body).unwrap().unwrap();
        assert_eq!(offered(first), ["opus-7"]);
        assert!(
            ask(first, "200 OK", &body).unwrap().is_none(),
            "sin cambios"
        );
        assert!(ask(first, "500 Internal Server Error", &body).is_err());
        assert!(ask(first, "200 OK", r#"{"data": []}"#).is_err());
        assert_eq!(offered(Registry::load(&path)), ["opus-7"]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn el_catalogo_guardado_se_recupera_igual_y_sin_archivo_o_ilegible_vale_el_de_la_app() {
        let dir = std::env::temp_dir().join(format!("zapdos-models-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.json");
        assert_eq!(
            offered(Registry::load(&path)),
            offered(Registry::embedded())
        );
        let r = registry(vec![
            entry("opus-7", "opus", "active", "2026-01-01"),
            entry("raro", "otra", "congelado", "2026-01-01"),
        ]);
        r.save(&path).unwrap();
        let back = Registry::load(&path);
        assert_eq!(back.models, r.models);
        assert!(back.updated(r.catalog.to_vec()).is_none());
        std::fs::write(&path, "{").unwrap();
        assert_eq!(
            offered(Registry::load(&path)),
            offered(Registry::embedded())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn los_ids_de_raycast_de_claude_se_traducen_al_registro_y_el_resto_no() {
        let id = |r: &str| from_raycast(r).map(|m| m.id);
        assert_eq!(id("anthropic-claude-opus-5-6"), Some("claude-opus-5-6"));
        assert_eq!(id("anthropic-claude-sonnet-5-5"), Some("claude-sonnet-5-6"));
        assert_eq!(id("claude-haiku-5-5"), Some("claude-haiku-5-5"));
        assert_eq!(id("anthropic-claude-sonnet-99"), None);
        assert_eq!(id("google-gemini-3.8-flash"), None);
        assert_eq!(to_raycast("claude-opus-5-6"), "anthropic-claude-opus-5-6");
    }
}
