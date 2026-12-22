//! Sin actividad durante `chat_ttl_min` se limpia al abrirla, sin temporizador. El historial
//! que se envía al modelo sale de aquí al retomarla; mientras la Invocación vive, lo mantiene
//! ella.

use super::{current_config, settings};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use zapdos_core::config::{Command, Output};
use zapdos_core::llm::{Message, NO_KEY, Role};
use zapdos_core::models::{self, Model};

const NEW_CHAT: &str = "Nuevo chat";

#[derive(Default)]
pub struct Store(Mutex<Chat>);

#[derive(Default)]
struct Chat {
    /// Vacío: un chat nuevo.
    title: String,
    /// Id del modelo; vacío: el predeterminado.
    model: String,
    effort: Option<String>,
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
    /// El modelo vigente y su esfuerzo (`None`: el que trae el modelo).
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
    pub effort: Option<String>,
    pub output: Output,
    pub history: Vec<Message>,
    pub input: Option<String>,
}

impl Chat {
    fn model(&self, app: &AppHandle) -> &'static Model {
        models::find(&self.model)
            .or_else(|| current_config(app).map(|c| c.registry_default()))
            .unwrap_or_else(|| models::current().default_model())
    }

    fn expire(&mut self, ttl: std::time::Duration) {
        if self.last.is_some_and(|t| t.elapsed() > ttl) {
            *self = Chat::default();
        }
    }

    fn state(&self, app: &AppHandle) -> State {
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
        let model = self.model(app);
        State {
            title: match self.title.is_empty() {
                true => NEW_CHAT.into(),
                false => self.title.clone(),
            },
            model: model.name.into(),
            model_id: model.id.into(),
            effort: model.effort(self.effort.as_deref()).map(String::from),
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
    let state = with(app, |c| c.state(app));
    let _ = app.emit_to("main", "chat://state", state);
}

pub fn start(app: &AppHandle, command: &Command) {
    with(app, |c| {
        *c = Chat {
            title: command.title.clone(),
            model: command.registry_model().id.into(),
            effort: command.effort().map(String::from),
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
                model: c.model.clone(),
                effort: c.effort.clone(),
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

/// `effort`: `None` deja el del modelo.
pub fn configure(app: &AppHandle, model: &str, effort: Option<&str>) -> Result<(), String> {
    let found = models::find(model).ok_or_else(|| format!("modelo desconocido: {model}"))?;
    if effort.is_some_and(|e| !found.efforts.contains(&e)) {
        return Err(format!("{} no admite ese esfuerzo", found.name));
    }
    with(app, |c| {
        c.model = found.id.into();
        c.effort = effort.map(String::from);
    });
    emit(app);
    Ok(())
}

#[tauri::command]
pub fn chat_state(app: AppHandle) -> State {
    let ttl = settings::get(&app).chat_ttl();
    with(&app, |c| {
        c.expire(ttl);
        c.state(&app)
    })
}

/// Consultar la vigencia no altera el chat oculto.
pub fn active(app: &AppHandle) -> bool {
    let ttl = settings::get(app).chat_ttl();
    with(app, |c| c.last.is_some_and(|last| last.elapsed() <= ttl))
}

pub fn resume(app: &AppHandle) -> Resume {
    let ttl = settings::get(app).chat_ttl();
    with(app, |c| {
        c.expire(ttl);
        let mut history = c.messages.clone();
        if history.last().is_some_and(|m| m.role == Role::User) {
            history.pop();
        }
        Resume {
            model: c.model(app),
            effort: c.effort.clone(),
            output: if c.copy { Output::Copy } else { Output::Paste },
            history,
            input: c.input.clone(),
        }
    })
}
