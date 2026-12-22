//! Sin actividad durante `chat_ttl_min` se limpia al abrirla, sin temporizador. El historial
//! que se envía al modelo sale de aquí al retomarla; mientras la Invocación vive, lo mantiene
//! ella.

use super::{current_config, settings};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use zapdos_core::config::{Command, Config, Output};
use zapdos_core::llm::{Message, NO_KEY, Role};
use zapdos_core::models::{self, DEFAULT_EFFORT, Model};

const NEW_CHAT: &str = "Nuevo chat";

#[derive(Default)]
pub struct Store(Mutex<Chat>);

#[derive(Default)]
struct Chat {
    /// Vacío: un chat nuevo.
    title: String,
    /// Id del modelo y esfuerzo elegidos. `None`: sin tocar, sigue los predeterminados.
    choice: Option<(String, String)>,
    copy: bool,
    /// La app donde pega Enter («Pegar en Notas»); `None`: sin nombre.
    target: Option<String>,
    /// Cómo se muestra el primer mensaje del usuario (el título del comando, no su prompt).
    label: Option<String>,
    input: Option<String>,
    messages: Vec<Message>,
    partial: String,
    streaming: bool,
    stopped: bool,
    error: Option<Failure>,
    last: Option<Instant>,
}

#[derive(Clone, Serialize)]
struct Failure {
    message: String,
    no_key: bool,
}

#[derive(Clone, Serialize)]
struct Msg {
    role: &'static str,
    text: String,
    label: Option<String>,
}

/// Lo que ve la vista (`chat://state` y `chat_state`).
#[derive(Clone, Serialize)]
pub struct State {
    title: String,
    /// El modelo vigente y su esfuerzo (`None`: no admite ninguno).
    model: String,
    model_id: String,
    effort: Option<String>,
    models: Vec<ModelOpt>,
    messages: Vec<Msg>,
    partial: String,
    streaming: bool,
    /// La última respuesta se detuvo a medias.
    stopped: bool,
    error: Option<Failure>,
    /// La acción primaria sobre la última respuesta es copiar (no pegar).
    copy: bool,
    target: Option<String>,
    /// Hay una entrada que copiar.
    input: bool,
}

#[derive(Clone, Serialize)]
struct ModelOpt {
    id: &'static str,
    name: &'static str,
    provider: &'static str,
    efforts: &'static [&'static str],
}

pub struct Resume {
    pub model: &'static Model,
    pub effort: String,
    pub output: Output,
    pub history: Vec<Message>,
    pub input: Option<String>,
}

impl Chat {
    fn model(&self, config: Option<&Config>) -> &'static Model {
        (self.choice.as_ref())
            .and_then(|(model, _)| models::find(model))
            .or_else(|| config.map(|c| c.registry_default()))
            .unwrap_or_else(|| models::current().default_model())
    }

    /// El elegido o el predeterminado; se muestra y se envía el más cercano que admite el modelo.
    fn effort<'a>(&'a self, config: Option<&'a Config>) -> &'a str {
        match &self.choice {
            Some((_, effort)) => effort,
            None => config.map_or(DEFAULT_EFFORT, |c| c.default_effort()),
        }
    }

    /// Lo que muestra pasa a ser lo elegido: los predeterminados ya no lo cambian.
    fn pin(&mut self, config: Option<&Config>) -> (String, String) {
        let choice = (self.model(config).id.into(), self.effort(config).into());
        self.choice.insert(choice).clone()
    }

    fn expire(&mut self, ttl: std::time::Duration) {
        if self.last.is_some_and(|t| t.elapsed() > ttl) {
            *self = Chat::default();
        }
    }

    fn state(&self, config: Option<&Config>) -> State {
        let messages = (self.messages.iter().enumerate())
            .map(|(i, m)| Msg {
                role: m.role.as_str(),
                text: m.content.clone(),
                label: self
                    .label
                    .clone()
                    .filter(|_| i == 0 && m.role == Role::User),
            })
            .collect();
        let model = self.model(config);
        State {
            title: match self.title.is_empty() {
                true => NEW_CHAT.into(),
                false => self.title.clone(),
            },
            model: model.name.into(),
            model_id: model.id.into(),
            effort: model.effort(self.effort(config)).map(String::from),
            models: (models::current().choices(Some(model)).into_iter())
                .map(|m| ModelOpt {
                    id: m.id,
                    name: m.name,
                    provider: m.provider,
                    efforts: m.efforts,
                })
                .collect(),
            messages,
            partial: self.partial.clone(),
            streaming: self.streaming,
            stopped: self.stopped,
            error: self.error.clone(),
            copy: self.copy,
            target: self.target.clone(),
            input: self.input.is_some(),
        }
    }
}

fn with<T>(app: &AppHandle, f: impl FnOnce(&mut Chat) -> T) -> T {
    let store = app.state::<Store>();
    let mut chat = store.0.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut chat)
}

pub fn emit(app: &AppHandle) {
    let config = current_config(app);
    let state = with(app, |c| c.state(config.as_deref()));
    let _ = app.emit_to("main", "chat://state", state);
}

pub fn start(app: &AppHandle, command: &Command) {
    with(app, |c| {
        *c = Chat {
            title: command.title.clone(),
            choice: Some((
                command.registry_model().id.into(),
                command.chosen_effort().into(),
            )),
            copy: command.output == Output::Copy,
            label: Some(command.title.clone()),
            last: Some(Instant::now()),
            ..Chat::default()
        }
    });
    emit(app);
}

pub fn set_target(app: &AppHandle, name: Option<String>) {
    eprintln!("zapdos: chat destino={}", name.as_deref().unwrap_or("-"));
    with(app, |c| c.target = name);
    emit(app);
}

/// Si termina en el usuario, el modelo está contestando.
pub fn set_messages(app: &AppHandle, messages: &[Message]) {
    with(app, |c| {
        c.messages = messages.to_vec();
        c.streaming = messages.last().is_some_and(|m| m.role == Role::User);
        c.stopped &= messages.last().is_some_and(|m| m.role == Role::Assistant);
        c.partial.clear();
        c.error = None;
        c.last = Some(Instant::now());
        // «Nuevo chat» conserva el modelo y el esfuerzo elegidos.
        if messages.is_empty() {
            *c = Chat {
                choice: c.choice.clone(),
                target: c.target.clone(),
                ..Chat::default()
            };
        }
    });
    emit(app);
}

pub fn set_input(app: &AppHandle, input: &str) {
    with(app, |c| c.input = Some(input.into()));
}

pub fn push_delta(app: &AppHandle, delta: &str) {
    with(app, |c| c.partial.push_str(delta));
}

/// Lo emite `set_messages`, que llega justo después con la respuesta.
pub fn stopped(app: &AppHandle) {
    with(app, |c| c.stopped = true);
}

/// Con `no_key`, Enter en la vista abre Ajustes.
pub fn error(app: &AppHandle, message: &str) {
    let failure = Failure {
        message: message.into(),
        no_key: message == NO_KEY,
    };
    with(app, |c| {
        c.streaming = false;
        c.partial.clear();
        c.error = Some(failure.clone());
    });
    let _ = app.emit_to("main", "invocation://error", failure);
    emit(app);
}

/// `effort`: `None` conserva el del chat (el modelo anterior no mostraba ninguno).
pub fn configure(app: &AppHandle, model: &str, effort: Option<String>) -> Result<(), String> {
    let found = models::find(model).ok_or_else(|| format!("modelo desconocido: {model}"))?;
    let config = current_config(app);
    with(app, |c| {
        let effort = effort.unwrap_or_else(|| c.effort(config.as_deref()).into());
        c.choice = Some((found.id.into(), effort));
    });
    emit(app);
    Ok(())
}

/// El modelo y el esfuerzo que muestra la vista, para la Invocación que la atiende.
pub fn pin(app: &AppHandle) -> (String, String) {
    let config = current_config(app);
    with(app, |c| c.pin(config.as_deref()))
}

#[tauri::command]
pub fn chat_state(app: AppHandle) -> State {
    let ttl = settings::get(&app).chat_ttl();
    let config = current_config(&app);
    with(&app, |c| {
        c.expire(ttl);
        c.state(config.as_deref())
    })
}

/// Consultar la vigencia no altera el chat oculto.
pub fn active(app: &AppHandle) -> bool {
    let ttl = settings::get(app).chat_ttl();
    with(app, |c| c.last.is_some_and(|last| last.elapsed() <= ttl))
}

pub fn resume(app: &AppHandle) -> Resume {
    let ttl = settings::get(app).chat_ttl();
    let config = current_config(app);
    with(app, |c| {
        c.expire(ttl);
        let mut history = c.messages.clone();
        if history.last().is_some_and(|m| m.role == Role::User) {
            history.pop();
        }
        Resume {
            model: c.model(config.as_deref()),
            effort: c.effort(config.as_deref()).into(),
            output: if c.copy { Output::Copy } else { Output::Paste },
            history,
            input: c.input.clone(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(c: &Chat, config: &Config) -> (String, Option<String>) {
        let s = c.state(Some(config));
        (s.model_id, s.effort)
    }

    #[test]
    fn un_chat_sin_tocar_sigue_los_predeterminados_hasta_su_primer_mensaje() {
        let parse = |src| Config::parse(src).unwrap();
        let low = parse("default_effort = \"low\"");
        let high = parse("default_model = \"claude-opus-5-6\"\ndefault_effort = \"high\"");
        let is = |model: &str, effort: &str| (model.to_string(), Some(effort.to_string()));
        let mut chat = Chat::default();
        assert_eq!(shown(&chat, &parse("")), is("claude-haiku-5-5", "medium"));
        assert_eq!(shown(&chat, &low), is("claude-haiku-5-5", "low"));
        assert_eq!(shown(&chat, &high), is("claude-opus-5-6", "high"));
        // Lo que recibe la Invocación es lo que muestra, y ya no cambia con Ajustes.
        let sent = chat.pin(Some(&high));
        assert_eq!(sent, ("claude-opus-5-6".into(), "high".into()));
        assert_eq!(shown(&chat, &low), is("claude-opus-5-6", "high"));
    }
}
