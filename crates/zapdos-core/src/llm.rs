//! LLM: el puerto `LlmProvider` y el adapter `openai_compat` (HTTP con reqwest + rustls).

use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub mod anthropic;

use crate::config::{Provider, ProviderKind};

/// Crea el adapter de un proveedor con los timeouts dados. Si requiere key y no la hay,
/// falla sin tocar la red.
pub fn connect(
    provider: &Provider,
    key: Option<String>,
    timeouts: Timeouts,
) -> Result<Box<dyn LlmProvider + Send + Sync>, String> {
    let key = required_key(provider, key)?;
    let base = provider.base_url();
    Ok(match provider.kind {
        ProviderKind::OpenaiCompat => Box::new(OpenAiCompat::new(base, key, timeouts)),
        ProviderKind::Anthropic => Box::new(anthropic::Anthropic::new(
            base,
            key.unwrap_or_default(),
            timeouts,
        )),
    })
}

/// La key si el proveedor la usa; error sin tocar la red si la requiere y no la hay.
fn required_key(provider: &Provider, key: Option<String>) -> Result<Option<String>, String> {
    let key = key.filter(|_| provider.requires_key);
    if provider.requires_key && key.is_none() {
        return Err(format!(
            "el proveedor `{}` requiere una API key y no hay ninguna en el llavero",
            provider.id.get_ref()
        ));
    }
    Ok(key)
}

/// «Probar» de Ajustes: `GET {base_url}/models` con la key, sin gastar tokens. El error es
/// el mismo mensaje corto que el de una Invocación (`send`).
pub fn probe(provider: &Provider, key: Option<String>, timeouts: Timeouts) -> Result<(), String> {
    let key = required_key(provider, key)?;
    let url = format!("{}/models", provider.base_url().trim_end_matches('/'));
    let mut http = http_client(timeouts).get(url);
    if let Some(key) = key {
        http = match provider.kind {
            ProviderKind::OpenaiCompat => http.bearer_auth(key),
            ProviderKind::Anthropic => http
                .header("x-api-key", key)
                .header("anthropic-version", anthropic::VERSION),
        };
    }
    send(http).map(|_| ())
}

#[derive(Debug, Clone, Copy)]
pub struct ChatRequest<'a> {
    pub model: &'a str,
    pub system: Option<&'a str>,
    pub prompt: &'a str,
    pub temperature: Option<f64>,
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

/// Proveedor compatible con OpenAI (OpenAI, Ollama, LM Studio, OpenRouter, vLLM).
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
        let mut messages = Vec::new();
        if let Some(system) = request.system {
            messages.push(json!({"role": "system", "content": system}));
        }
        messages.push(json!({"role": "user", "content": request.prompt}));
        let mut body = json!({"model": request.model, "messages": messages, "stream": true});
        if let Some(t) = request.temperature {
            body["temperature"] = json!(t);
        }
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
                    system: Some("Corrige."),
                    prompt: "hola",
                    temperature: Some(0.2),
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
                "temperature": 0.2,
                "messages": [
                    {"role": "system", "content": "Corrige."},
                    {"role": "user", "content": "hola"},
                ],
            })
        );
    }

    #[test]
    fn respuesta_http_no_exitosa_es_error_con_el_estado() {
        let (base_url, server) = fake_server::serve_once("404 Not Found", "model not found");
        let llm = OpenAiCompat::new(&base_url, None, Timeouts::default());
        let request = ChatRequest {
            model: "x",
            system: None,
            prompt: "hola",
            temperature: None,
        };
        let err = llm
            .stream(&request, &AtomicBool::new(false), &mut |_| {})
            .unwrap_err();
        assert!(err.starts_with("HTTP 404"), "{err}");
        let body: Value = serde_json::from_str(&server.join().unwrap().body).unwrap();
        assert_eq!(
            body["messages"],
            json!([{"role": "user", "content": "hola"}])
        );
        assert!(body.get("temperature").is_none());
    }

    fn hola() -> ChatRequest<'static> {
        ChatRequest {
            model: "x",
            system: None,
            prompt: "hola",
            temperature: None,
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

    fn provider(kind: &str, base_url: &str) -> Provider {
        let toml =
            format!("[[provider]]\nid = \"p\"\nkind = \"{kind}\"\nbase_url = \"{base_url}\"\n");
        crate::config::Config::parse(&toml)
            .unwrap()
            .providers
            .remove(0)
    }

    #[test]
    fn probar_anthropic_lista_los_modelos_con_su_key_sin_gastar_tokens() {
        let (base_url, server) = fake_server::serve_once("200 OK", "{}");
        let p = provider("anthropic", &base_url);
        assert_eq!(
            probe(&p, Some("sk-prueba".into()), Timeouts::default()),
            Ok(())
        );
        let got = server.join().unwrap();
        assert_eq!(got.request_line, "GET /v1/models HTTP/1.1");
        assert!(got.headers.contains(&"x-api-key: sk-prueba".to_string()));
        assert!(
            got.headers
                .contains(&"anthropic-version: 2023-06-01".to_string())
        );
    }

    #[test]
    fn probar_openai_compat_usa_bearer() {
        let (base_url, server) = fake_server::serve_once("200 OK", "{}");
        let p = provider("openai_compat", &base_url);
        assert_eq!(
            probe(&p, Some("sk-prueba".into()), Timeouts::default()),
            Ok(())
        );
        let got = server.join().unwrap();
        assert_eq!(got.request_line, "GET /v1/models HTTP/1.1");
        assert!(
            got.headers
                .contains(&"authorization: bearer sk-prueba".to_string())
        );
    }

    #[test]
    fn probar_con_key_invalida_da_el_error_mapeado() {
        let (base_url, _server) =
            fake_server::serve_once("401 Unauthorized", "{\"error\":\"sk-prueba\"}");
        let p = provider("anthropic", &base_url);
        assert_eq!(
            probe(&p, Some("sk-prueba".into()), Timeouts::default()),
            Err("key inválida (401)".into())
        );
    }

    #[test]
    fn probar_sin_key_falla_sin_llamar_a_la_red() {
        let p = provider("anthropic", "http://127.0.0.1:9/v1");
        assert_eq!(
            probe(&p, None, Timeouts::default()).unwrap_err(),
            "el proveedor `p` requiere una API key y no hay ninguna en el llavero"
        );
    }

    #[test]
    fn connect_aplica_los_timeouts_dados() {
        let parts = split_ollama();
        let chunks = vec![(Duration::ZERO, parts[0]), (IDLE * 3, parts[1])];
        let (base_url, _server) = fake_server::serve_chunks("200 OK", chunks);
        let p = provider("anthropic", &base_url);
        let short = Timeouts {
            connect: Duration::from_secs(1),
            idle: IDLE,
        };
        let llm = connect(&p, Some("k".into()), short).unwrap();
        assert_eq!(
            llm.stream(&hola(), &AtomicBool::new(false), &mut |_| {})
                .unwrap_err(),
            "tiempo agotado"
        );
    }
}
