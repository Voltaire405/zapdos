use crate::config::{Command, Inputs, Marker, Output};
use crate::llm::{ChatRequest, Image, LlmProvider, Message, Role};
use crate::models::{self, Registry};
use crate::paste::{self, Pasting, Payload, RestoreGuard, protected};
use crate::ports::*;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const MODIFIER_TIMEOUT: Duration = Duration::from_millis(500);
pub const COPY_POLL: Duration = Duration::from_millis(10);
pub const COPY_TIMEOUT: Duration = Duration::from_millis(300);
pub const FOCUS_TIMEOUT: Duration = Duration::from_millis(300);
pub const FOCUS_POLL: Duration = Duration::from_millis(20);

/// Procesos del sistema que piden credenciales o confirman algo sensible: Zapdos nunca
/// captura ni pega sobre ellos.
pub const PROTECTED_APPS: [&str; 4] = [
    "com.apple.SecurityAgent",
    "com.apple.coreservices.uiagent",
    "com.apple.loginwindow",
    "com.apple.UserNotificationCenter",
];

pub struct Ports<'a> {
    pub focus: &'a dyn FocusTracker,
    pub selection: &'a dyn SelectionReader,
    pub clipboard: &'a dyn ClipboardStore,
    pub keyboard: &'a dyn KeyboardSimulator,
    pub cache: &'a StrategyCache,
}

/// Bundle ids en los que AX falló y la copia simulada funcionó: en ellos no se repite AX.
/// Solo en memoria; `new` es `const` para poder vivir en un `static` toda la sesión.
#[derive(Default)]
pub struct StrategyCache(Mutex<BTreeSet<String>>);

impl StrategyCache {
    pub const fn new() -> Self {
        StrategyCache(Mutex::new(BTreeSet::new()))
    }

    fn copy_only(&self, bundle_id: Option<&str>) -> bool {
        bundle_id.is_some_and(|b| self.0.lock().unwrap().contains(b))
    }

    fn remember_copy(&self, bundle_id: Option<&str>) {
        if let Some(b) = bundle_id {
            self.0.lock().unwrap().insert(b.to_string());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStrategy {
    Ax,
    SimulatedCopy,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Outcome {
    Pasted,
    #[default]
    NoDestination,
    Protected,
    Empty(Marker),
    /// El modelo del comando se retiró sin sucesor: el aviso. No se leyó ni se envió nada.
    ModelUnavailable(String),
    LlmFailed(String),
    Cancelled,
    ClipboardWriteFailed,
    PasteFailed,
    Copied,
    CopiedFocusLost,
    /// Copiado en vez de pegado para que ⌘V no saliera como otra combinación.
    CopiedModifiersHeld,
    InputCopied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// La acción primaria del comando (`output`).
    Primary,
    Cancel,
    /// Pega aunque `output = "copy"`.
    Paste,
    /// Sin restaurar el clipboard anterior.
    CopyResponse,
    CopyInput,
    Retry,
    /// La vista se reabrió sobre el resultado: el destino pasa a ser la app activa justo
    /// antes de reabrir. La Invocación sigue esperando otra acción.
    Retarget(Destination),
    Send(String),
    NewChat,
    /// `model`, ya validado contra el registro.
    Configure {
        model: String,
        effort: String,
    },
}

pub trait Ui {
    fn show(&mut self);
    fn delta(&mut self, text: &str);
    /// Si es `Primary` con pegado, la ventana ya debe estar oculta al volver.
    fn decide(&mut self) -> Action;
    /// Antes de pegar: oculta la ventana y dice si soltó el teclado. El destino sigue al
    /// frente mientras Zapdos lo tiene, así que la app activa no basta para saberlo.
    fn yield_keyboard(&mut self) -> bool {
        true
    }
    /// El historial cambió: con el mensaje del usuario al empezar un turno (la respuesta
    /// viene en streaming) y completo al terminarlo.
    fn messages(&mut self, _messages: &[Message]) {}
    /// La conversación sigue abierta.
    fn error(&mut self, _message: &str) {}
    fn input(&mut self, _input: &str) {}
    /// Lo que vigila el proveedor en lugar de la cancelación: «Detener» lo levanta para
    /// cortar la respuesta sin cerrar la conversación, y quien cancela también.
    fn stop(&self) -> Option<Arc<AtomicBool>> {
        None
    }
    /// La respuesta se detuvo: lo recibido queda como respuesta.
    fn stopped(&mut self) {}
}

pub const IMAGE_ONLY_PROMPT: &str = "(imagen del clipboard)";

/// Detenida antes de recibir nada.
pub const STOPPED: &str = "Respuesta cancelada.";

/// Nunca contiene el texto.
#[derive(Debug, Default)]
pub struct Report {
    pub bundle_id: Option<String>,
    pub strategy: Option<ReadStrategy>,
    pub capture: Duration,
    pub paste: Option<Duration>,
    pub modifiers_released: Option<bool>,
    pub stages: Vec<(&'static str, Duration)>,
    pub outcome: Outcome,
    pub markers: Vec<Marker>,
    pub llm: Option<Duration>,
    /// La estrategia salió de la caché: no se intentó AX.
    pub cached: bool,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let strategy = match self.strategy {
            Some(ReadStrategy::Ax) => "ax",
            Some(ReadStrategy::SimulatedCopy) => "copia_simulada",
            None => "-",
        };
        write!(
            f,
            "app={} estrategia={} captura_ms={:.1} pegado_ms={} modificadores_sueltos={} resultado={:?}",
            self.bundle_id.as_deref().unwrap_or("-"),
            strategy,
            self.capture.as_secs_f64() * 1e3,
            self.paste
                .map_or("-".into(), |d| format!("{:.1}", d.as_secs_f64() * 1e3)),
            self.modifiers_released
                .map_or("-".into(), |b| b.to_string()),
            self.outcome,
        )?;
        for (i, (name, d)) in self.stages.iter().enumerate() {
            let sep = if i == 0 { " etapas=" } else { "," };
            write!(f, "{sep}{name}:{:.1}", d.as_secs_f64() * 1e3)?;
        }
        for (i, m) in self.markers.iter().enumerate() {
            let sep = if i == 0 { " marcadores=" } else { "," };
            match m {
                Marker::Argument(_) => write!(f, "{sep}Argument")?,
                m => write!(f, "{sep}{m:?}")?,
            }
        }
        if let Some(d) = self.llm {
            write!(f, " llm_ms={:.1}", d.as_secs_f64() * 1e3)?;
        }
        if self.cached {
            write!(f, " cache=copia_simulada")?;
        }
        Ok(())
    }
}

/// Retardo por defecto entre el ⌘V y la restauración del clipboard (rango útil: 200–400 ms).
pub const RESTORE_DELAY: Duration = Duration::from_millis(300);

/// Detecta la copia por el `change_token`, no por el contenido.
fn read_by_copy(p: &Ports, report: &mut Report) -> Option<String> {
    let before = p.clipboard.change_token();
    let t = Instant::now();
    let released = p.keyboard.wait_modifiers_released(MODIFIER_TIMEOUT);
    report.modifiers_released = Some(released);
    report.stages.push(("espera_mods", t.elapsed()));
    // Con Shift aún pulsado, ⌘C saldría como ⌘⇧C: sin selección antes que otro atajo.
    if !released || !p.keyboard.copy() {
        return None;
    }
    let start = Instant::now();
    while p.clipboard.change_token() == before {
        if start.elapsed() >= COPY_TIMEOUT {
            report.stages.push(("copia", start.elapsed()));
            return None;
        }
        thread::sleep(COPY_POLL);
    }
    report.stages.push(("copia", start.elapsed()));
    p.clipboard.read_text().filter(|s| !s.is_empty())
}

struct Captured<'a> {
    destination: Destination,
    restore: RestoreGuard<'a>,
    selection: Option<String>,
    clipboard: Option<String>,
    image: Option<Vec<u8>>,
}

/// El guard restaura el clipboard en cualquier salida posterior si la copia simulada lo pisó.
fn capture<'a>(p: &Ports<'a>, report: &mut Report, wants: &[Marker]) -> Option<Captured<'a>> {
    let start = Instant::now();
    let destination = p.focus.capture();
    report.bundle_id = destination.as_ref().and_then(|d| d.bundle_id.clone());
    let Some(destination) = destination else {
        report.capture = start.elapsed();
        return None;
    };
    // Antes de leer nada: sobre un destino protegido no se lee ni se escribe nada.
    if protected(p, &destination) {
        report.outcome = Outcome::Protected;
        report.capture = start.elapsed();
        return None;
    }
    let mut captured = Captured {
        destination,
        restore: RestoreGuard {
            clipboard: p.clipboard,
            snapshot: None,
            delay: Duration::ZERO,
        },
        selection: None,
        clipboard: None,
        image: None,
    };
    read_texts(p, report, &mut captured, wants, &mut || true);
    report.capture = start.elapsed();
    Some(captured)
}

/// `before_copy` corre justo antes de la copia simulada; `false` = no copiar.
fn read_texts(
    p: &Ports,
    report: &mut Report,
    captured: &mut Captured,
    wants: &[Marker],
    before_copy: &mut dyn FnMut() -> bool,
) {
    // El texto del clipboard se lee antes de que lo pise el ⌘C simulado.
    if wants.contains(&Marker::Clipboard) {
        captured.clipboard = p.clipboard.read_text();
        captured.image = p.clipboard.read_image();
    }
    if wants.contains(&Marker::Selection) {
        let Captured {
            destination,
            restore,
            ..
        } = captured;
        captured.selection = read_selection(p, report, destination, restore, before_copy);
    }
}

/// El snapshot del clipboard, que el guard restaura, solo se toma si hay copia simulada.
fn read_selection(
    p: &Ports,
    report: &mut Report,
    destination: &Destination,
    restore: &mut RestoreGuard,
    before_copy: &mut dyn FnMut() -> bool,
) -> Option<String> {
    let bundle_id = destination.bundle_id.as_deref();
    report.cached = p.cache.copy_only(bundle_id);
    if !report.cached {
        let t = Instant::now();
        let ax = p.selection.read(destination).filter(|s| !s.is_empty());
        report.stages.push(("ax", t.elapsed()));
        if ax.is_some() {
            report.strategy = Some(ReadStrategy::Ax);
            return ax;
        }
    }
    if !before_copy() {
        return None;
    }
    let t = Instant::now();
    restore.snapshot = Some(p.clipboard.snapshot());
    report.stages.push(("snapshot", t.elapsed()));
    let text = read_by_copy(p, report)?;
    p.cache.remember_copy(bundle_id);
    report.strategy = Some(ReadStrategy::SimulatedCopy);
    Some(text)
}

impl Report {
    /// Los tiempos, solo si se llegó a medirlos.
    fn pasted(&mut self, pasting: Pasting) -> Outcome {
        if pasting.modifiers_released.is_some() {
            self.modifiers_released = pasting.modifiers_released;
        }
        self.paste = pasting.elapsed.or(self.paste);
        pasting.outcome
    }
}

pub fn invoke(
    p: &Ports,
    command: &Command,
    llm: &dyn LlmProvider,
    cancel: &AtomicBool,
    restore_delay: Duration,
    ui: &mut dyn Ui,
) -> Report {
    match Launch::begin_command(p, command) {
        Ok(launch) => launch.run(command, HashMap::new(), llm, cancel, restore_delay, ui),
        Err(report) => *report,
    }
}

/// Antes de leer la selección o el clipboard.
fn check_model(command: &Command, mut report: Report) -> Result<Report, Box<Report>> {
    let model = command.registry_model();
    if model.available {
        return Ok(report);
    }
    report.outcome = Outcome::ModelUnavailable(model.unavailable_message());
    Err(Box::new(report))
}

/// Soltarla sin `run` restaura el clipboard.
pub struct Launch<'a> {
    ports: &'a Ports<'a>,
    report: Report,
    captured: Captured<'a>,
    pub inputs: Inputs,
    read: Vec<Marker>,
}

impl<'a> Launch<'a> {
    pub fn begin(p: &'a Ports<'a>, wants: &[Marker]) -> Result<Launch<'a>, Box<Report>> {
        let mut report = Report::default();
        let Some(mut captured) = capture(p, &mut report, wants) else {
            return Err(Box::new(report));
        };
        let inputs = Inputs {
            selection: captured.selection.take(),
            clipboard: captured.clipboard.take(),
            image: captured.image.take(),
            ..Inputs::default()
        };
        Ok(Launch {
            ports: p,
            report,
            captured,
            inputs,
            read: wants.to_vec(),
        })
    }

    pub fn begin_command(p: &'a Ports<'a>, command: &Command) -> Result<Launch<'a>, Box<Report>> {
        check_model(command, Report::default())?;
        Launch::begin(p, &command.reads(None))
    }

    /// `hide` oculta la ventana y devuelve el teclado al destino antes de la copia simulada
    /// (`false` = no copiar). `pick`: la fuente elegida para los `{selection|clipboard}`.
    pub fn read(
        mut self,
        command: &Command,
        pick: Option<&Marker>,
        hide: &mut dyn FnMut() -> bool,
    ) -> Result<Launch<'a>, Box<Report>> {
        self.report = check_model(command, self.report)?;
        self.inputs.pick = pick.cloned();
        let wants: Vec<Marker> = (command.reads(pick).into_iter())
            .filter(|m| !self.read.contains(m))
            .collect();
        if wants.is_empty() {
            return Ok(self);
        }
        let p = self.ports;
        // El foco pudo caer en una contraseña mientras se elegía.
        if protected(p, &self.captured.destination) {
            self.report.outcome = Outcome::Protected;
            return Err(Box::new(self.report));
        }
        let start = Instant::now();
        read_texts(p, &mut self.report, &mut self.captured, &wants, hide);
        self.report.capture += start.elapsed();
        self.inputs.selection = self.inputs.selection.or(self.captured.selection.take());
        self.inputs.clipboard = self.inputs.clipboard.or(self.captured.clipboard.take());
        self.inputs.image = self.inputs.image.or(self.captured.image.take());
        self.read.extend(wants);
        Ok(self)
    }

    pub fn destination(&self) -> &Destination {
        &self.captured.destination
    }

    /// Sin vista de resultado: la usa el spike.
    pub fn replace_selection(
        self,
        transform: impl FnOnce(String) -> String,
        restore_delay: Duration,
    ) -> Report {
        let Launch {
            ports: p,
            mut report,
            mut captured,
            inputs,
            ..
        } = self;
        report.outcome = match inputs.selection {
            Some(text) => {
                // El snapshot de antes de la copia simulada; sin ella, el de antes de pegar.
                let payload = Payload::Result {
                    text: &transform(text),
                    restore: captured.restore.snapshot.take(),
                    delay: restore_delay,
                };
                let pasting =
                    paste::to_destination(p, &captured.destination, payload, &mut || true);
                report.pasted(pasting)
            }
            None => Outcome::Empty(Marker::Selection),
        };
        report
    }

    pub fn run(
        self,
        command: &Command,
        arguments: HashMap<String, String>,
        llm: &dyn LlmProvider,
        cancel: &AtomicBool,
        restore_delay: Duration,
        ui: &mut dyn Ui,
    ) -> Report {
        let Launch {
            ports: p,
            mut report,
            captured,
            mut inputs,
            ..
        } = self;
        inputs.arguments = arguments;
        let Captured {
            destination,
            restore,
            ..
        } = captured;
        // La entrada ya está en memoria: el clipboard vuelve a ser del usuario mientras el
        // resultado espera (puede quedar pendiente minutos).
        drop(restore);
        report.markers = command.resolved(inputs.pick.as_ref());
        let prompt = match command.render_prompt(&inputs) {
            Ok(prompt) => prompt,
            Err(marker) => {
                report.outcome = Outcome::Empty(marker);
                return report;
            }
        };
        let values: Vec<&str> = (report.markers.iter())
            .filter_map(|m| inputs.get(m))
            .collect();
        let input = match values.is_empty() {
            true => prompt.clone(),
            false => values.join("\n\n"),
        };
        let session = Session {
            model: command.registry_model().id,
            effort: command.chosen_effort(),
            strip_code_fence: command.strip_code_fence,
            output: command.output,
            registry: models::current,
        };
        // Leída para una fuente que el usuario no eligió, no se envía.
        let image = (inputs.image).filter(|_| report.markers.contains(&Marker::Clipboard));
        // Un mensaje vacío sería una burbuja vacía en la vista y, en un chat reabierto (ya sin
        // la imagen), un 400 de la API.
        let prompt = match image.is_some() && prompt.trim().is_empty() {
            true => IMAGE_ONLY_PROMPT.to_string(),
            false => prompt,
        };
        let mut chat = Conversation::new(p, report, destination, &session, restore_delay);
        chat.input = Some(input);
        chat.image = image.map(Image::optimized);
        chat.converse(Some(prompt), llm, cancel, ui)
    }

    /// `input`: lo que copia «Copiar entrada», el de la Invocación que originó el chat.
    #[allow(clippy::too_many_arguments)]
    pub fn chat(
        self,
        session: &Session,
        history: Vec<Message>,
        input: Option<String>,
        llm: &dyn LlmProvider,
        cancel: &AtomicBool,
        restore_delay: Duration,
        ui: &mut dyn Ui,
    ) -> Report {
        let Launch {
            ports: p,
            report,
            captured,
            ..
        } = self;
        let Captured {
            destination,
            restore,
            ..
        } = captured;
        drop(restore);
        let mut chat = Conversation::new(p, report, destination, session, restore_delay);
        chat.history = history;
        chat.input = input;
        chat.open = true;
        chat.converse(None, llm, cancel, ui)
    }
}

pub struct Session<'a> {
    pub model: &'a str,
    /// El elegido; cada turno usa el más cercano que admite el modelo (`Model::effort`).
    pub effort: &'a str,
    pub strip_code_fence: bool,
    pub output: Output,
    /// Se consulta en cada turno: el Registro de modelos cambia con el chat abierto.
    pub registry: fn() -> &'static Registry,
}

struct Conversation<'a, 'p> {
    p: &'a Ports<'p>,
    session: &'a Session<'a>,
    /// El modelo y el esfuerzo vigentes: los de `session` hasta que el usuario los cambia.
    model: String,
    effort: String,
    report: Report,
    destination: Destination,
    restore_delay: Duration,
    history: Vec<Message>,
    input: Option<String>,
    /// Acompaña al primer mensaje del usuario en cada turno.
    // ponytail: no está en `Message`, así que un chat reabierto desde el historial la pierde.
    image: Option<Image>,
    /// Un error del proveedor no la termina: el usuario puede reintentar o seguir escribiendo.
    /// Una Invocación de comando solo se abre tras su primera respuesta.
    open: bool,
}

impl<'a, 'p> Conversation<'a, 'p> {
    fn new(
        p: &'a Ports<'p>,
        report: Report,
        destination: Destination,
        session: &'a Session<'a>,
        restore_delay: Duration,
    ) -> Self {
        Conversation {
            p,
            session,
            model: session.model.into(),
            effort: session.effort.into(),
            report,
            destination,
            restore_delay,
            history: vec![],
            input: None,
            image: None,
            open: false,
        }
    }

    fn last_response(&self) -> Option<String> {
        let last = self.history.last()?;
        (last.role == Role::Assistant).then(|| last.content.clone())
    }

    /// En `Err`, el historial no cambia.
    fn turn(
        &mut self,
        prompt: &str,
        llm: &dyn LlmProvider,
        cancel: &AtomicBool,
        ui: &mut dyn Ui,
    ) -> Result<String, Outcome> {
        let mut shown = self.history.clone();
        shown.push(Message::user(prompt));
        ui.messages(&shown);
        let (mut model, mut effort) = (self.model.as_str(), Some(self.effort.as_str()));
        if let Some(m) = (self.session.registry)().find(model) {
            if !m.available {
                ui.show();
                return Err(Outcome::LlmFailed(m.unavailable_message()));
            }
            (model, effort) = (m.id, m.effort(&self.effort));
        }
        let request = ChatRequest {
            model,
            history: &self.history,
            prompt,
            effort,
            image: self.image.as_ref(),
        };
        let text = stream(self.session, &request, llm, cancel, ui, &mut self.report)?;
        shown.push(Message::assistant(&text));
        self.history = shown;
        ui.messages(&self.history);
        Ok(text)
    }

    /// Sin `first`, la conversación espera al primer mensaje del usuario.
    fn converse(
        mut self,
        first: Option<String>,
        llm: &dyn LlmProvider,
        cancel: &AtomicBool,
        ui: &mut dyn Ui,
    ) -> Report {
        let p = self.p;
        if let Some(input) = &self.input {
            ui.input(input);
        }
        let mut text = self.last_response();
        let mut pending = first;
        let mut failed: Option<String> = None;
        loop {
            if let Some(prompt) = pending.take() {
                match self.turn(&prompt, llm, cancel, ui) {
                    Ok(t) => {
                        text = Some(t);
                        failed = None;
                        self.open = true;
                    }
                    Err(outcome) => {
                        if !self.open || outcome == Outcome::Cancelled {
                            self.report.outcome = outcome;
                            return self.report;
                        }
                        if let Outcome::LlmFailed(e) = &outcome {
                            ui.error(e);
                        }
                        failed = Some(prompt);
                    }
                }
            }
            let action = ui.decide();
            if cancel.load(Ordering::Relaxed) {
                self.report.outcome = Outcome::Cancelled;
                return self.report;
            }
            self.report.outcome = match action {
                Action::Cancel => Outcome::Cancelled,
                Action::Retarget(d) => {
                    self.destination = d;
                    continue;
                }
                Action::Send(message) => {
                    let message = message.trim();
                    if !message.is_empty() {
                        pending = Some(message.to_string());
                    }
                    continue;
                }
                Action::Configure { model, effort } => {
                    (self.model, self.effort) = (model, effort);
                    continue;
                }
                Action::NewChat => {
                    self.history.clear();
                    (text, failed, self.input, self.image) = (None, None, None, None);
                    ui.messages(&[]);
                    continue;
                }
                Action::Retry => {
                    // Repite el último turno: el que falló o, si no, el contestado.
                    pending = failed.take().or_else(|| {
                        let answer = self.history.pop().filter(|m| m.role == Role::Assistant)?;
                        let question = self.history.pop();
                        text = None;
                        question.map(|q| q.content).or_else(|| {
                            self.history.push(answer);
                            None
                        })
                    });
                    continue;
                }
                Action::CopyInput => match &self.input {
                    Some(input) => copy(p, input, Outcome::InputCopied),
                    None => continue,
                },
                Action::CopyResponse => match &text {
                    Some(t) => copy(p, t, Outcome::Copied),
                    None => continue,
                },
                Action::Primary | Action::Paste => {
                    let Some(text_ok) = &text else { continue };
                    if action == Action::Primary && self.session.output == Output::Copy {
                        copy(p, text_ok, Outcome::Copied)
                    } else {
                        // El reabierto pudo apuntar a un diálogo, o el foco cayó en una contraseña.
                        let payload = Payload::Result {
                            text: text_ok,
                            restore: None,
                            delay: self.restore_delay,
                        };
                        let pasting =
                            paste::to_destination(p, &self.destination, payload, &mut || {
                                ui.yield_keyboard()
                            });
                        self.report.pasted(pasting)
                    }
                }
            };
            return self.report;
        }
    }
}

/// La cancelación manda aunque el adapter haya terminado.
fn stream(
    session: &Session,
    request: &ChatRequest,
    llm: &dyn LlmProvider,
    cancel: &AtomicBool,
    ui: &mut dyn Ui,
    report: &mut Report,
) -> Result<String, Outcome> {
    ui.show();
    let stop = ui.stop();
    // Un «Detener» que llegó con el turno anterior ya terminado no corta este.
    if let Some(stop) = &stop {
        stop.store(cancel.load(Ordering::Relaxed), Ordering::Relaxed);
    }
    let abort = stop.as_deref().unwrap_or(cancel);
    let start = Instant::now();
    // El adapter descarta lo recibido al cortarse; detenida, la respuesta es esto.
    let mut received = String::new();
    let result = llm.stream(request, abort, &mut |d| {
        received.push_str(d);
        ui.delta(d)
    });
    report.llm = Some(start.elapsed());
    if cancel.load(Ordering::Relaxed) {
        return Err(Outcome::Cancelled);
    }
    let result = match result {
        Err(_) if abort.load(Ordering::Relaxed) => match received.trim().is_empty() {
            true => Err(STOPPED.to_string()),
            false => {
                ui.stopped();
                Ok(received)
            }
        },
        r => r,
    };
    match result.map(|text| post_process(&text, session.strip_code_fence)) {
        Ok(text) if !text.is_empty() => Ok(text),
        Ok(_) => Err(Outcome::LlmFailed("respuesta vacía".into())),
        Err(e) => Err(Outcome::LlmFailed(e)),
    }
}

/// Copia sin marca transitoria: lo copiado se queda en el clipboard.
fn copy(p: &Ports, text: &str, ok: Outcome) -> Outcome {
    if p.clipboard.copy_text(text) {
        ok
    } else {
        Outcome::ClipboardWriteFailed
    }
}

fn post_process(text: &str, strip_code_fence: bool) -> String {
    let text = text.trim();
    let fenced = text
        .strip_prefix("```")
        .and_then(|t| t.strip_suffix("```"))
        // La primera línea es la apertura con el lenguaje opcional.
        .and_then(|t| t.split_once('\n'))
        .filter(|(lang, body)| !lang.contains('`') && !body.contains("```"));
    match fenced {
        Some((_, body)) if strip_code_fence => body.trim().to_string(),
        _ => text.to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::models::tests::{entry, registry};
    use std::cell::RefCell;
    use std::sync::atomic::Ordering;

    const TEXT: &str = "public.utf8-plain-text";
    pub(crate) const TRANSIENT: &str = "org.nspasteboard.TransientType";
    pub(crate) const DESTINATION: i32 = 42;
    const ZAPDOS: i32 = 99;

    pub(crate) fn original() -> ClipboardSnapshot {
        vec![
            vec![
                (TEXT.into(), b"original".to_vec()),
                ("public.rtf".into(), b"{\\rtf1 original}".to_vec()),
            ],
            vec![("public.png".into(), vec![0x89, b'P', b'N', b'G'])],
        ]
    }

    pub(crate) struct Fakes {
        pub(crate) selection: Option<String>,
        /// Lo que deja en el clipboard un ⌘C simulado; `None` = la app no copia nada.
        pub(crate) copied: Option<String>,
        pub(crate) clipboard: RefCell<ClipboardSnapshot>,
        pub(crate) token: RefCell<u64>,
        pub(crate) copies: RefCell<u32>,
        pub(crate) paste_ok: bool,
        /// La copia simulada escribe igual.
        pub(crate) write_ok: bool,
        pub(crate) pasted: RefCell<Vec<Option<String>>>,
        pub(crate) frontmost: RefCell<i32>,
        pub(crate) focus_returns: bool,
        pub(crate) ax_reads: RefCell<u32>,
        pub(crate) cache: StrategyCache,
        pub(crate) bundle_id: RefCell<&'static str>,
        pub(crate) secure_input: RefCell<bool>,
        pub(crate) modifiers_released: bool,
        pub(crate) clipboard_reads: RefCell<u32>,
        pub(crate) keyboard_yields: bool,
    }

    impl Fakes {
        pub(crate) fn with_selection(s: Option<&str>) -> Self {
            Fakes {
                selection: s.map(String::from),
                copied: None,
                clipboard: RefCell::new(original()),
                token: RefCell::new(7),
                copies: RefCell::new(0),
                paste_ok: true,
                write_ok: true,
                pasted: RefCell::new(vec![]),
                frontmost: RefCell::new(DESTINATION),
                focus_returns: true,
                ax_reads: RefCell::new(0),
                cache: StrategyCache::default(),
                bundle_id: RefCell::new("com.apple.TextEdit"),
                secure_input: RefCell::new(false),
                modifiers_released: true,
                clipboard_reads: RefCell::new(0),
                keyboard_yields: true,
            }
        }
    }

    impl Fakes {
        fn set_text(&self, text: &str) -> bool {
            *self.clipboard.borrow_mut() = vec![vec![(TEXT.into(), text.as_bytes().to_vec())]];
            *self.token.borrow_mut() += 1;
            true
        }
    }

    impl FocusTracker for Fakes {
        fn capture(&self) -> Option<Destination> {
            Some(Destination {
                bundle_id: Some(self.bundle_id.borrow().to_string()),
                pid: *self.frontmost.borrow(),
                name: None,
            })
        }
        fn restore(&self, destination: &Destination) -> bool {
            if self.focus_returns {
                *self.frontmost.borrow_mut() = destination.pid;
            }
            true
        }
        fn secure_input(&self) -> bool {
            *self.secure_input.borrow()
        }
    }
    impl SelectionReader for Fakes {
        fn read(&self, _: &Destination) -> Option<String> {
            *self.ax_reads.borrow_mut() += 1;
            self.selection.clone()
        }
    }
    impl ClipboardStore for Fakes {
        fn read_text(&self) -> Option<String> {
            *self.clipboard_reads.borrow_mut() += 1;
            let items = self.clipboard.borrow();
            let (_, bytes) = items.first()?.iter().find(|(t, _)| t == TEXT)?;
            String::from_utf8(bytes.clone()).ok()
        }
        /// Sin decodificar ni convertir a PNG.
        fn read_image(&self) -> Option<Vec<u8>> {
            crate::clipboard::image(&self.clipboard.borrow(), &|_| Some((1, 1)), &|_| None)
        }
        fn write_text(&self, text: &str) -> bool {
            let ok = self.write_ok && self.set_text(text);
            if ok {
                self.clipboard.borrow_mut()[0].push((TRANSIENT.into(), vec![]));
            }
            ok
        }
        fn copy_text(&self, text: &str) -> bool {
            self.write_ok && self.set_text(text)
        }
        fn snapshot(&self) -> ClipboardSnapshot {
            *self.clipboard_reads.borrow_mut() += 1;
            self.clipboard.borrow().clone()
        }
        fn restore(&self, snapshot: &ClipboardSnapshot) -> bool {
            *self.clipboard.borrow_mut() = snapshot.clone();
            *self.token.borrow_mut() += 1;
            true
        }
        fn change_token(&self) -> u64 {
            *self.token.borrow()
        }
    }
    impl KeyboardSimulator for Fakes {
        fn wait_modifiers_released(&self, _: Duration) -> bool {
            self.modifiers_released
        }
        fn paste(&self) -> bool {
            self.pasted.borrow_mut().push(self.read_text());
            self.paste_ok
        }
        fn copy(&self) -> bool {
            *self.copies.borrow_mut() += 1;
            if let Some(text) = &self.copied {
                self.set_text(text);
            }
            true
        }
    }

    fn run(f: &Fakes) -> Report {
        match Launch::begin(&ports(f), &[Marker::Selection]) {
            Ok(launch) => launch.replace_selection(|s| s.to_uppercase(), Duration::ZERO),
            Err(report) => *report,
        }
    }

    #[test]
    fn selection_por_ax_se_pega_en_mayusculas_y_se_restaura_el_clipboard() {
        let f = Fakes::with_selection(Some("hola, ñandú"));
        let e = run(&f);
        assert_eq!(*f.pasted.borrow(), [Some("HOLA, ÑANDÚ".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(*f.copies.borrow(), 0);
        assert_eq!(e.bundle_id.as_deref(), Some("com.apple.TextEdit"));
        assert_eq!(e.strategy, Some(ReadStrategy::Ax));
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn una_estrategia_fallida_no_se_reintenta_para_el_mismo_bundle_id() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("hola".into());
        let first = run(&f);
        assert_eq!(first.strategy, Some(ReadStrategy::SimulatedCopy));
        assert!(!first.to_string().contains("cache="));
        let second = run(&f);
        assert_eq!(*f.ax_reads.borrow(), 1);
        assert_eq!(second.strategy, Some(ReadStrategy::SimulatedCopy));
        assert_eq!(second.outcome, Outcome::Pasted);
        assert!(second.to_string().contains(" cache=copia_simulada"));
    }

    #[test]
    fn la_cache_de_una_app_no_afecta_a_otra() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("hola".into());
        run(&f);
        *f.bundle_id.borrow_mut() = "com.microsoft.VSCode";
        let other = run(&f);
        assert_eq!(*f.ax_reads.borrow(), 2);
        assert!(!other.to_string().contains("cache="));
    }

    #[test]
    fn sin_seleccion_no_se_cachea_nada_y_se_vuelve_a_intentar_ax() {
        let f = Fakes::with_selection(None);
        run(&f);
        run(&f);
        assert_eq!(*f.ax_reads.borrow(), 2);
    }

    #[test]
    fn si_falla_el_pegado_el_clipboard_se_restaura_igual() {
        let mut f = Fakes::with_selection(Some("hola"));
        f.paste_ok = false;
        let e = run(&f);
        assert_eq!(e.outcome, Outcome::PasteFailed);
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn copia_simulada_vacia_restaura_el_clipboard_sin_pegar() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some(String::new());
        let e = run(&f);
        assert_eq!(e.outcome, Outcome::Empty(Marker::Selection));
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn sin_ax_ni_copia_no_pega_ni_toca_el_clipboard() {
        for sel in [None, Some("")] {
            let f = Fakes::with_selection(sel);
            let e = run(&f);
            assert_eq!(*f.clipboard.borrow(), original());
            // Se intentó la copia simulada, pero el token no cambió.
            assert_eq!(*f.copies.borrow(), 1);
            assert!(f.pasted.borrow().is_empty());
            assert_eq!(e.strategy, None);
            assert_eq!(e.outcome, Outcome::Empty(Marker::Selection));
        }
    }

    #[test]
    fn ax_vacio_recurre_a_la_copia_simulada() {
        for sel in [None, Some("")] {
            let mut f = Fakes::with_selection(sel);
            f.copied = Some("desde chrome".into());
            let e = run(&f);
            assert_eq!(*f.copies.borrow(), 1);
            assert_eq!(*f.pasted.borrow(), [Some("DESDE CHROME".to_string())]);
            assert_eq!(*f.clipboard.borrow(), original());
            assert_eq!(e.strategy, Some(ReadStrategy::SimulatedCopy));
            assert_eq!(e.outcome, Outcome::Pasted);
        }
    }

    struct FakeLlm {
        reply: Result<&'static str, &'static str>,
        prompts: RefCell<Vec<String>>,
        images: RefCell<Vec<Option<Vec<u8>>>>,
        models: RefCell<Vec<(String, Option<String>)>>,
        /// El usuario cancela tras el primer delta; el fake no lo respeta y termina igual.
        cancel_mid_stream: bool,
    }

    impl FakeLlm {
        fn replying(reply: Result<&'static str, &'static str>) -> Self {
            FakeLlm {
                reply,
                prompts: RefCell::new(vec![]),
                images: RefCell::new(vec![]),
                models: RefCell::new(vec![]),
                cancel_mid_stream: false,
            }
        }
    }

    impl LlmProvider for FakeLlm {
        fn stream(
            &self,
            request: &ChatRequest,
            cancel: &AtomicBool,
            on_delta: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            self.prompts.borrow_mut().push(request.prompt.to_string());
            (self.images.borrow_mut()).push(request.image.map(|i| i.data.clone()));
            (self.models.borrow_mut())
                .push((request.model.to_string(), request.effort.map(String::from)));
            let text = self.reply.map_err(String::from)?;
            let (a, b) = text.split_at(text.len() / 2);
            on_delta(a);
            if self.cancel_mid_stream {
                cancel.store(true, Ordering::Relaxed);
            }
            on_delta(b);
            Ok(text.to_string())
        }
    }

    const PROMPT: &str = "Corrige: {selection}";

    fn command_with(prompt: &str, extra: &str) -> crate::config::Config {
        crate::config::Config::parse(&format!(
            "[[command]]\nid = \"fix\"\ntitle = \"Corregir\"\n{extra}\nprompt = {prompt:?}\n"
        ))
        .unwrap()
    }

    fn run_cmd(f: &Fakes, llm: &dyn LlmProvider, prompt: &str) -> (Report, Vec<String>) {
        run_cmd_with(f, llm, &command_with(prompt, ""))
    }

    fn run_cmd_with(
        f: &Fakes,
        llm: &dyn LlmProvider,
        config: &crate::config::Config,
    ) -> (Report, Vec<String>) {
        let (report, events) = invoke_ui(f, llm, config, vec![Action::Primary]);
        (report, deltas(&events))
    }

    fn deltas(events: &[String]) -> Vec<String> {
        events
            .iter()
            .filter_map(|e| e.strip_prefix("delta ").map(String::from))
            .collect()
    }

    #[test]
    fn comando_sobre_la_seleccion_pega_la_respuesta_del_llm_y_restaura_el_clipboard() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, deltas) = run_cmd(&f, &llm, PROMPT);
        assert_eq!(*llm.prompts.borrow(), ["Corrige: ola"]);
        assert_eq!(deltas, ["Ho", "la"]);
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.markers, [Marker::Selection]);
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn sin_seleccion_avisa_y_no_llama_al_proveedor_aunque_el_clipboard_tenga_texto() {
        for sel in [None, Some("")] {
            let f = Fakes::with_selection(sel);
            let llm = FakeLlm::replying(Ok("nunca"));
            let (e, events) = invoke_with(&f, &llm, "", Action::Primary);
            assert!(events.is_empty(), "no se muestra la vista");
            assert!(llm.prompts.borrow().is_empty());
            assert!(f.pasted.borrow().is_empty());
            assert_eq!(*f.clipboard.borrow(), original());
            assert_eq!(e.outcome, Outcome::Empty(Marker::Selection));
            assert_eq!(
                Marker::Selection.empty_message(),
                "No hay texto seleccionado"
            );
        }
    }

    #[test]
    fn un_comando_con_clipboard_no_lee_la_seleccion() {
        let f = Fakes::with_selection(Some("seleccionado"));
        let llm = FakeLlm::replying(Ok("ok"));
        let (e, _) = run_cmd(&f, &llm, "Resume: {clipboard}");
        assert_eq!(*llm.prompts.borrow(), ["Resume: original"]);
        assert_eq!(*f.ax_reads.borrow(), 0);
        assert_eq!(*f.copies.borrow(), 0);
        assert_eq!(e.strategy, None);
        assert_eq!(e.markers, [Marker::Clipboard]);
        assert!(e.to_string().contains(" marcadores=Clipboard"), "{e}");
    }

    #[test]
    fn un_comando_con_seleccion_por_ax_no_toca_el_clipboard() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "", Action::Cancel);
        assert_eq!(*llm.prompts.borrow(), ["Corrige: ola"]);
        assert_eq!(*f.clipboard_reads.borrow(), 0, "ni snapshot ni lectura");
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    #[test]
    fn un_prompt_sin_marcadores_se_envia_tal_cual_sin_leer_nada() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_ui(&f, &llm, &command_with("Di hola", ""), vec![Action::Cancel]);
        assert_eq!(*llm.prompts.borrow(), ["Di hola"]);
        assert_eq!(*f.ax_reads.borrow(), 0);
        assert_eq!(*f.clipboard_reads.borrow(), 0);
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    #[test]
    fn el_clipboard_de_la_plantilla_es_el_del_usuario_aunque_la_copia_simulada_lo_pise() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("desde chrome".into());
        let llm = FakeLlm::replying(Ok("ok"));
        let (e, _) = run_cmd(&f, &llm, "{selection} (clip={clipboard})");
        assert_eq!(*llm.prompts.borrow(), ["desde chrome (clip=original)"]);
        assert_eq!(e.strategy, Some(ReadStrategy::SimulatedCopy));
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn una_imagen_en_el_clipboard_va_con_el_prompt_y_sigue_en_cada_turno() {
        let f = Fakes::with_selection(Some("seleccionado"));
        let image = vec![original().remove(1)];
        *f.clipboard.borrow_mut() = image.clone();
        let llm = FakeLlm::replying(Ok("un gato"));
        let actions = vec![Action::Send("¿y el fondo?".into()), Action::Primary];
        let (e, _) = invoke_ui(
            &f,
            &llm,
            &command_with("Describe: {clipboard}", ""),
            actions,
        );
        assert_eq!(*llm.prompts.borrow(), ["Describe: ", "¿y el fondo?"]);
        let png = Some(vec![0x89, b'P', b'N', b'G']);
        assert_eq!(*llm.images.borrow(), [png.clone(), png]);
        assert_eq!(e.outcome, Outcome::Pasted);
        assert_eq!(*f.clipboard.borrow(), image);
    }

    #[test]
    fn una_imagen_sin_texto_alrededor_no_deja_un_mensaje_vacio() {
        let f = Fakes::with_selection(None);
        *f.clipboard.borrow_mut() = vec![original().remove(1)];
        let llm = FakeLlm::replying(Ok("un gato"));
        run_cmd(&f, &llm, " {clipboard} ");
        assert_eq!(*llm.prompts.borrow(), [IMAGE_ONLY_PROMPT]);
        assert!(llm.images.borrow()[0].is_some());
    }

    #[test]
    fn sin_texto_ni_imagen_en_el_clipboard_avisa_y_no_llama_al_proveedor() {
        let f = Fakes::with_selection(Some("seleccionado"));
        *f.clipboard.borrow_mut() = vec![];
        let llm = FakeLlm::replying(Ok("nunca"));
        let (e, events) = run_cmd(&f, &llm, "{clipboard}");
        assert!(events.is_empty());
        assert!(llm.prompts.borrow().is_empty());
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(e.outcome, Outcome::Empty(Marker::Clipboard));
        assert_eq!(
            Marker::Clipboard.empty_message(),
            "El clipboard no tiene texto ni imagen"
        );
    }

    #[test]
    fn la_imagen_no_se_envia_si_el_comando_no_usa_el_clipboard() {
        let f = Fakes::with_selection(Some("ola"));
        *f.clipboard.borrow_mut() = vec![original().remove(1)];
        let llm = FakeLlm::replying(Ok("Hola"));
        run_cmd(&f, &llm, PROMPT);
        assert_eq!(*llm.images.borrow(), [None]);
    }

    #[test]
    fn error_del_llm_no_pega_y_restaura_el_clipboard() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("texto".into());
        let llm = FakeLlm::replying(Err("HTTP 500"));
        let (e, _) = run_cmd(&f, &llm, PROMPT);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::LlmFailed("HTTP 500".into()));
    }

    #[test]
    fn de_extremo_a_extremo_contra_un_servidor_anthropic_falso_con_el_esfuerzo_del_comando() {
        // Sin esfuerzo propio se envía el predeterminado.
        for (extra, effort) in [("effort = \"low\"", "low"), ("", "medium")] {
            let (base_url, server) = crate::llm::fake_server::serve_once(
                "200 OK",
                include_str!("../fixtures/anthropic.sse"),
            );
            let config = command_with(PROMPT, &format!("model = \"claude-opus-5-5\"\n{extra}"));
            let llm = crate::llm::connect(&base_url, Some("k".into()), Default::default()).unwrap();
            let f = Fakes::with_selection(Some("hola nandu"));
            let (e, events) = invoke_ui(&f, &*llm, &config, vec![Action::Primary]);
            assert_eq!(
                deltas(&events),
                ["uno, dos, t", "res, cuatro, c", "inco, seis"]
            );
            assert_eq!(e.outcome, Outcome::Pasted);
            let body: serde_json::Value =
                serde_json::from_str(&server.join().unwrap().body).unwrap();
            assert_eq!(body["model"], "claude-opus-5-6");
            assert_eq!(body["messages"][0]["content"], "Corrige: hola nandu");
            assert_eq!(body["output_config"]["effort"], effort);
            assert!(body.get("temperature").is_none(), "{body}");
        }
    }

    #[test]
    fn el_primer_mensaje_de_un_chat_envia_el_modelo_y_el_esfuerzo_predeterminados() {
        for (src, effort) in [("", "medium"), ("default_effort = \"high\"", "high")] {
            let config = crate::config::Config::parse(src).unwrap();
            let (base_url, server) = crate::llm::fake_server::serve_once(
                "200 OK",
                include_str!("../fixtures/anthropic.sse"),
            );
            let llm = crate::llm::connect(&base_url, Some("k".into()), Default::default()).unwrap();
            let mut ui = ChatUi {
                actions: vec![Action::Send("hola".into())],
                ..ChatUi::default()
            };
            let defaults = (config.registry_default().id, config.default_effort());
            let f = Fakes::with_selection(None);
            chat_session(&f, &*llm, vec![], &mut ui, defaults, models::current);
            let body: serde_json::Value =
                serde_json::from_str(&server.join().unwrap().body).unwrap();
            assert_eq!(body["model"], "claude-haiku-5-5");
            assert_eq!(body["output_config"]["effort"], effort);
        }
    }

    #[test]
    fn la_linea_de_log_no_contiene_la_entrada_ni_el_resultado() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("ENTRADA-SECRETA".into());
        let (e, _) = run_cmd(&f, &FakeLlm::replying(Ok("RESULTADO-SECRETO")), PROMPT);
        assert_eq!(e.outcome, Outcome::Pasted);
        let line = e.to_string();
        for secret in ["ENTRADA-SECRETA", "RESULTADO-SECRETO", "original"] {
            assert!(!line.contains(secret), "{line}");
        }
    }

    #[test]
    fn cancelar_en_vuelo_no_pega_y_restaura_el_clipboard() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("texto".into());
        let mut llm = FakeLlm::replying(Ok("Hola"));
        llm.cancel_mid_stream = true;
        let (e, _) = run_cmd(&f, &llm, PROMPT);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    #[test]
    fn cualquier_fallo_restaura_el_clipboard_sin_pegar() {
        let cases: [(Result<&str, &str>, bool, bool, Outcome); 4] = [
            (
                Err("rate limit"),
                false,
                true,
                Outcome::LlmFailed("rate limit".into()),
            ),
            (
                Ok(" \n\t "),
                false,
                true,
                Outcome::LlmFailed("respuesta vacía".into()),
            ),
            (Ok("Hola"), true, true, Outcome::Cancelled),
            (Ok("Hola"), false, false, Outcome::ClipboardWriteFailed),
        ];
        for (reply, cancel, write_ok, outcome) in cases {
            // La selección sale de la copia simulada, que pisa el clipboard.
            let mut f = Fakes::with_selection(None);
            f.copied = Some("texto".into());
            f.write_ok = write_ok;
            let mut llm = FakeLlm::replying(reply);
            llm.cancel_mid_stream = cancel;
            let (e, _) = run_cmd(&f, &llm, PROMPT);
            assert!(f.pasted.borrow().is_empty(), "{outcome:?}");
            assert_eq!(*f.clipboard.borrow(), original(), "{outcome:?}");
            assert_eq!(e.outcome, outcome);
        }
    }

    fn pasted_with(reply: &'static str, strip: bool) -> Option<String> {
        let f = Fakes::with_selection(Some("x"));
        let llm = FakeLlm::replying(Ok(reply));
        let extra = format!("strip_code_fence = {strip}");
        run_cmd_with(&f, &llm, &command_with(PROMPT, &extra));
        f.pasted.borrow_mut().pop().flatten()
    }

    #[test]
    fn el_resultado_se_pega_sin_espacios_sobrantes() {
        assert_eq!(
            pasted_with("\n  Hola, mundo \n\n", false).as_deref(),
            Some("Hola, mundo")
        );
    }

    #[test]
    fn strip_code_fence_quita_el_bloque_que_envuelve_todo_el_resultado() {
        let reply = "\n```rust\nfn main() {\n    x();\n}\n```\n";
        assert_eq!(
            pasted_with(reply, true).as_deref(),
            Some("fn main() {\n    x();\n}")
        );
        assert_eq!(pasted_with("```\nhola```", true).as_deref(), Some("hola"));
        // Sin la opción, el bloque se respeta.
        assert_eq!(
            pasted_with(reply, false).as_deref(),
            Some("```rust\nfn main() {\n    x();\n}\n```")
        );
        // Un bloque interior no es un envoltorio.
        let inner = "Usa:\n```\nls\n```\ny listo";
        assert_eq!(pasted_with(inner, true).as_deref(), Some(inner));
    }

    struct FakeUi<'a> {
        fakes: &'a Fakes,
        actions: Vec<Action>,
        events: Vec<String>,
    }

    impl Ui for FakeUi<'_> {
        fn show(&mut self) {
            self.events.push("show".into());
            *self.fakes.frontmost.borrow_mut() = ZAPDOS;
        }
        fn delta(&mut self, text: &str) {
            self.events.push(format!("delta {text}"));
        }
        fn decide(&mut self) -> Action {
            self.events.push("decide".into());
            match self.actions.is_empty() {
                true => Action::Cancel,
                false => self.actions.remove(0),
            }
        }
        fn yield_keyboard(&mut self) -> bool {
            self.fakes.keyboard_yields
        }
    }

    fn invoke_with(f: &Fakes, llm: &FakeLlm, extra: &str, action: Action) -> (Report, Vec<String>) {
        invoke_actions(f, llm, extra, vec![action])
    }

    fn invoke_actions(
        f: &Fakes,
        llm: &FakeLlm,
        extra: &str,
        actions: Vec<Action>,
    ) -> (Report, Vec<String>) {
        invoke_ui(f, llm, &command_with(PROMPT, extra), actions)
    }

    fn invoke_ui(
        f: &Fakes,
        llm: &dyn LlmProvider,
        config: &crate::config::Config,
        actions: Vec<Action>,
    ) -> (Report, Vec<String>) {
        let mut ui = FakeUi {
            fakes: f,
            actions,
            events: vec![],
        };
        let report = invoke(
            &ports(f),
            config.command("fix").unwrap(),
            llm,
            &AtomicBool::new(false),
            Duration::ZERO,
            &mut ui,
        );
        (report, ui.events)
    }

    #[test]
    fn enter_con_paste_devuelve_el_foco_al_destino_pega_y_restaura_el_clipboard() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, events) = invoke_with(&f, &llm, "", Action::Primary);
        assert_eq!(events, ["show", "delta Ho", "delta la", "decide"]);
        assert_eq!(*f.frontmost.borrow(), DESTINATION);
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn si_el_destino_no_recupera_el_foco_se_copia_y_no_se_pega() {
        let mut f = Fakes::with_selection(Some("ola"));
        f.focus_returns = false;
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "", Action::Primary);
        assert!(f.pasted.borrow().is_empty());
        // Copia normal, sin la marca transitoria, y sin restaurar el clipboard anterior.
        assert_eq!(
            *f.clipboard.borrow(),
            [vec![(TEXT.to_string(), b"Hola".to_vec())]]
        );
        assert_eq!(e.outcome, Outcome::CopiedFocusLost);
    }

    #[test]
    fn si_la_ventana_no_suelta_el_teclado_se_copia_y_no_se_pega() {
        // El panel no activa la app: el destino sigue al frente aunque Zapdos tenga el teclado.
        let mut f = Fakes::with_selection(Some("ola"));
        f.keyboard_yields = false;
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "", Action::Primary);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(
            *f.clipboard.borrow(),
            [vec![(TEXT.to_string(), b"Hola".to_vec())]]
        );
        assert_eq!(e.outcome, Outcome::CopiedFocusLost);
    }

    #[test]
    fn enter_con_output_copy_deja_el_resultado_en_el_clipboard_sin_pegar() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "output = \"copy\"", Action::Primary);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(
            *f.clipboard.borrow(),
            [vec![(TEXT.to_string(), b"Hola".to_vec())]]
        );
        assert_eq!(e.outcome, Outcome::Copied);
    }

    #[test]
    fn esc_sobre_el_resultado_no_pega_y_deja_el_clipboard_intacto() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("texto".into());
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "", Action::Cancel);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    #[test]
    fn esc_durante_el_stream_cancela_sin_pedir_accion() {
        let f = Fakes::with_selection(Some("ola"));
        let mut llm = FakeLlm::replying(Ok("Hola"));
        llm.cancel_mid_stream = true;
        let (e, events) = invoke_with(&f, &llm, "", Action::Primary);
        assert_eq!(events, ["show", "delta Ho", "delta la"]);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    fn user_copied(text: &str) -> ClipboardSnapshot {
        vec![vec![(TEXT.to_string(), text.as_bytes().to_vec())]]
    }

    #[test]
    fn copy_response_deja_el_resultado_en_el_clipboard_sin_restaurar_ni_pegar() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "", Action::CopyResponse);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), user_copied("Hola"));
        assert_eq!(e.outcome, Outcome::Copied);
    }

    #[test]
    fn copiar_la_entrada_deja_la_entrada_en_el_clipboard() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "", Action::CopyInput);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), user_copied("ola"));
        assert_eq!(e.outcome, Outcome::InputCopied);
    }

    #[test]
    fn paste_del_menu_pega_aunque_la_accion_primaria_sea_copiar() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "output = \"copy\"", Action::Paste);
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    pub(crate) fn ports(f: &Fakes) -> Ports<'_> {
        Ports {
            focus: f,
            selection: f,
            clipboard: f,
            keyboard: f,
            cache: &f.cache,
        }
    }

    /// Los eventos empiezan por los `hide` que pide la lectura y siguen con los de la vista.
    /// `reads`: lecturas (AX, clipboard, ⌘C) al ejecutar, antes de pegar.
    fn pick(f: &Fakes, llm: &FakeLlm, prompt: &str) -> (Report, Vec<String>) {
        pick_reads(f, llm, prompt).0
    }

    fn pick_reads(
        f: &Fakes,
        llm: &FakeLlm,
        prompt: &str,
    ) -> ((Report, Vec<String>), (u32, u32, u32)) {
        pick_source(f, llm, prompt, None)
    }

    fn pick_source(
        f: &Fakes,
        llm: &FakeLlm,
        prompt: &str,
        pick: Option<&Marker>,
    ) -> ((Report, Vec<String>), (u32, u32, u32)) {
        let p = ports(f);
        let launch = Launch::begin(&p, &[]).unwrap();
        let reads = || {
            let n = (*f.ax_reads.borrow(), *f.clipboard_reads.borrow());
            (n.0, n.1, *f.copies.borrow())
        };
        assert_eq!(reads(), (0, 0, 0), "abrir no llama a ningún lector");
        assert_eq!(launch.destination().pid, DESTINATION);
        let config = command_with(prompt, "");
        let cmd = config.command("fix").unwrap();
        let mut events = vec![];
        let read = launch.read(cmd, pick, &mut || {
            events.push(format!("hide copias={}", f.copies.borrow()));
            true
        });
        let launch = match read {
            Ok(launch) => launch,
            Err(report) => return ((*report, events), reads()),
        };
        let read = reads();
        let mut ui = FakeUi {
            fakes: f,
            actions: vec![Action::Primary],
            events,
        };
        let r = launch.run(
            cmd,
            HashMap::new(),
            llm,
            &AtomicBool::new(false),
            Duration::ZERO,
            &mut ui,
        );
        ((r, ui.events), read)
    }

    #[test]
    fn el_launcher_lee_la_seleccion_por_ax_al_ejecutar_sin_ocultarse_ni_copiar() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let ((e, events), reads) = pick_reads(&f, &llm, PROMPT);
        assert_eq!(reads, (1, 0, 0), "solo AX: ni clipboard ni ⌘C");
        assert_eq!(*llm.prompts.borrow(), ["Corrige: ola"]);
        assert_eq!(events, ["show", "delta Ho", "delta la", "decide"]);
        assert_eq!(*f.copies.borrow(), 0);
        assert_eq!(e.strategy, Some(ReadStrategy::Ax));
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn sin_ax_el_launcher_se_oculta_antes_de_la_copia_simulada_y_restaura_el_clipboard() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("ola".into());
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, events) = pick(&f, &llm, PROMPT);
        assert_eq!(events[..2], ["hide copias=0", "show"]);
        assert_eq!(*f.copies.borrow(), 1);
        assert_eq!(*llm.prompts.borrow(), ["Corrige: ola"]);
        assert_eq!(e.strategy, Some(ReadStrategy::SimulatedCopy));
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn con_la_copia_simulada_en_cache_el_launcher_tambien_se_oculta_antes() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("ola".into());
        f.cache.remember_copy(Some("com.apple.TextEdit"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, events) = pick(&f, &llm, PROMPT);
        assert_eq!(*f.ax_reads.borrow(), 0);
        assert_eq!(events[0], "hide copias=0");
        assert!(e.cached);
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn el_launcher_sin_texto_seleccionado_avisa_y_no_llama_al_proveedor() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("nunca"));
        let (e, events) = pick(&f, &llm, PROMPT);
        assert_eq!(events, ["hide copias=0"], "sin vista de resultado");
        assert!(llm.prompts.borrow().is_empty());
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.outcome, Outcome::Empty(Marker::Selection));
    }

    #[test]
    fn el_launcher_con_un_comando_de_clipboard_no_lee_la_seleccion() {
        let f = Fakes::with_selection(Some("seleccionado"));
        let llm = FakeLlm::replying(Ok("ok"));
        let ((e, events), reads) = pick_reads(&f, &llm, "Resume: {clipboard}");
        assert_eq!(*llm.prompts.borrow(), ["Resume: original"]);
        assert_eq!(reads, (0, 1, 0), "solo el clipboard");
        assert_eq!(events[0], "show");
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn si_al_ejecutar_el_destino_esta_protegido_el_launcher_no_lee_nada() {
        let mut f = Fakes::with_selection(Some("secreto"));
        f.copied = Some("secreto".into());
        let p = ports(&f);
        let launch = Launch::begin(&p, &[]).unwrap();
        *f.secure_input.borrow_mut() = true;
        let config = command_with(PROMPT, "");
        let read = launch.read(config.command("fix").unwrap(), None, &mut || true);
        assert_eq!(read.err().map(|r| r.outcome), Some(Outcome::Protected));
        assert_eq!((*f.ax_reads.borrow(), *f.copies.borrow()), (0, 0));
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn retry_repite_la_llamada_con_la_misma_entrada() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, events) = invoke_actions(&f, &llm, "", vec![Action::Retry, Action::Primary]);
        let prompts = llm.prompts.borrow();
        assert_eq!(prompts.len(), 2);
        assert_eq!(prompts[0], prompts[1]);
        assert_eq!(events.iter().filter(|e| *e == "show").count(), 2);
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn el_pendiente_reabierto_pega_en_la_app_activa_al_reabrir() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let other = Destination {
            bundle_id: None,
            pid: 7,
            name: None,
        };
        let (e, events) =
            invoke_actions(&f, &llm, "", vec![Action::Retarget(other), Action::Primary]);
        assert_eq!(events, ["show", "delta Ho", "delta la", "decide", "decide"]);
        assert_eq!(*f.frontmost.borrow(), 7);
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn lo_que_el_usuario_copia_con_el_resultado_pendiente_sobrevive_al_pegado() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("ola".into()); // copia simulada: pisa el clipboard durante la captura
        let llm = FakeLlm::replying(Ok("Hola"));
        let config = command_with(PROMPT, "");
        struct CopiesWhilePending<'a>(&'a Fakes);
        impl Ui for CopiesWhilePending<'_> {
            fn show(&mut self) {}
            fn delta(&mut self, _: &str) {}
            fn decide(&mut self) -> Action {
                // Mientras el resultado espera, el clipboard ya es el del usuario.
                assert_eq!(*self.0.clipboard.borrow(), original());
                self.0.copy_text("nuevo");
                Action::Primary
            }
        }
        let e = invoke(
            &ports(&f),
            config.command("fix").unwrap(),
            &llm,
            &AtomicBool::new(false),
            Duration::ZERO,
            &mut CopiesWhilePending(&f),
        );
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(*f.clipboard.borrow(), user_copied("nuevo"));
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    fn launch_with_arguments(
        f: &Fakes,
        llm: &FakeLlm,
        prompt: &str,
        args: &[(&str, &str)],
        action: Action,
    ) -> (Report, Vec<String>) {
        let p = ports(f);
        let config = command_with(prompt, "");
        let mut ui = FakeUi {
            fakes: f,
            actions: vec![action],
            events: vec![],
        };
        let cmd = config.command("fix").unwrap();
        let arguments = (args.iter())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let e = Launch::begin(&p, &[])
            .unwrap()
            .read(cmd, None, &mut || true)
            .unwrap()
            .run(
                cmd,
                arguments,
                llm,
                &AtomicBool::new(false),
                Duration::ZERO,
                &mut ui,
            );
        (e, ui.events)
    }

    const TWO_ARGUMENTS: &str = r#"Traduce al {argument name="idioma"} con tono {argument name="tono" default="neutro"}: {argument name="idioma"}"#;

    #[test]
    fn los_argumentos_escritos_en_el_launcher_sustituyen_a_sus_marcadores() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let args = [("idioma", "inglés"), ("tono", "formal")];
        let (e, _) = launch_with_arguments(&f, &llm, TWO_ARGUMENTS, &args, Action::Primary);
        assert_eq!(
            *llm.prompts.borrow(),
            ["Traduce al inglés con tono formal: inglés"]
        );
        assert_eq!(e.outcome, Outcome::Pasted);
        // Solo los argumentos: no se lee la selección.
        assert_eq!(*f.ax_reads.borrow(), 0);
        assert_eq!(*f.copies.borrow(), 0);
        // Vacío con `default`: se usa el `default`.
        let llm = FakeLlm::replying(Ok("Hola"));
        let args = [("idioma", "inglés"), ("tono", "")];
        launch_with_arguments(&f, &llm, TWO_ARGUMENTS, &args, Action::Primary);
        assert_eq!(
            *llm.prompts.borrow(),
            ["Traduce al inglés con tono neutro: inglés"]
        );
    }

    #[test]
    fn un_argumento_vacio_sin_default_impide_el_envio() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("nunca"));
        let (e, events) = launch_with_arguments(
            &f,
            &llm,
            TWO_ARGUMENTS,
            &[("tono", "formal")],
            Action::Primary,
        );
        let Outcome::Empty(Marker::Argument(a)) = &e.outcome else {
            panic!("{:?}", e.outcome);
        };
        assert_eq!(a.name, "idioma");
        assert!(llm.prompts.borrow().is_empty());
        assert!(events.is_empty(), "la vista no se abre: {events:?}");
        assert!(f.pasted.borrow().is_empty());
    }

    #[test]
    fn copiar_la_entrada_incluye_los_argumentos() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let args = [("idioma", "inglés"), ("tono", "formal")];
        let (e, _) = launch_with_arguments(&f, &llm, TWO_ARGUMENTS, &args, Action::CopyInput);
        assert_eq!(e.outcome, Outcome::InputCopied);
        assert_eq!(*f.clipboard.borrow(), user_copied("inglés\n\nformal"));
    }

    #[test]
    fn abrir_y_cerrar_el_launcher_sin_elegir_no_lee_ni_toca_nada() {
        let mut f = Fakes::with_selection(Some("ola"));
        f.copied = Some("ola".into());
        drop(Launch::begin(&ports(&f), &[]).unwrap());
        assert_eq!(*f.ax_reads.borrow(), 0);
        assert_eq!(*f.clipboard_reads.borrow(), 0);
        assert_eq!(*f.copies.borrow(), 0);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn un_dialogo_protegido_al_frente_no_se_captura_ni_se_toca_el_clipboard() {
        for bundle in PROTECTED_APPS {
            let mut f = Fakes::with_selection(Some("secreto"));
            f.copied = Some("secreto".into());
            *f.bundle_id.borrow_mut() = bundle;
            let llm = FakeLlm::replying(Ok("nunca"));
            let (e, events) = invoke_with(&f, &llm, "", Action::Primary);
            assert_eq!(e.outcome, Outcome::Protected, "{bundle}");
            assert!(events.is_empty());
            assert_eq!(*f.ax_reads.borrow(), 0);
            assert_eq!(*f.copies.borrow(), 0);
            assert!(llm.prompts.borrow().is_empty());
            assert_eq!(*f.clipboard.borrow(), original());
        }
    }

    #[test]
    fn con_entrada_segura_activa_no_se_captura() {
        let f = Fakes::with_selection(Some("secreto"));
        *f.secure_input.borrow_mut() = true;
        let e = run(&f);
        assert_eq!(e.outcome, Outcome::Protected);
        assert_eq!(*f.ax_reads.borrow(), 0);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
    }

    struct SecureOnDecide<'a>(FakeUi<'a>);

    impl Ui for SecureOnDecide<'_> {
        fn show(&mut self) {
            self.0.show()
        }
        fn delta(&mut self, text: &str) {
            self.0.delta(text)
        }
        fn decide(&mut self) -> Action {
            *self.0.fakes.secure_input.borrow_mut() = true;
            self.0.decide()
        }
    }

    #[test]
    fn si_al_pegar_el_destino_esta_protegido_no_se_pega_ni_se_copia() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let config = command_with(PROMPT, "");
        let mut ui = SecureOnDecide(FakeUi {
            fakes: &f,
            actions: vec![Action::Primary],
            events: vec![],
        });
        let e = invoke(
            &ports(&f),
            config.command("fix").unwrap(),
            &llm,
            &AtomicBool::new(false),
            Duration::ZERO,
            &mut ui,
        );
        assert_eq!(e.outcome, Outcome::Protected);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn con_los_modificadores_pulsados_no_se_simula_la_copia() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some("hola".into());
        f.modifiers_released = false;
        let e = run(&f);
        assert_eq!(*f.copies.borrow(), 0);
        assert_eq!(e.outcome, Outcome::Empty(Marker::Selection));
        assert_eq!(e.modifiers_released, Some(false));
        assert!(e.to_string().contains("modificadores_sueltos=false"));
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn con_los_modificadores_pulsados_al_pegar_se_copia_y_no_se_pega() {
        let mut f = Fakes::with_selection(Some("ola"));
        f.modifiers_released = false;
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = invoke_with(&f, &llm, "", Action::Primary);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(
            *f.clipboard.borrow(),
            [vec![(TEXT.to_string(), b"Hola".to_vec())]]
        );
        assert_eq!(e.outcome, Outcome::CopiedModifiersHeld);
    }

    #[test]
    fn con_seleccion_o_clipboard_sin_elegir_vale_la_primera_y_no_se_lee_la_otra() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let ((e, _), reads) = pick_source(&f, &llm, "Corrige: {selection|clipboard}", None);
        assert_eq!(*llm.prompts.borrow(), ["Corrige: ola"]);
        // AX sí, clipboard no, ⌘C no.
        assert_eq!(reads, (1, 0, 0));
        assert_eq!(e.markers, [Marker::Selection]);
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn con_seleccion_o_clipboard_elegir_el_clipboard_no_lee_la_seleccion() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let pick = Marker::Clipboard;
        let ((e, _), reads) = pick_source(&f, &llm, "Corrige: {selection|clipboard}", Some(&pick));
        assert_eq!(*llm.prompts.borrow(), ["Corrige: original"]);
        assert_eq!((reads.0, reads.2), (0, 0), "ni AX ni ⌘C");
        assert_eq!(e.markers, [Marker::Clipboard]);
        assert!(e.to_string().contains(" marcadores=Clipboard"), "{e}");
    }

    #[test]
    fn la_fuente_elegida_vacia_avisa_con_su_mensaje_sin_probar_la_otra() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("nunca"));
        let ((e, _), _) = pick_source(&f, &llm, "{clipboard|selection}", None);
        // La primera es el clipboard (original): hay texto, se usa.
        assert_eq!(*llm.prompts.borrow(), ["original"]);
        assert_eq!(e.markers, [Marker::Clipboard]);
        let f = Fakes::with_selection(None);
        let ((e, _), _) = pick_source(&f, &llm, "{clipboard|selection}", Some(&Marker::Selection));
        assert_eq!(e.outcome, Outcome::Empty(Marker::Selection));
        assert_eq!(llm.prompts.borrow().len(), 1, "no se llamó al proveedor");
    }

    #[derive(Default)]
    struct ChatUi {
        actions: Vec<Action>,
        histories: Vec<Vec<(Role, String)>>,
        errors: Vec<String>,
        stop: Option<Arc<AtomicBool>>,
        stopped: usize,
    }

    impl Ui for ChatUi {
        fn show(&mut self) {}
        fn delta(&mut self, _: &str) {}
        fn stop(&self) -> Option<Arc<AtomicBool>> {
            self.stop.clone()
        }
        fn stopped(&mut self) {
            self.stopped += 1;
        }
        fn decide(&mut self) -> Action {
            match self.actions.is_empty() {
                true => Action::Cancel,
                false => self.actions.remove(0),
            }
        }
        fn messages(&mut self, messages: &[Message]) {
            self.histories.push(
                messages
                    .iter()
                    .map(|m| (m.role, m.content.clone()))
                    .collect(),
            );
        }
        fn error(&mut self, message: &str) {
            self.errors.push(message.into());
        }
    }

    fn chat_with(
        f: &Fakes,
        llm: &FakeLlm,
        history: Vec<Message>,
        actions: Vec<Action>,
    ) -> (Report, ChatUi) {
        let mut ui = ChatUi {
            actions,
            ..ChatUi::default()
        };
        (chat_on(f, llm, history, &mut ui), ui)
    }

    fn chat_on(f: &Fakes, llm: &dyn LlmProvider, history: Vec<Message>, ui: &mut ChatUi) -> Report {
        let haiku = ("claude-haiku-5-5", "medium");
        chat_session(f, llm, history, ui, haiku, models::current)
    }

    fn chat_session(
        f: &Fakes,
        llm: &dyn LlmProvider,
        history: Vec<Message>,
        ui: &mut ChatUi,
        (model, effort): (&str, &str),
        registry: fn() -> &'static Registry,
    ) -> Report {
        let p = ports(f);
        let launch = Launch::begin(&p, &[]).unwrap();
        let session = Session {
            model,
            effort,
            strip_code_fence: false,
            output: Output::Paste,
            registry,
        };
        launch.chat(
            &session,
            history,
            None,
            llm,
            &AtomicBool::new(false),
            Duration::ZERO,
            ui,
        )
    }

    /// Respeta el flag que recibe, como el adapter real. `stop_first`: el usuario detiene
    /// la primera respuesta tras su primer delta.
    struct StoppableLlm {
        stop_first: bool,
        calls: RefCell<usize>,
    }

    impl LlmProvider for StoppableLlm {
        fn stream(
            &self,
            _: &ChatRequest,
            abort: &AtomicBool,
            on_delta: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            *self.calls.borrow_mut() += 1;
            if abort.load(Ordering::Relaxed) {
                return Err(crate::llm::CANCELLED.into());
            }
            on_delta("Ho");
            if self.stop_first && *self.calls.borrow() == 1 {
                abort.store(true, Ordering::Relaxed);
                return Err(crate::llm::CANCELLED.into());
            }
            on_delta("la");
            Ok("Hola".into())
        }
    }

    #[test]
    fn detener_conserva_lo_recibido_y_el_chat_sigue_abierto() {
        let f = Fakes::with_selection(None);
        let llm = StoppableLlm {
            stop_first: true,
            calls: RefCell::new(0),
        };
        let mut ui = ChatUi {
            actions: vec![
                Action::Send("uno".into()),
                Action::Send("dos".into()),
                Action::Primary,
            ],
            stop: Some(Arc::default()),
            ..ChatUi::default()
        };
        let e = chat_on(&f, &llm, vec![], &mut ui);
        assert_eq!(ui.stopped, 1);
        assert!(ui.errors.is_empty());
        assert_eq!(
            ui.histories[1].last(),
            Some(&(Role::Assistant, "Ho".to_string()))
        );
        // El stop del primer turno no corta el segundo.
        assert_eq!(*llm.calls.borrow(), 2);
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn un_stop_que_llega_tarde_no_corta_el_turno_siguiente() {
        let f = Fakes::with_selection(None);
        let llm = StoppableLlm {
            stop_first: false,
            calls: RefCell::new(0),
        };
        let mut ui = ChatUi {
            actions: vec![Action::Send("uno".into())],
            stop: Some(Arc::new(AtomicBool::new(true))),
            ..ChatUi::default()
        };
        chat_on(&f, &llm, vec![], &mut ui);
        assert_eq!(ui.stopped, 0);
        assert_eq!(
            ui.histories[1].last(),
            Some(&(Role::Assistant, "Hola".to_string()))
        );
    }

    #[test]
    fn detener_antes_del_primer_delta_deja_un_error_reintentable() {
        struct Silent;
        impl LlmProvider for Silent {
            fn stream(
                &self,
                _: &ChatRequest,
                abort: &AtomicBool,
                _: &mut dyn FnMut(&str),
            ) -> Result<String, String> {
                abort.store(true, Ordering::Relaxed);
                Err(crate::llm::CANCELLED.into())
            }
        }
        let f = Fakes::with_selection(None);
        let mut ui = ChatUi {
            actions: vec![Action::Send("uno".into())],
            stop: Some(Arc::default()),
            ..ChatUi::default()
        };
        let e = chat_on(&f, &Silent, vec![], &mut ui);
        assert_eq!(ui.errors, [STOPPED]);
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    #[test]
    fn el_chat_sin_comando_espera_el_mensaje_y_lo_contesta_con_el_historial() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("Hola"));
        let before = vec![Message::user("uno"), Message::assistant("dos")];
        let (e, ui) = chat_with(&f, &llm, before, vec![Action::Send(" tres ".into())]);
        assert_eq!(*llm.prompts.borrow(), ["tres"]);
        // Primero el historial con la pregunta; luego, completo.
        assert_eq!(ui.histories.len(), 2);
        assert_eq!(
            ui.histories[1].last(),
            Some(&(Role::Assistant, "Hola".to_string()))
        );
        assert_eq!(ui.histories[1].len(), 4);
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    #[test]
    fn enter_sobre_un_chat_sin_respuesta_no_pega_nada() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("Hola"));
        let (_, _) = chat_with(&f, &llm, vec![], vec![Action::Primary, Action::Paste]);
        assert!(f.pasted.borrow().is_empty());
        assert!(llm.prompts.borrow().is_empty());
    }

    #[test]
    fn el_chat_pega_la_ultima_respuesta_tras_un_seguimiento() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("Hola"));
        let (e, _) = chat_with(
            &f,
            &llm,
            vec![],
            vec![Action::Send("di hola".into()), Action::Primary],
        );
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn un_error_en_el_chat_no_lo_cierra_y_reintentar_repite_el_mensaje() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Err("HTTP 500"));
        let (e, ui) = chat_with(
            &f,
            &llm,
            vec![],
            vec![Action::Send("hola".into()), Action::Retry],
        );
        assert_eq!(*llm.prompts.borrow(), ["hola", "hola"]);
        assert_eq!(ui.errors, ["HTTP 500", "HTTP 500"]);
        assert_eq!(e.outcome, Outcome::Cancelled);
    }

    #[test]
    fn reintentar_tras_una_respuesta_repite_la_pregunta_sin_duplicarla() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("Hola"));
        let (_, ui) = chat_with(
            &f,
            &llm,
            vec![],
            vec![Action::Send("hola".into()), Action::Retry],
        );
        assert_eq!(*llm.prompts.borrow(), ["hola", "hola"]);
        assert_eq!(ui.histories.last().unwrap().len(), 2);
    }

    #[test]
    fn cambiar_el_modelo_y_el_esfuerzo_vale_para_los_siguientes_turnos() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("Hola"));
        let configure = |m: &str, e: &str| Action::Configure {
            model: m.into(),
            effort: e.into(),
        };
        chat_with(
            &f,
            &llm,
            vec![],
            vec![
                Action::Send("uno".into()),
                configure("claude-opus-5-5", "high"),
                Action::Send("dos".into()),
                configure("claude-opus-5-5", "low"),
                Action::Send("tres".into()),
            ],
        );
        let models = llm.models.borrow();
        let sent: Vec<_> = models
            .iter()
            .map(|(m, e)| (m.as_str(), e.as_deref()))
            .collect();
        assert_eq!(
            sent,
            [
                ("claude-haiku-5-5", Some("medium")),
                ("claude-opus-5-6", Some("high")),
                ("claude-opus-5-6", Some("low"))
            ]
        );
    }

    /// `opus-1` tiene sucesor sin esfuerzos desde la segunda consulta y, desde la tercera, la
    /// línea ya no ofrece ninguno.
    fn changing_registry() -> &'static Registry {
        thread_local!(static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
        let n = CALLS.replace(CALLS.get() + 1);
        let state = |on| if on { "active" } else { "retired" };
        let mut next = entry("opus-2", "opus", state(n == 1), "2027-01-01");
        next["capabilities"] = serde_json::Value::Null;
        registry(vec![
            entry("opus-1", "opus", state(n == 0), "2026-01-01"),
            next,
            entry("haiku-1", "haiku", "active", "2026-01-01"),
        ])
    }

    #[test]
    fn un_chat_abierto_pasa_al_modelo_nuevo_en_el_siguiente_turno_y_avisa_si_se_retira() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("Hola"));
        let mut ui = ChatUi {
            actions: vec![
                Action::Send("uno".into()),
                Action::Send("dos".into()),
                Action::Send("tres".into()),
                Action::Configure {
                    model: "haiku-1".into(),
                    effort: "low".into(),
                },
                Action::Retry,
            ],
            ..ChatUi::default()
        };
        chat_session(
            &f,
            &llm,
            vec![],
            &mut ui,
            ("opus-1", "high"),
            changing_registry,
        );
        assert_eq!(
            *llm.models.borrow(),
            [
                ("opus-1".to_string(), Some("high".to_string())),
                ("opus-2".to_string(), None),
                ("haiku-1".to_string(), Some("low".to_string())),
            ]
        );
        assert_eq!(
            ui.errors,
            ["Nombre de opus-1 ya no está disponible: elige otro modelo"]
        );
        // El turno sin modelo no se envió; al elegir otro, la conversación sigue entera.
        assert_eq!(*llm.prompts.borrow(), ["uno", "dos", "tres"]);
        assert_eq!(ui.histories.last().unwrap().len(), 6);
    }

    #[test]
    fn un_comando_con_un_modelo_retirado_no_lee_ni_envia_nada_y_pide_elegir_otro() {
        let r = registry(vec![
            entry("opus-1", "opus", "retired", "2026-01-01"),
            entry("haiku-1", "haiku", "active", "2026-01-01"),
        ]);
        let src = |model: &str| {
            format!(
                "[[command]]\nid = \"fix\"\ntitle = \"C\"\nmodel = \"{model}\"\nprompt = \"{{selection}} {{clipboard}}\"\n"
            )
        };
        let config = crate::config::Config::parse_with(&src("opus-1"), r).unwrap();
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("nunca"));
        let expected = Outcome::ModelUnavailable(
            "Nombre de opus-1 ya no está disponible: elige otro modelo".into(),
        );
        let (e, events) = invoke_ui(&f, &llm, &config, vec![Action::Primary]);
        assert_eq!(e.outcome, expected);
        assert!(events.is_empty(), "no se muestra la vista");
        // Desde el launcher, que ya capturó el destino.
        let p = ports(&f);
        let e = Launch::begin(&p, &[])
            .unwrap()
            .read(&config.commands[0], None, &mut || true)
            .err()
            .unwrap();
        assert_eq!(e.outcome, expected);
        assert!(llm.prompts.borrow().is_empty());
        assert_eq!(*f.ax_reads.borrow() + *f.clipboard_reads.borrow(), 0);
        // Los demás se ejecutan.
        let config = crate::config::Config::parse_with(&src("haiku-1"), r).unwrap();
        let (e, _) = invoke_ui(&f, &llm, &config, vec![Action::Primary]);
        assert_eq!(e.outcome, Outcome::Pasted);
        assert_eq!(llm.models.borrow()[0].0, "haiku-1");
    }

    #[test]
    fn nuevo_chat_vacia_el_historial() {
        let f = Fakes::with_selection(None);
        let llm = FakeLlm::replying(Ok("Hola"));
        let (_, ui) = chat_with(
            &f,
            &llm,
            vec![Message::user("a"), Message::assistant("b")],
            vec![Action::NewChat, Action::Send("c".into())],
        );
        assert_eq!(ui.histories[0], []);
        assert_eq!(ui.histories.last().unwrap().len(), 2);
    }

    #[test]
    fn un_comando_acepta_un_seguimiento_con_su_historial() {
        let f = Fakes::with_selection(Some("ola"));
        let llm = FakeLlm::replying(Ok("Hola"));
        let mut ui = ChatUi {
            actions: vec![Action::Send("otra vez".into()), Action::Primary],
            ..ChatUi::default()
        };
        let config = command_with(PROMPT, "");
        let r = Launch::begin(&ports(&f), &[Marker::Selection])
            .unwrap()
            .run(
                config.command("fix").unwrap(),
                HashMap::new(),
                &llm,
                &AtomicBool::new(false),
                Duration::ZERO,
                &mut ui,
            );
        assert_eq!(*llm.prompts.borrow(), ["Corrige: ola", "otra vez"]);
        assert_eq!(ui.histories.last().unwrap().len(), 4);
        assert_eq!(r.outcome, Outcome::Pasted);
    }
}
