use super::{
    ChatRequest, Image, LlmProvider, Timeouts, http_client, parse_event, provider_error, read_sse,
    send,
};
use serde_json::{Value, json};
use std::io::BufRead;
use std::sync::atomic::AtomicBool;

pub const BASE_URL: &str = "https://api.anthropic.com/v1";
/// Solo en depuración: otra base para los e2e (un servidor local).
const BASE_URL_ENV: &str = "ZAPDOS_ANTHROPIC_URL";

pub fn base_url() -> String {
    crate::debug_env(BASE_URL_ENV).unwrap_or_else(|| BASE_URL.to_string())
}

pub const VERSION: &str = "2023-06-01";

/// `base_url` incluye `/v1`.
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
        let mut messages = super::wire_messages(request);
        if let Some(image) = request.image {
            attach_image(&mut messages[0], image);
        }
        // ponytail: `max_tokens` es obligatorio en la API y el comando no lo configura.
        let mut body = json!({
            "model": request.model,
            "max_tokens": 4096,
            "stream": true,
            "messages": messages,
        });
        // Nunca `temperature`: los modelos del registro la rechazan.
        if let Some(effort) = request.effort {
            body["output_config"] = json!({"effort": effort});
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

fn attach_image(message: &mut Value, image: &Image) {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(&image.data);
    message["content"] = json!([
        {"type": "image", "source": {"type": "base64", "media_type": image.media_type, "data": data}},
        {"type": "text", "text": message["content"].take()},
    ]);
}

/// Cada `data:` lleva su `type`, así que las líneas `event:` sobran.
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

    fn body_for(request: &ChatRequest) -> (crate::llm::fake_server::Received, Value) {
        let (base_url, server) = crate::llm::fake_server::serve_once("200 OK", TEXT);
        let llm = Anthropic::new(&base_url, "sk-prueba".into(), Timeouts::default());
        let text = llm
            .stream(request, &AtomicBool::new(false), &mut |_| {})
            .unwrap();
        assert_eq!(text, "uno, dos, tres, cuatro, cinco, seis");
        let got = server.join().unwrap();
        let body = serde_json::from_str(&got.body).unwrap();
        (got, body)
    }

    #[test]
    fn el_adapter_hace_post_a_messages_con_key_version_y_el_esfuerzo_en_output_config() {
        let (got, body) = body_for(&ChatRequest {
            model: "claude-haiku-5-5",
            prompt: "hola",
            history: &[],
            effort: Some("low"),
            image: None,
        });
        assert_eq!(got.request_line, "POST /v1/messages HTTP/1.1");
        assert!(got.headers.contains(&"x-api-key: sk-prueba".to_string()));
        assert!(
            got.headers
                .contains(&"anthropic-version: 2023-06-01".to_string())
        );
        assert_eq!(
            body,
            json!({
                "model": "claude-haiku-5-5",
                "max_tokens": 4096,
                "stream": true,
                "output_config": {"effort": "low"},
                "messages": [{"role": "user", "content": "hola"}],
            })
        );
    }

    #[test]
    fn sin_esfuerzo_no_se_envia_output_config_y_nunca_temperature() {
        let (_, body) = body_for(&hola());
        assert_eq!(
            body,
            json!({
                "model": "m",
                "max_tokens": 4096,
                "stream": true,
                "messages": [{"role": "user", "content": "hola"}],
            })
        );
    }

    fn png() -> Image {
        Image {
            media_type: "image/png",
            data: b"\x89PNG".to_vec(),
        }
    }

    #[test]
    fn la_imagen_va_en_base64_antes_del_texto_del_primer_mensaje() {
        let image = json!({
            "type": "image",
            "source": {"type": "base64", "media_type": "image/png", "data": "iVBORw=="},
        });
        let history = [
            crate::llm::Message::user("Describe:"),
            crate::llm::Message::assistant("un gato"),
        ];
        let (_, body) = body_for(&ChatRequest {
            history: &history,
            prompt: "¿y el fondo?",
            image: Some(&png()),
            ..hola()
        });
        assert_eq!(
            body["messages"],
            json!([
                {"role": "user", "content": [image, {"type": "text", "text": "Describe:"}]},
                {"role": "assistant", "content": "un gato"},
                {"role": "user", "content": "¿y el fondo?"},
            ])
        );
        let (_, body) = body_for(&ChatRequest {
            image: Some(&png()),
            ..hola()
        });
        assert_eq!(
            body["messages"][0]["content"],
            json!([image, {"type": "text", "text": "hola"}])
        );
    }

    #[test]
    fn sin_key_falla_con_mensaje_claro_sin_llamar_a_la_red() {
        // Puerto 9: si se llamara a la red, no habría error de key sino de conexión.
        let err = crate::llm::connect("http://127.0.0.1:9/v1", None, Timeouts::default())
            .err()
            .unwrap();
        assert_eq!(err, crate::llm::NO_KEY);
    }

    #[test]
    fn stream_cortado_sin_message_stop_es_error() {
        let (r, _) = parse(&TEXT.replace("message_stop", "otro"));
        assert!(r.is_err());
    }

    fn hola() -> ChatRequest<'static> {
        ChatRequest {
            model: "m",
            prompt: "hola",
            history: &[],
            effort: None,
            image: None,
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
