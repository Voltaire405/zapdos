use crate::models;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub mod anthropic;

pub const NO_KEY: &str = "Configura tu key de Anthropic";

/// Siempre Anthropic: sirve todos los modelos del registro.
pub fn connect(
    base_url: &str,
    key: Option<String>,
    timeouts: Timeouts,
) -> Result<Box<dyn LlmProvider + Send + Sync>, String> {
    let key = key.ok_or(NO_KEY)?;
    Ok(Box::new(anthropic::Anthropic::new(base_url, key, timeouts)))
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyCheck {
    Valid,
    /// 401: no se guarda.
    Invalid,
    /// Sin red u otro error: se guarda igual. Lleva el motivo corto de `send`, nunca el cuerpo.
    Unchecked(String),
}

impl KeyCheck {
    pub fn message(&self) -> String {
        match self {
            KeyCheck::Valid => "Key válida".into(),
            KeyCheck::Invalid => "Key inválida (401)".into(),
            KeyCheck::Unchecked(why) => format!("No se pudo comprobar ({why})"),
        }
    }
}

/// Listar los modelos no gasta tokens. `query`, con su `?`.
fn get_models(
    base_url: &str,
    query: &str,
    key: &str,
    timeouts: Timeouts,
) -> Result<reqwest::blocking::Response, String> {
    let url = format!("{}/models{query}", base_url.trim_end_matches('/'));
    send(
        http_client(timeouts)
            .get(url)
            .header("x-api-key", key)
            .header("anthropic-version", anthropic::VERSION),
    )
}

/// Con los retirados, para saber la línea de sus ids.
const CATALOG: &str = "?limit=1000&lifecycle[]=active&lifecycle[]=deprecated&lifecycle[]=retired";

/// El catálogo de modelos del Proveedor.
pub fn fetch_models(
    base_url: &str,
    key: &str,
    timeouts: Timeouts,
) -> Result<Vec<models::Info>, String> {
    let body = get_models(base_url, CATALOG, key, timeouts)?.text();
    models::parse_catalog(&body.map_err(|_| "respuesta interrumpida")?)
}

pub fn check_key(base_url: &str, key: &str, timeouts: Timeouts) -> KeyCheck {
    match get_models(base_url, "", key, timeouts) {
        Ok(_) => KeyCheck::Valid,
        Err(e) if e.starts_with("key inválida") => KeyCheck::Invalid,
        Err(e) if e == "sin conexión" => KeyCheck::Unchecked("sin red".into()),
        Err(e) => KeyCheck::Unchecked(e),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

impl Message {
    pub fn user(content: impl Into<String>) -> Self {
        Message {
            role: Role::User,
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Message {
            role: Role::Assistant,
            content: content.into(),
        }
    }
}

pub fn wire_messages(request: &ChatRequest) -> Vec<Value> {
    (request.history.iter())
        .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
        .chain([json!({"role": "user", "content": request.prompt})])
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct ChatRequest<'a> {
    pub model: &'a str,
    pub history: &'a [Message],
    pub prompt: &'a str,
    /// `None`: el modelo usa el suyo.
    pub effort: Option<&'a str>,
    /// Adjunta al primer mensaje del usuario, el del historial o, sin él, `prompt`.
    pub image: Option<&'a Image>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub media_type: &'static str,
    pub data: Vec<u8>,
}

/// El máximo que admiten todos los modelos del registro: más grande, la API la reduce igual tras
/// recibirla entera. Un modelo con otro límite pediría moverlo a su entrada del registro.
const MAX_EDGE: f64 = 2576.0;
const MAX_PIXELS: f64 = 3_750_000.0;
const JPEG_QUALITY: u8 = 85;

impl Image {
    /// Si no se decodifica, va tal cual: que la API diga qué le pasa.
    pub fn optimized(png: Vec<u8>) -> Image {
        use image::{GenericImageView, imageops::FilterType};
        let original = Image {
            media_type: "image/png",
            data: png,
        };
        let Ok(decoded) = image::load_from_memory(&original.data) else {
            return original;
        };
        let (w, h) = decoded.dimensions();
        let (wf, hf) = (f64::from(w), f64::from(h));
        let scale = (MAX_EDGE / wf.max(hf))
            .min((MAX_PIXELS / (wf * hf)).sqrt())
            .min(1.0);
        let resized = scale < 1.0;
        let decoded = match resized {
            true => decoded.resize(
                ((wf * scale) as u32).max(1),
                ((hf * scale) as u32).max(1),
                FilterType::CatmullRom,
            ),
            false => decoded,
        };
        let mut jpeg = Vec::new();
        let encoded = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY)
            .encode_image(&on_white(&decoded));
        if encoded.is_err() || (!resized && original.data.len() <= jpeg.len()) {
            return original;
        }
        Image {
            media_type: "image/jpeg",
            data: jpeg,
        }
    }
}

/// JPEG no tiene transparencia: sin esto, la sombra de una captura de ventana sale negra.
fn on_white(img: &image::DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over = |c: u8| ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8;
        image::Rgb([over(r), over(g), over(b)])
    })
}

pub trait LlmProvider {
    /// Corta con `CANCELLED` en cuanto `cancel` se activa. El error lo ve el usuario: un
    /// mensaje corto.
    fn stream(
        &self,
        request: &ChatRequest,
        cancel: &AtomicBool,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<String, String>;
}

pub const CANCELLED: &str = "cancelado";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    pub connect: Duration,
    /// Máximo sin recibir datos (espera de cabeceras o entre trozos del stream).
    pub idle: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Timeouts {
            connect: Duration::from_secs(10),
            idle: Duration::from_secs(60),
        }
    }
}

/// En reqwest blocking, `timeout` vale para la espera de la respuesta y para cada lectura del
/// cuerpo: es un timeout de inactividad, no total. Uno por proceso mientras no cambien los
/// timeouts: cada `Client` trae su hilo, su runtime y su pool, y uno nuevo por Invocación
/// repetiría DNS, TCP y TLS antes del primer token.
pub fn http_client(timeouts: Timeouts) -> reqwest::blocking::Client {
    static SHARED: Mutex<Option<(Timeouts, reqwest::blocking::Client)>> = Mutex::new(None);
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, client)) = shared.as_ref()
        && *t == timeouts
    {
        return client.clone();
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(timeouts.connect)
        .timeout(timeouts.idle)
        .build()
        .expect("cliente HTTP");
    *shared = Some((timeouts, client.clone()));
    client
}

pub fn send(
    http: reqwest::blocking::RequestBuilder,
) -> Result<reqwest::blocking::Response, String> {
    let response = http.send().map_err(|e| {
        if e.is_timeout() {
            "tiempo agotado".to_string()
        } else {
            "sin conexión".to_string()
        }
    })?;
    match response.status().as_u16() {
        200..=299 => Ok(response),
        // El cuerpo nunca se muestra ni se registra: el 401 de OpenAI repite parte de la key.
        status @ 401 => Err(format!("key inválida ({status})")),
        status @ 429 => Err(format!("rate limit ({status})")),
        status @ 500..=599 => Err(format!("proveedor caído ({status})")),
        // Petición inválida o modelo inexistente: el mensaje del proveedor dice la causa.
        status @ (400 | 404) => Err(
            match response.text().ok().and_then(|b| provider_message(&b)) {
                Some(detail) => format!("HTTP {status}: {detail}"),
                None => format!("HTTP {status}"),
            },
        ),
        status => Err(format!("HTTP {status}")),
    }
}

fn provider_message(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = value.get("error")?;
    let message = error
        .get("message")
        .and_then(|m| m.as_str())
        .or_else(|| error.as_str())?;
    let masked: Vec<String> = message
        .split(' ')
        .map(|word| {
            let core = word.trim_end_matches(['.', ',', ';', ':', ')']);
            if looks_like_key(core) {
                format!("***{}", &word[core.len()..])
            } else {
                word.to_string()
            }
        })
        .collect();
    Some(masked.join(" ").chars().take(200).collect())
}

/// Prefijos `sk-`/`sk_` (OpenAI, Anthropic, OpenRouter…) o un token largo de letras y dígitos.
fn looks_like_key(word: &str) -> bool {
    word.starts_with("sk-")
        || word.starts_with("sk_")
        || (word.len() >= 20
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_*".contains(c))
            && word.chars().any(|c| c.is_ascii_digit())
            && word.chars().any(|c| c.is_ascii_alphabetic()))
}

/// `event` recibe el `data:` de cada evento y devuelve `true` al terminar. Al cancelar, soltar
/// la respuesta cierra la conexión.
pub(crate) fn read_sse(
    reader: impl BufRead,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
    unterminated: &str,
    mut event: impl FnMut(&str, &mut dyn FnMut(&str)) -> Result<bool, String>,
) -> Result<String, String> {
    let mut text = String::new();
    for line in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        let line = line.map_err(|e| read_error(&e))?;
        // `lines()` quita `\n`; con CRLF queda el `\r`. Sin `data:`: comentarios `:`,
        // `event:`, `id:` y separadores.
        let Some(data) = line.trim_end_matches('\r').strip_prefix("data:") else {
            continue;
        };
        let mut emit = |delta: &str| {
            if !delta.is_empty() {
                on_delta(delta);
                text.push_str(delta);
            }
        };
        if event(data, &mut emit)? {
            return Ok(text);
        }
    }
    Err(unterminated.into())
}

pub(crate) fn parse_event(data: &str) -> Result<Value, String> {
    serde_json::from_str(data).map_err(|e| format!("respuesta inválida: {e}"))
}

/// Nunca `message`: puede llevar la key.
pub fn provider_error(error: &Value) -> String {
    let kind = error
        .get("type")
        .and_then(Value::as_str)
        .filter(|t| t.len() <= 40 && t.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
    match kind {
        Some(kind) => format!("error del proveedor: {kind}"),
        None => "error del proveedor".into(),
    }
}

fn read_error(e: &io::Error) -> String {
    let reqwest_timeout = e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<reqwest::Error>())
        .is_some_and(reqwest::Error::is_timeout);
    if reqwest_timeout || e.kind() == io::ErrorKind::TimedOut {
        "tiempo agotado".into()
    } else {
        // Sin detalle: el error de reqwest incluye la URL.
        "stream interrumpido".into()
    }
}

/// Sin uso hasta que el registro añada un modelo que lo necesite.
pub struct OpenAiCompat {
    pub base_url: String,
    pub api_key: Option<String>,
    client: reqwest::blocking::Client,
}

impl OpenAiCompat {
    pub fn new(base_url: &str, api_key: Option<String>, timeouts: Timeouts) -> Self {
        OpenAiCompat {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            client: http_client(timeouts),
        }
    }
}

impl LlmProvider for OpenAiCompat {
    fn stream(
        &self,
        request: &ChatRequest,
        cancel: &AtomicBool,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        // ponytail: sin el formato `image_url` de OpenAI; añadirlo cuando el registro lo use.
        if request.image.is_some() {
            return Err("este modelo no admite imágenes".into());
        }
        let messages = wire_messages(request);
        let body = json!({"model": request.model, "messages": messages, "stream": true});
        let mut http = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .header("Accept", "text/event-stream")
            .json(&body);
        if let Some(key) = &self.api_key {
            http = http.bearer_auth(key);
        }
        let response = send(http)?;
        // ponytail: la cancelación se nota en la siguiente línea del stream (como mucho, el idle);
        // abortarla al instante pide mover la lectura a otro hilo.
        parse_sse(io::BufReader::new(response), cancel, on_delta)
    }
}

pub fn parse_sse(
    reader: impl BufRead,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String, String> {
    read_sse(
        reader,
        cancel,
        on_delta,
        "el stream terminó sin [DONE]",
        |data, emit| {
            let data = data.strip_prefix(' ').unwrap_or(data);
            if data == "[DONE]" {
                return Ok(true);
            }
            let chunk = parse_event(data)?;
            if let Some(error) = chunk.get("error") {
                return Err(provider_error(error));
            }
            emit(
                chunk
                    .get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c| c.get("delta"))
                    .and_then(|d| d.get("content"))
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            Ok(false)
        },
    )
}

#[cfg(test)]
pub(crate) mod fake_server {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    pub struct Received {
        pub request_line: String,
        pub headers: Vec<String>,
        pub body: String,
    }

    pub fn serve_once(status: &'static str, body: &'static str) -> (String, JoinHandle<Received>) {
        serve_chunks(status, vec![(Duration::ZERO, body)])
    }

    pub fn serve_chunks(
        status: &'static str,
        chunks: Vec<(Duration, &'static str)>,
    ) -> (String, JoinHandle<Received>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}/v1/", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            let mut headers = Vec::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                headers.push(h.trim().to_lowercase());
            }
            let len = headers
                .iter()
                .find_map(|h| h.strip_prefix("content-length:"))
                .map_or(0, |n| n.trim().parse().unwrap());
            let mut body_in = vec![0; len];
            reader.read_exact(&mut body_in).unwrap();
            let mut stream = reader.into_inner();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            for (pause, chunk) in chunks {
                thread::sleep(pause);
                // El cliente puede haber cortado (cancelación o timeout): no es un fallo del servidor.
                if stream.write_all(chunk.as_bytes()).is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Received {
                request_line: request_line.trim().to_string(),
                headers,
                body: String::from_utf8(body_in).unwrap(),
            }
        });
        (base_url, handle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLLAMA: &str = include_str!("../fixtures/ollama.sse");
    const OPENAI: &str = include_str!("../fixtures/openai.sse");
    const ERROR: &str = include_str!("../fixtures/error.sse");

    fn parse(sse: &str) -> (Result<String, String>, Vec<String>) {
        let mut deltas = Vec::new();
        let r = parse_sse(sse.as_bytes(), &AtomicBool::new(false), &mut |d| {
            deltas.push(d.to_string())
        });
        (r, deltas)
    }

    #[test]
    fn stream_de_ollama_se_lee_delta_a_delta_hasta_done() {
        let (r, deltas) = parse(OLLAMA);
        assert_eq!(r.unwrap(), "Hola, ñandú");
        assert_eq!(deltas, ["Hola", ", ñandú"]);
    }

    #[test]
    fn stream_de_openai_tolera_crlf_comentarios_nulos_delta_vacio_y_chunk_de_uso() {
        let (r, deltas) = parse(OPENAI);
        assert_eq!(r.unwrap(), "Hola");
        assert_eq!(deltas, ["Hola"]);
    }

    #[test]
    fn evento_de_error_corta_el_stream_sin_mostrar_su_mensaje() {
        let (r, _) = parse(ERROR);
        assert_eq!(r.unwrap_err(), "error del proveedor: api_error");
    }

    #[test]
    fn stream_cortado_sin_done_es_error() {
        let (r, deltas) = parse(&OLLAMA.replace("data: [DONE]", ""));
        assert!(r.is_err());
        assert_eq!(deltas.len(), 2);
    }

    #[test]
    fn el_adapter_hace_post_a_chat_completions_con_stream_y_entrega_los_deltas() {
        let (base_url, server) = fake_server::serve_once("200 OK", OLLAMA);
        let llm = OpenAiCompat::new(&base_url, None, Timeouts::default());
        let mut deltas = Vec::new();
        let text = llm
            .stream(
                &ChatRequest {
                    model: "llama3.2",
                    prompt: "hola",
                    history: &[],
                    effort: None,
                    image: None,
                },
                &AtomicBool::new(false),
                &mut |d| deltas.push(d.to_string()),
            )
            .unwrap();
        assert_eq!(text, "Hola, ñandú");
        assert_eq!(deltas, ["Hola", ", ñandú"]);
        let got = server.join().unwrap();
        assert_eq!(got.request_line, "POST /v1/chat/completions HTTP/1.1");
        assert!(!got.headers.iter().any(|h| h.starts_with("authorization")));
        let body: Value = serde_json::from_str(&got.body).unwrap();
        assert_eq!(
            body,
            json!({
                "model": "llama3.2",
                "stream": true,
                "messages": [{"role": "user", "content": "hola"}],
            })
        );
    }

    #[test]
    fn respuesta_http_no_exitosa_es_error_con_el_estado() {
        let (base_url, server) = fake_server::serve_once("404 Not Found", "model not found");
        let llm = OpenAiCompat::new(&base_url, None, Timeouts::default());
        let request = hola();
        let err = llm
            .stream(&request, &AtomicBool::new(false), &mut |_| {})
            .unwrap_err();
        assert!(err.starts_with("HTTP 404"), "{err}");
        let body: Value = serde_json::from_str(&server.join().unwrap().body).unwrap();
        assert_eq!(
            body["messages"],
            json!([{"role": "user", "content": "hola"}])
        );
    }

    fn hola() -> ChatRequest<'static> {
        ChatRequest {
            model: "x",
            prompt: "hola",
            history: &[],
            effort: None,
            image: None,
        }
    }

    #[test]
    fn los_estados_http_se_traducen_a_mensajes_cortos() {
        for (status, message) in [
            ("401 Unauthorized", "key inválida (401)"),
            ("429 Too Many Requests", "rate limit (429)"),
            ("500 Internal Server Error", "proveedor caído (500)"),
            ("503 Service Unavailable", "proveedor caído (503)"),
        ] {
            let (base_url, _server) =
                fake_server::serve_once(status, "{\"error\": \"detalle largo\"}");
            let err = OpenAiCompat::new(&base_url, None, Timeouts::default())
                .stream(&hola(), &AtomicBool::new(false), &mut |_| {})
                .unwrap_err();
            assert_eq!(err, message, "{status}");
        }
    }

    /// Cuerpo de un 401 de OpenAI: repite parte de la key.
    const KEY_ECHO: &str = "{\"error\": {\"message\": \"Incorrect API key provided: sk-proj-FAKE********9xQz\", \"type\": \"invalid_request_error\"}}";

    #[test]
    fn un_401_nunca_muestra_el_cuerpo() {
        let (base_url, _server) = fake_server::serve_once("401 Unauthorized", KEY_ECHO);
        let err = OpenAiCompat::new(&base_url, None, Timeouts::default())
            .stream(&hola(), &AtomicBool::new(false), &mut |_| {})
            .unwrap_err();
        assert_eq!(err, "key inválida (401)");
    }

    #[test]
    fn un_400_o_404_muestra_el_mensaje_del_proveedor_con_las_keys_enmascaradas() {
        let deprecated = "{\"type\":\"error\",\"error\":{\"type\":\"invalid_request_error\",\"message\":\"`temperature` is deprecated for this model.\"}}";
        for (status, body, message) in [
            (
                "400 Bad Request",
                deprecated,
                "HTTP 400: `temperature` is deprecated for this model.",
            ),
            (
                "404 Not Found",
                KEY_ECHO,
                "HTTP 404: Incorrect API key provided: ***",
            ),
            ("404 Not Found", "model not found", "HTTP 404"),
        ] {
            let (base_url, _server) = fake_server::serve_once(status, body);
            let err = OpenAiCompat::new(&base_url, None, Timeouts::default())
                .stream(&hola(), &AtomicBool::new(false), &mut |_| {})
                .unwrap_err();
            assert_eq!(err, message, "{status}");
            assert!(!err.contains("sk-") && !err.contains("9xQz"), "{err}");
        }
    }

    #[test]
    fn el_mensaje_del_proveedor_se_recorta_y_enmascara_cualquier_cadena_tipo_key() {
        let long = "x ".repeat(200);
        assert_eq!(
            provider_message(&format!("{{\"error\":{{\"message\":\"{long}\"}}}}"))
                .unwrap()
                .chars()
                .count(),
            200
        );
        assert_eq!(
            provider_message("{\"error\":{\"message\":\"bad sk-ant-api03-AbC, gsk_0123456789abcdefABCDEF0123 and AbCdEf0123456789AbCdEf0123456789\"}}").unwrap(),
            "bad ***, *** and ***"
        );
        assert_eq!(
            provider_message("{\"error\":\"modelo inexistente\"}").unwrap(),
            "modelo inexistente"
        );
        assert_eq!(provider_message("no es json"), None);
    }

    #[test]
    fn un_evento_de_error_del_stream_solo_muestra_su_tipo() {
        let sse = format!("data: {KEY_ECHO}\n\n");
        let (r, _) = parse(&sse);
        assert_eq!(r.unwrap_err(), "error del proveedor: invalid_request_error");
        // Sin `type` no queda nada del cuerpo.
        let (r, _) = parse("data: {\"error\": {\"message\": \"sk-proj-FAKE\"}}\n\n");
        assert_eq!(r.unwrap_err(), "error del proveedor");
    }

    #[test]
    fn sin_servidor_es_sin_conexion() {
        // Puerto recién liberado: la conexión se rechaza sin salir de la máquina.
        let addr = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let err = OpenAiCompat::new(&format!("http://{addr}/v1"), None, Timeouts::default())
            .stream(&hola(), &AtomicBool::new(false), &mut |_| {})
            .unwrap_err();
        assert_eq!(err, "sin conexión");
    }

    const IDLE: Duration = Duration::from_millis(300);

    fn split_ollama() -> Vec<&'static str> {
        OLLAMA.split_inclusive("\n\n").collect()
    }

    fn short_idle(base_url: &str) -> OpenAiCompat {
        OpenAiCompat::new(
            base_url,
            None,
            Timeouts {
                connect: Duration::from_secs(1),
                idle: IDLE,
            },
        )
    }

    #[test]
    fn el_timeout_es_de_inactividad_no_total() {
        // Cada trozo llega antes del idle, pero el total lo supera.
        let gap = Duration::from_millis(150);
        let chunks = split_ollama().into_iter().map(|c| (gap, c)).collect();
        let (base_url, _server) = fake_server::serve_chunks("200 OK", chunks);
        let text = short_idle(&base_url)
            .stream(&hola(), &AtomicBool::new(false), &mut |_| {})
            .unwrap();
        assert_eq!(text, "Hola, ñandú");
    }

    #[test]
    fn un_stream_colgado_vence_por_inactividad() {
        let parts = split_ollama();
        let chunks = vec![(Duration::ZERO, parts[0]), (IDLE * 3, parts[1])];
        let (base_url, _server) = fake_server::serve_chunks("200 OK", chunks);
        let mut deltas = vec![];
        let err = short_idle(&base_url)
            .stream(&hola(), &AtomicBool::new(false), &mut |d| {
                deltas.push(d.to_string())
            })
            .unwrap_err();
        assert_eq!(err, "tiempo agotado");
        assert_eq!(deltas, ["Hola"]);
    }

    #[test]
    fn cancelar_corta_el_stream_en_el_siguiente_trozo() {
        let gap = Duration::from_millis(50);
        let chunks = split_ollama().into_iter().map(|c| (gap, c)).collect();
        let (base_url, _server) = fake_server::serve_chunks("200 OK", chunks);
        let cancel = AtomicBool::new(false);
        let mut deltas = vec![];
        let err = OpenAiCompat::new(&base_url, None, Timeouts::default())
            .stream(&hola(), &cancel, &mut |d| {
                deltas.push(d.to_string());
                cancel.store(true, Ordering::Relaxed);
            })
            .unwrap_err();
        assert_eq!(err, CANCELLED);
        assert_eq!(deltas, ["Hola"]);
    }

    #[test]
    fn el_catalogo_se_pide_con_los_retirados_y_la_key_y_un_fallo_no_da_catalogo() {
        let body = r#"{"data": [{"type": "model", "id": "claude-opus-6", "line": "opus",
            "display_name": "Claude Opus 6", "lifecycle": "active",
            "created_at": "2027-01-01T00:00:00Z", "capabilities": null}], "has_more": false}"#;
        let (base_url, server) = fake_server::serve_once("200 OK", body);
        let catalog = fetch_models(&base_url, "sk-prueba", Timeouts::default()).unwrap();
        assert_eq!(catalog, models::parse_catalog(body).unwrap());
        let got = server.join().unwrap();
        assert_eq!(
            got.request_line,
            "GET /v1/models?limit=1000&lifecycle[]=active&lifecycle[]=deprecated&lifecycle[]=retired HTTP/1.1"
        );
        assert!(got.headers.contains(&"x-api-key: sk-prueba".to_string()));
        assert!(
            got.headers
                .contains(&"anthropic-version: 2023-06-01".to_string())
        );
        for (status, body) in [("503 Service Unavailable", body), ("200 OK", "{}")] {
            let (base_url, _server) = fake_server::serve_once(status, body);
            assert!(fetch_models(&base_url, "k", Timeouts::default()).is_err());
        }
    }

    #[test]
    fn una_key_aceptada_por_get_models_es_valida_sin_gastar_tokens() {
        let (base_url, server) = fake_server::serve_once("200 OK", "{}");
        let check = check_key(&base_url, "sk-prueba", Timeouts::default());
        assert_eq!(check, KeyCheck::Valid);
        assert_eq!(check.message(), "Key válida");
        let got = server.join().unwrap();
        assert_eq!(got.request_line, "GET /v1/models HTTP/1.1");
        assert!(got.headers.contains(&"x-api-key: sk-prueba".to_string()));
        assert!(
            got.headers
                .contains(&"anthropic-version: 2023-06-01".to_string())
        );
    }

    #[test]
    fn un_401_es_key_invalida_y_el_mensaje_no_lleva_el_cuerpo_ni_la_key() {
        let (base_url, _server) =
            fake_server::serve_once("401 Unauthorized", "{\"error\":\"sk-ant-FAKE9xQz\"}");
        let check = check_key(&base_url, "sk-ant-FAKE9xQz", Timeouts::default());
        assert_eq!(check, KeyCheck::Invalid);
        assert_eq!(check.message(), "Key inválida (401)");
    }

    #[test]
    fn sin_conexion_la_key_queda_sin_comprobar() {
        // Un puerto recién liberado: nadie escucha.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let base_url = format!("http://127.0.0.1:{port}/v1");
        let check = check_key(&base_url, "sk-ant-FAKE9xQz", Timeouts::default());
        assert_eq!(check.message(), "No se pudo comprobar (sin red)");
        assert!(!format!("{check:?}").contains("FAKE9xQz"));
    }

    #[test]
    fn otro_error_del_proveedor_tambien_queda_sin_comprobar() {
        let (base_url, _server) = fake_server::serve_once("503 Service Unavailable", "");
        let check = check_key(&base_url, "k", Timeouts::default());
        assert_eq!(
            check.message(),
            "No se pudo comprobar (proveedor caído (503))"
        );
    }

    fn encode_png(img: image::RgbaImage) -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.into_inner()
    }

    #[test]
    fn una_imagen_grande_se_reduce_al_limite_del_modelo_en_jpeg_sobre_blanco() {
        // Transparente salvo un borde opaco: la sombra de una captura de ventana.
        let png = encode_png(image::RgbaImage::from_fn(4000, 1000, |x, _| match x {
            0..10 => image::Rgba([200, 0, 0, 255]),
            _ => image::Rgba([0, 0, 0, 0]),
        }));
        let img = Image::optimized(png);
        assert_eq!(img.media_type, "image/jpeg");
        let decoded = image::load_from_memory(&img.data).unwrap().to_rgb8();
        assert!(
            (2570..=2576).contains(&decoded.width()),
            "{}",
            decoded.width()
        );
        assert!(u64::from(decoded.width()) * u64::from(decoded.height()) <= 3_750_000);
        let center = decoded.get_pixel(1288, decoded.height() / 2).0;
        assert!(center.iter().all(|&c| c > 245), "{center:?}");
    }

    #[test]
    fn una_imagen_pequena_queda_en_png_si_pesa_menos_y_una_rota_va_tal_cual() {
        let png = encode_png(image::RgbaImage::from_pixel(
            4,
            4,
            image::Rgba([0, 0, 0, 255]),
        ));
        assert_eq!(Image::optimized(png.clone()).data, png);
        let broken = Image::optimized(b"\x89PNG".to_vec());
        assert_eq!(broken.media_type, "image/png");
        assert_eq!(broken.data, b"\x89PNG");
    }

    #[test]
    fn connect_aplica_los_timeouts_dados() {
        let parts = split_ollama();
        let chunks = vec![(Duration::ZERO, parts[0]), (IDLE * 3, parts[1])];
        let (base_url, _server) = fake_server::serve_chunks("200 OK", chunks);
        let short = Timeouts {
            connect: Duration::from_secs(1),
            idle: IDLE,
        };
        let llm = connect(&base_url, Some("k".into()), short).unwrap();
        assert_eq!(
            llm.stream(&hola(), &AtomicBool::new(false), &mut |_| {})
                .unwrap_err(),
            "tiempo agotado"
        );
    }
}
