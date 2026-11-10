//! Prueba real contra Anthropic con la key del llavero (service `zapdos`, account `anthropic`).
//! Manual: `cargo test -p zapdos-core --test e2e_real -- --ignored`. Gasta tokens; nunca en CI.

use std::sync::atomic::AtomicBool;
use zapdos_core::llm::{ChatRequest, Timeouts, anthropic, connect};

#[test]
#[ignore = "red real y key del llavero"]
fn anthropic_real_responde_en_streaming_con_esfuerzo() {
    let key = keyring::Entry::new("zapdos", "anthropic")
        .and_then(|e| e.get_password())
        .ok();
    let llm = connect(anthropic::BASE_URL, key, Timeouts::default()).unwrap();
    let request = ChatRequest {
        model: "claude-haiku-5-5",
        prompt: "Di «hola» en minúsculas. Responde solo con esa palabra.",
        history: &[],
        effort: Some("low"),
        image: None,
    };
    let mut deltas = 0;
    let text = llm
        .stream(&request, &AtomicBool::new(false), &mut |_| deltas += 1)
        .unwrap();
    assert!(text.to_lowercase().contains("hola"), "{text}");
    assert!(deltas > 0);
}
