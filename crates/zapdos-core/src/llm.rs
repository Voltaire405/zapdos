//! LLM: el puerto `LlmProvider` y el adapter `openai_compat` (HTTP con reqwest + rustls).

use serde_json::{Value, json};
use std::io::BufRead;

pub mod anthropic;

use crate::config::{Provider, ProviderKind};

/// Crea el adapter de un proveedor. Si requiere key y no la hay, falla sin tocar la red.
pub fn connect(
    provider: &Provider,
    key: Option<String>,
) -> Result<Box<dyn LlmProvider + Send + Sync>, String> {
    let key = key.filter(|_| provider.requires_key);
    if provider.requires_key && key.is_none() {
        return Err(format!(
            "el proveedor `{}` requiere una API key y no hay ninguna en el llavero",
            provider.id.get_ref()
        ));
    }
    Ok(match provider.kind {
        ProviderKind::OpenaiCompat => Box::new(OpenAiCompat::new(&provider.base_url, key)),
        ProviderKind::Anthropic => Box::new(anthropic::Anthropic::new(
            &provider.base_url,
            key.unwrap_or_default(),
        )),
    })
}

#[derive(Debug, Clone, Copy)]
pub struct ChatRequest<'a> {
    pub model: &'a str,
    pub system: Option<&'a str>,
    pub prompt: &'a str,
    pub temperature: Option<f64>,
}

pub trait LlmProvider {
    /// Llama al modelo en streaming: entrega cada delta a `on_delta` y devuelve el texto completo.
    /// El error es un mensaje corto (el mapeo fino llega con el ticket 08).
    fn stream(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<String, String>;
}

/// Proveedor compatible con OpenAI (OpenAI, Ollama, LM Studio, OpenRouter, vLLM).
pub struct OpenAiCompat {
    pub base_url: String,
    pub api_key: Option<String>,
    client: reqwest::blocking::Client,
}

impl OpenAiCompat {
    pub fn new(base_url: &str, api_key: Option<String>) -> Self {
        // ponytail: sin timeout total (reqwest blocking trae 30 s y cortaría streams largos);
        // los timeouts de conexión e inactividad llegan con el ticket 08.
        let client = reqwest::blocking::Client::builder()
            .timeout(None)
            .build()
            .expect("cliente HTTP");
        OpenAiCompat {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            client,
        }
    }
}

impl LlmProvider for OpenAiCompat {
    fn stream(
        &self,
        request: &ChatRequest,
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
        let response = http.send().map_err(|e| format!("sin conexión: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            let text = response.text().unwrap_or_default();
            return Err(format!("HTTP {}: {}", status.as_u16(), text.trim()));
        }
        parse_sse(std::io::BufReader::new(response), on_delta)
    }
}

/// Lee eventos SSE de chat completions hasta `[DONE]`. No asume campos opcionales:
/// ignora chunks sin `choices`, sin `delta` o con `content` nulo.
pub fn parse_sse(reader: impl BufRead, on_delta: &mut dyn FnMut(&str)) -> Result<String, String> {
    let mut text = String::new();
    for line in reader.lines() {
        let line = line.map_err(|e| format!("stream interrumpido: {e}"))?;
        // `lines()` quita `\n`; con CRLF queda el `\r`.
        let Some(data) = line.trim_end_matches('\r').strip_prefix("data:") else {
            continue; // comentarios `:`, `event:`, `id:` y separadores
        };
        let data = data.strip_prefix(' ').unwrap_or(data);
        if data == "[DONE]" {
            return Ok(text);
        }
        let chunk: Value =
            serde_json::from_str(data).map_err(|e| format!("respuesta inválida: {e}"))?;
        if let Some(error) = chunk.get("error") {
            let message = error.get("message").and_then(Value::as_str);
            return Err(message.unwrap_or("error del proveedor").to_string());
        }
        let delta = chunk
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !delta.is_empty() {
            on_delta(delta);
            text.push_str(delta);
        }
    }
    Err("el stream terminó sin [DONE]".into())
}

/// Servidor HTTP mínimo de una sola petición para probar el adapter sin red.
#[cfg(test)]
pub(crate) mod fake_server {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    /// Petición recibida: línea de petición, cabeceras y cuerpo.
    pub struct Received {
        pub request_line: String,
        pub headers: Vec<String>,
        pub body: String,
    }

    /// Atiende una petición con `status` y `body` (SSE). Devuelve la base_url y la petición.
    pub fn serve_once(status: &'static str, body: &'static str) -> (String, JoinHandle<Received>) {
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
                "HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{body}"
            )
            .unwrap();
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
        let r = parse_sse(sse.as_bytes(), &mut |d| deltas.push(d.to_string()));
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
    fn evento_de_error_corta_el_stream_con_su_mensaje() {
        let (r, _) = parse(ERROR);
        assert_eq!(r.unwrap_err(), "model runner has unexpectedly stopped");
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
        let llm = OpenAiCompat::new(&base_url, None);
        let mut deltas = Vec::new();
        let text = llm
            .stream(
                &ChatRequest {
                    model: "llama3.2",
                    system: Some("Corrige."),
                    prompt: "hola",
                    temperature: Some(0.2),
                },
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
        let llm = OpenAiCompat::new(&base_url, None);
        let request = ChatRequest {
            model: "x",
            system: None,
            prompt: "hola",
            temperature: None,
        };
        let err = llm.stream(&request, &mut |_| {}).unwrap_err();
        assert!(err.starts_with("HTTP 404"), "{err}");
        let body: Value = serde_json::from_str(&server.join().unwrap().body).unwrap();
        assert_eq!(
            body["messages"],
            json!([{"role": "user", "content": "hola"}])
        );
        assert!(body.get("temperature").is_none());
    }
}
