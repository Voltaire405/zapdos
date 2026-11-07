//! Adapter `anthropic`: `POST {base_url}/messages` en streaming (Messages API).

use super::{
    ChatRequest, LlmProvider, Timeouts, http_client, parse_event, provider_error, read_sse, send,
};
use serde_json::{Value, json};
use std::io::BufRead;
use std::sync::atomic::AtomicBool;

/// Cabecera `anthropic-version`.
pub const VERSION: &str = "2023-06-01";

/// Proveedor Anthropic. `base_url` incluye `/v1` (p. ej. `https://api.anthropic.com/v1`).
pub struct Anthropic {
    base_url: String,
    api_key: String,
    client: reqwest::blocking::Client,
}

impl Anthropic {
    pub fn new(base_url: &str, api_key: String, timeouts: Timeouts) -> Self {
        Anthropic {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            client: http_client(timeouts),
        }
    }
}

impl LlmProvider for Anthropic {
    fn stream(
        &self,
        request: &ChatRequest,
        cancel: &AtomicBool,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        // ponytail: `max_tokens` es obligatorio en la API y el comando no lo configura.
        let mut body = json!({
            "model": request.model,
            "max_tokens": 4096,
            "stream": true,
            "messages": [{"role": "user", "content": request.prompt}],
        });
        if let Some(system) = request.system {
            body["system"] = json!(system);
        }
        if let Some(t) = request.temperature {
            body["temperature"] = json!(t);
        }
        let response = send(
            self.client
                .post(format!("{}/messages", self.base_url))
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", VERSION)
                .header("Accept", "text/event-stream")
                .json(&body),
        )?;
        parse_sse(std::io::BufReader::new(response), cancel, on_delta)
    }
}

/// Lee eventos SSE de la Messages API hasta `message_stop`. Cada `data:` lleva su `type`,
/// así que las líneas `event:` se ignoran; los eventos desconocidos (`ping`, …) también.
pub fn parse_sse(
    reader: impl BufRead,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let end = "el stream terminó sin message_stop";
    read_sse(reader, cancel, on_delta, end, |data, emit| {
        let event: Value = parse_event(data.trim())?;
        match event["type"].as_str() {
            Some("content_block_delta") => emit(event["delta"]["text"].as_str().unwrap_or("")),
            Some("message_stop") => return Ok(true),
            Some("error") => return Err(provider_error(&event["error"])),
            _ => {}
        }
        Ok(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Grabado de la API real (claude-haiku-5-5), con el id del mensaje saneado.
    const TEXT: &str = include_str!("../../fixtures/anthropic.sse");
    /// Escrito a mano según la documentación: un error a mitad de stream no se puede provocar.
    const ERROR: &str = include_str!("../../fixtures/anthropic-error.sse");

    fn parse(sse: &str) -> (Result<String, String>, Vec<String>) {
        let mut deltas = Vec::new();
        let r = parse_sse(sse.as_bytes(), &AtomicBool::new(false), &mut |d| {
            deltas.push(d.to_string())
        });
        (r, deltas)
    }

    #[test]
    fn stream_de_anthropic_entrega_los_text_delta_hasta_message_stop() {
        let (r, deltas) = parse(TEXT);
        assert_eq!(r.unwrap(), "uno, dos, tres, cuatro, cinco, seis");
        assert_eq!(deltas, ["uno, dos, t", "res, cuatro, c", "inco, seis"]);
    }

    #[test]
    fn evento_error_corta_el_stream_sin_mostrar_su_mensaje() {
        let (r, deltas) = parse(ERROR);
        assert_eq!(r.unwrap_err(), "error del proveedor: overloaded_error");
        assert_eq!(deltas, ["uno"]);
    }

    #[test]
    fn el_adapter_hace_post_a_messages_con_key_version_y_system_de_nivel_superior() {
        let (base_url, server) = crate::llm::fake_server::serve_once("200 OK", TEXT);
        let llm = Anthropic::new(&base_url, "sk-prueba".into(), Timeouts::default());
        let request = ChatRequest {
            model: "claude-haiku-5-5",
            system: Some("Corrige."),
            prompt: "hola",
            temperature: Some(0.2),
        };
        let text = llm
            .stream(&request, &AtomicBool::new(false), &mut |_| {})
            .unwrap();
        assert_eq!(text, "uno, dos, tres, cuatro, cinco, seis");
        let got = server.join().unwrap();
        assert_eq!(got.request_line, "POST /v1/messages HTTP/1.1");
        assert!(got.headers.contains(&"x-api-key: sk-prueba".to_string()));
        assert!(
            got.headers
                .contains(&"anthropic-version: 2023-06-01".to_string())
        );
        let body: Value = serde_json::from_str(&got.body).unwrap();
        assert_eq!(
            body,
            json!({
                "model": "claude-haiku-5-5",
                "max_tokens": 4096,
                "stream": true,
                "temperature": 0.2,
                "system": "Corrige.",
                "messages": [{"role": "user", "content": "hola"}],
            })
        );
    }

    fn provider(toml: &str) -> crate::config::Provider {
        let mut config = crate::config::Config::parse(toml).unwrap();
        config.providers.remove(0)
    }

    #[test]
    fn proveedor_que_requiere_key_sin_ella_falla_con_mensaje_claro_sin_llamar_a_la_red() {
        for kind in ["anthropic", "openai_compat"] {
            // Puerto 9: si se llamara a la red, no habría error de key sino de conexión.
            let p = provider(&format!(
                "[[provider]]\nid = \"nube\"\nkind = \"{kind}\"\nbase_url = \"http://127.0.0.1:9/v1\"\n"
            ));
            let err = crate::llm::connect(&p, None, Timeouts::default())
                .err()
                .unwrap();
            assert_eq!(
                err,
                "el proveedor `nube` requiere una API key y no hay ninguna en el llavero"
            );
        }
    }

    #[test]
    fn proveedor_anthropic_con_key_crea_su_adapter() {
        let (base_url, server) = crate::llm::fake_server::serve_once("200 OK", TEXT);
        let p = provider(&format!(
            "[[provider]]\nid = \"anthropic\"\nkind = \"anthropic\"\nbase_url = \"{base_url}\"\n"
        ));
        let llm = crate::llm::connect(&p, Some("sk-prueba".into()), Timeouts::default()).unwrap();
        let request = ChatRequest {
            model: "m",
            system: None,
            prompt: "hola",
            temperature: None,
        };
        assert!(
            llm.stream(&request, &AtomicBool::new(false), &mut |_| {})
                .is_ok()
        );
        assert_eq!(
            server.join().unwrap().request_line,
            "POST /v1/messages HTTP/1.1"
        );
    }

    #[test]
    fn stream_cortado_sin_message_stop_es_error() {
        let (r, _) = parse(&TEXT.replace("message_stop", "otro"));
        assert!(r.is_err());
    }

    fn hola() -> ChatRequest<'static> {
        ChatRequest {
            model: "m",
            system: None,
            prompt: "hola",
            temperature: None,
        }
    }

    #[test]
    fn un_401_se_traduce_sin_mostrar_el_cuerpo() {
        let body = "{\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\"message\":\"invalid x-api-key sk-ant-FAKE9xQz\"}}";
        let (base_url, _server) = crate::llm::fake_server::serve_once("401 Unauthorized", body);
        let err = Anthropic::new(&base_url, "sk-ant-FAKE9xQz".into(), Timeouts::default())
            .stream(&hola(), &AtomicBool::new(false), &mut |_| {})
            .unwrap_err();
        assert_eq!(err.to_string(), "key inválida (401)");
    }

    #[test]
    fn cancelar_corta_el_stream_de_anthropic() {
        use std::sync::atomic::Ordering;
        let gap = std::time::Duration::from_millis(50);
        let chunks = TEXT.split_inclusive("\n\n").map(|c| (gap, c)).collect();
        let (base_url, _server) = crate::llm::fake_server::serve_chunks("200 OK", chunks);
        let cancel = AtomicBool::new(false);
        let mut deltas = vec![];
        let err = Anthropic::new(&base_url, "k".into(), Timeouts::default())
            .stream(&hola(), &cancel, &mut |d| {
                deltas.push(d.to_string());
                cancel.store(true, Ordering::Relaxed);
            })
            .unwrap_err();
        assert_eq!(err, crate::llm::CANCELLED);
        assert_eq!(deltas, ["uno, dos, t"]);
    }
}
