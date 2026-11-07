//! Prueba real contra Anthropic y OpenAI con las keys del llavero (service `zapdos`).
//! Manual: `cargo test -p zapdos-core --test e2e_real -- --ignored`. Gasta tokens; nunca en CI.

use std::sync::atomic::AtomicBool;
use zapdos_core::config::Config;
use zapdos_core::llm::{ChatRequest, Timeouts, connect};

fn ask(kind: &str, id: &str, base_url: &str, model: &str) {
    let toml =
        format!("[[provider]]\nid = \"{id}\"\nkind = \"{kind}\"\nbase_url = \"{base_url}\"\n");
    let config = Config::parse(&toml).unwrap();
    let key = keyring::Entry::new("zapdos", id)
        .and_then(|e| e.get_password())
        .ok();
    let llm = connect(&config.providers[0], key, Timeouts::default()).unwrap();
    let request = ChatRequest {
        model,
        system: Some("Responde solo con el texto pedido."),
        prompt: "Di «hola» en minúsculas.",
        temperature: None,
    };
    let mut deltas = 0;
    let text = llm
        .stream(&request, &AtomicBool::new(false), &mut |_| deltas += 1)
        .unwrap();
    assert!(text.to_lowercase().contains("hola"), "{text}");
    assert!(deltas > 0);
}

#[test]
#[ignore = "red real y key del llavero"]
fn anthropic_real_responde_en_streaming() {
    ask(
        "anthropic",
        "anthropic",
        "https://api.anthropic.com/v1",
        "claude-haiku-5-5",
    );
}

#[test]
#[ignore = "red real y key del llavero"]
fn openai_real_responde_en_streaming() {
    ask(
        "openai_compat",
        "openai",
        "https://api.openai.com/v1",
        "gpt-4o-mini",
    );
}
