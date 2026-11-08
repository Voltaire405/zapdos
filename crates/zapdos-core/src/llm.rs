//! LLM: el puerto `LlmProvider` y el adapter `openai_compat` (HTTP con reqwest + rustls).

use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub mod anthropic;

/// Error sin key: no se llama a la red.
pub const NO_KEY: &str = "Configura tu key de Anthropic";

/// Crea el adapter de Anthropic (el proveedor de todos los modelos del registro) con los
/// timeouts dados. Sin key falla sin tocar la red.
pub fn connect(
    base_url: &str,
    key: Option<String>,
    timeouts: Timeouts,
) -> Result<Box<dyn LlmProvider + Send + Sync>, String> {
    let key = key.ok_or(NO_KEY)?;
    Ok(Box::new(anthropic::Anthropic::new(base_url, key, timeouts)))
}

/// Resultado de comprobar una key con `GET /v1/models`.
#[derive(Debug, PartialEq, Eq)]
pub enum KeyCheck {
    Valid,
    /// 401: no se guarda.
    Invalid,
    /// Sin red u otro error: se guarda igual. Lleva el motivo corto de `send`, nunca el cuerpo.
    Unchecked(String),
}

impl KeyCheck {
    /// El texto que ve el usuario en Ajustes.
    pub fn message(&self) -> String {
        match self {
            KeyCheck::Valid => "Key válida".into(),
            KeyCheck::Invalid => "Key inválida (401)".into(),
            KeyCheck::Unchecked(why) => format!("No se pudo comprobar ({why})"),
        }
    }
}

/// Comprueba `key` listando los modelos, sin gastar tokens.
pub fn check_key(base_url: &str, key: &str, timeouts: Timeouts) -> KeyCheck {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let http = http_client(timeouts)
        .get(url)
        .header("x-api-key", key)
        .header("anthropic-version", anthropic::VERSION);
    match send(http) {
        Ok(_) => KeyCheck::Valid,
        Err(e) if e.starts_with("key inválida") => KeyCheck::Invalid,
        Err(e) if e == "sin conexión" => KeyCheck::Unchecked("sin red".into()),
        Err(e) => KeyCheck::Unchecked(e),
    }
}

/// Quién habló en un turno de la conversación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    /// El nombre del rol en las APIs de chat.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

/// Un turno de una conversación con el modelo.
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

/// Los mensajes de una petición: los turnos previos y `prompt` como último turno del usuario.
pub fn wire_messages(request: &ChatRequest) -> Vec<Value> {
    (request.history.iter())
        .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
        .chain([json!({"role": "user", "content": request.prompt})])
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct ChatRequest<'a> {
    pub model: &'a str,
    /// Los turnos previos de la conversación (vacío en un comando de un solo turno).
    pub history: &'a [Message],
    pub prompt: &'a str,
    /// Esfuerzo de razonamiento; `None` no envía nada y el modelo usa el suyo.
    pub effort: Option<&'a str>,
}

pub trait LlmProvider {
    /// Llama al modelo en streaming: entrega cada delta a `on_delta` y devuelve el texto
    /// completo; corta con `CANCELLED` en cuanto `cancel` se activa. El error es un mensaje
    /// corto para el usuario.
    fn stream(
        &self,
        request: &ChatRequest,
        cancel: &AtomicBool,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<String, String>;
}

/// Error de una Invocación cancelada.
pub const CANCELLED: &str = "cancelado";

/// Timeouts HTTP de los adapters.
#[derive(Debug, Clone, Copy)]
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

/// Cliente HTTP común a los adapters. En reqwest blocking, `timeout` vale para la espera
/// de la respuesta y para cada lectura del cuerpo: es un timeout de inactividad, no total.
pub fn http_client(timeouts: Timeouts) -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .connect_timeout(timeouts.connect)
        .timeout(timeouts.idle)
        .build()
        .expect("cliente HTTP")
}

/// Envía la petición y traduce los fallos de red y los estados HTTP a mensajes cortos.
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

/// `error.message` (o `error` si es un string) del cuerpo JSON de un error, recortado a
/// 200 caracteres y con toda palabra que parezca una key sustituida por `***`.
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

/// Lee el stream SSE hasta que `event` dice que terminó. Antes de cada línea comprueba
/// `cancel`: al soltar la respuesta se cierra la conexión. `event` recibe el `data:` de
/// cada evento y los deltas no vacíos que emita van a `on_delta` y al texto completo.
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

/// El JSON de un evento.
pub(crate) fn parse_event(data: &str) -> Result<Value, String> {
    serde_json::from_str(data).map_err(|e| format!("respuesta inválida: {e}"))
}

/// Mensaje de un evento de error del stream: solo su `type`, nunca `message` (puede llevar la key).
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

/// Proveedor compatible con OpenAI (OpenAI, Ollama, LM Studio, OpenRouter, vLLM). Sin uso
/// hasta que el registro añada un modelo que lo necesite (ADR-0004).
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

/// Lee eventos SSE de chat completions hasta `[DONE]`. No asume campos opcionales:
/// ignora chunks sin `choices`, sin `delta` o con `content` nulo.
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

/// Servidor HTTP mínimo de una sola petición para probar el adapter sin red.
#[cfg(test)]
pub(crate) mod fake_server {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    /// Petición recibida: línea de petición, cabeceras y cuerpo.
    pub struct Received {
        pub request_line: String,
        pub headers: Vec<String>,
        pub body: String,
    }

    /// Atiende una petición con `status` y `body` (SSE). Devuelve la base_url y la petición.
    pub fn serve_once(status: &'static str, body: &'static str) -> (String, JoinHandle<Received>) {
        serve_chunks(status, vec![(Duration::ZERO, body)])
    }

    /// Como `serve_once`, pero escribe cada trozo tras su pausa: simula un stream lento o colgado.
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
