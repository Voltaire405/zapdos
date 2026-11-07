//! Icono de estado: el modelo puro (estado, tooltip y menú) y, en macOS, su pegamento con
//! la bandeja de Tauri.

/// Estado del icono; prioridad `attention > running > paused > idle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Paused,
    Running,
    Attention,
}

/// Lo que el icono sabe de Zapdos. Todo cambio pasa por aquí y el icono se redibuja entero.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Model {
    /// Atajo del launcher tal como está en `commands.toml` (`Alt+Space`).
    pub launcher_hotkey: Option<String>,
    /// Título del comando en vuelo.
    pub running: Option<String>,
    pub paused: bool,
    /// Avisos de atención por origen (`config`, `permiso`…), en orden de llegada.
    pub attention: Vec<(&'static str, String)>,
    /// Comandos recientes `(id, título)`, el último primero.
    pub recent: Vec<(String, String)>,
    /// `[tray] visible`.
    pub visible: bool,
    pub autostart: bool,
}

impl Model {
    pub fn status(&self) -> Status {
        if !self.attention.is_empty() {
            Status::Attention
        } else if self.running.is_some() {
            Status::Running
        } else if self.paused {
            Status::Paused
        } else {
            Status::Idle
        }
    }

    /// `[tray] visible = false` lo oculta, salvo en `attention`.
    pub fn shown(&self) -> bool {
        self.visible || self.status() == Status::Attention
    }

    /// Empieza el stream de `title`: `running`.
    pub fn stream_started(&mut self, title: &str) {
        self.running = Some(title.to_string());
    }

    /// El stream terminó: un resultado pendiente ya no está en vuelo.
    pub fn stream_finished(&mut self) {
        self.running = None;
    }

    /// Un comando recién lanzado pasa al frente de los recientes.
    pub fn push_recent(&mut self, id: &str, title: &str) {
        self.recent.retain(|(i, _)| i != id);
        self.recent.insert(0, (id.into(), title.into()));
        self.recent.truncate(5);
    }

    /// Pone o quita (`None`) el aviso de un origen.
    pub fn alert(&mut self, origin: &'static str, reason: Option<String>) {
        self.attention.retain(|(o, _)| *o != origin);
        self.attention.extend(reason.map(|r| (origin, r)));
    }

    pub fn tooltip(&self) -> String {
        let detail = match self.status() {
            Status::Attention => self.attention[0].1.clone(),
            Status::Running => format!("{} en curso", self.running.as_deref().unwrap_or("")),
            Status::Paused => "atajos en pausa".into(),
            Status::Idle => match &self.launcher_hotkey {
                Some(h) => format!("{} abre el launcher", symbols(h)),
                None => return "Zapdos".into(),
            },
        };
        format!("Zapdos · {detail}")
    }
}

/// Una entrada del menú. El `id` es lo que llega en el evento de clic.
#[derive(Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub kind: Kind,
}

#[derive(Debug, PartialEq)]
pub enum Kind {
    /// Con el atajo que muestra macOS a la derecha.
    Action(Option<String>),
    /// Texto informativo, no clicable.
    Note,
    Check(bool),
    About,
    Separator,
}

impl Model {
    pub fn menu(&self) -> Vec<Item> {
        let item = |id: &str, label: &str, kind| Item {
            id: id.into(),
            label: label.into(),
            kind,
        };
        let action = |id: &str, label: &str| item(id, label, Kind::Action(None));
        let sep = || item("", "", Kind::Separator);
        let mut menu = vec![];
        for (origin, reason) in &self.attention {
            menu.push(item(&format!("attention:{origin}"), reason, Kind::Note));
        }
        if !menu.is_empty() {
            menu.push(sep());
        }
        let hotkey = self.launcher_hotkey.clone();
        menu.push(item("launcher", "Abrir launcher", Kind::Action(hotkey)));
        if let Some(title) = &self.running {
            menu.push(action("cancel", &format!("Cancelar: {title}")));
        }
        if !self.recent.is_empty() {
            menu.push(sep());
        }
        for (id, title) in &self.recent {
            menu.push(action(&format!("recent:{id}"), title));
        }
        menu.extend([
            sep(),
            item("pause", "Pausar atajos", Kind::Check(self.paused)),
            action("reload", "Recargar configuración"),
            action("open-config", "Abrir commands.toml"),
            sep(),
            action("settings", "Ajustes…"),
            item(
                "autostart",
                "Iniciar con la sesión",
                Kind::Check(self.autostart),
            ),
            item("about", "Acerca de Zapdos", Kind::About),
            sep(),
            action("quit", "Salir"),
        ]);
        menu
    }
}

/// El menú en una línea, para el log y las pruebas.
pub fn dump(menu: &[Item]) -> String {
    let labels: Vec<String> = menu
        .iter()
        .map(|i| match &i.kind {
            Kind::Action(Some(h)) => format!("{} [{h}]", i.label),
            Kind::Action(None) | Kind::About => i.label.clone(),
            Kind::Note => format!("({})", i.label),
            Kind::Check(on) => format!("[{}] {}", if *on { "x" } else { " " }, i.label),
            Kind::Separator => "---".into(),
        })
        .collect();
    labels.join(" | ")
}

/// «commands.toml, línea N: detalle» → «Error en commands.toml (línea N)».
pub fn config_alert(message: &str) -> String {
    let line = message.split_once("línea ").map(|(_, rest)| {
        rest.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
    });
    match line.filter(|n| !n.is_empty()) {
        Some(n) => format!("Error en commands.toml (línea {n})"),
        None => "Error en commands.toml".into(),
    }
}

/// `Ctrl+Alt+K` → `⌃⌥K`, como lo escribe macOS.
pub fn symbols(hotkey: &str) -> String {
    hotkey
        .split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "⌃".into(),
            "shift" => "⇧".into(),
            "alt" | "option" => "⌥".into(),
            "super" | "cmd" | "command" | "meta" | "cmdorctrl" | "commandorcontrol" => "⌘".into(),
            _ if part.len() == 1 => part.to_ascii_uppercase(),
            // `KeyU`/`Digit1` (nombres de código) se muestran como U/1.
            _ => match part.strip_prefix("Key").or(part.strip_prefix("Digit")) {
                Some(k) if k.len() == 1 => k.to_ascii_uppercase(),
                _ => part.to_string(),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_aviso_de_config_conserva_solo_la_linea() {
        let msg = "\"commands.toml, línea 12: falta `model`\"";
        assert_eq!(config_alert(msg), "Error en commands.toml (línea 12)");
        assert_eq!(config_alert("no existe"), "Error en commands.toml");
    }

    #[test]
    fn un_resultado_pendiente_terminado_deja_el_icono_en_idle() {
        let mut m = Model::default();
        m.stream_started("Corregir");
        assert_eq!(m.status(), Status::Running);
        // El stream terminó y el resultado espera a Enter: ya no está en vuelo.
        m.stream_finished();
        assert_eq!(m.status(), Status::Idle);
        assert_eq!(m.tooltip(), "Zapdos");
    }

    #[test]
    fn la_prioridad_es_attention_running_paused_idle() {
        let mut m = Model::default();
        assert_eq!(m.status(), Status::Idle);
        m.paused = true;
        assert_eq!(m.status(), Status::Paused);
        m.running = Some("Corregir".into());
        assert_eq!(m.status(), Status::Running);
        m.attention
            .push(("config", "Error en commands.toml (línea 3)".into()));
        assert_eq!(m.status(), Status::Attention);
    }

    #[test]
    fn el_tooltip_muestra_el_atajo_real_el_comando_en_curso_o_el_motivo() {
        let mut m = Model {
            launcher_hotkey: Some("Ctrl+Shift+Alt+Super+Space".into()),
            ..Model::default()
        };
        assert_eq!(m.tooltip(), "Zapdos · ⌃⇧⌥⌘Space abre el launcher");
        m.launcher_hotkey = Some("alt+k".into());
        assert_eq!(m.tooltip(), "Zapdos · ⌥K abre el launcher");
        m.launcher_hotkey = None;
        assert_eq!(m.tooltip(), "Zapdos");
        m.paused = true;
        assert_eq!(m.tooltip(), "Zapdos · atajos en pausa");
        m.running = Some("Corregir".into());
        assert_eq!(m.tooltip(), "Zapdos · Corregir en curso");
        m.attention
            .push(("config", "Error en commands.toml (línea 3)".into()));
        assert_eq!(m.tooltip(), "Zapdos · Error en commands.toml (línea 3)");
    }

    #[test]
    fn los_recientes_son_cinco_el_ultimo_primero_y_sin_repetir() {
        let mut m = Model::default();
        for id in ["a", "b", "c", "d", "e", "f", "c"] {
            m.push_recent(id, &id.to_uppercase());
        }
        let ids: Vec<_> = m.recent.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["c", "f", "e", "d", "b"]);
    }

    #[test]
    fn oculto_por_config_salvo_en_attention() {
        let mut m = Model::default();
        assert!(!m.shown());
        m.attention.push(("config", "x".into()));
        assert!(m.shown());
        m.attention.clear();
        m.visible = true;
        assert!(m.shown());
    }

    #[test]
    fn el_menu_en_reposo_abre_el_launcher_con_su_atajo() {
        let m = Model {
            launcher_hotkey: Some("Alt+Space".into()),
            ..Model::default()
        };
        assert_eq!(
            dump(&m.menu()),
            "Abrir launcher [Alt+Space] | --- | [ ] Pausar atajos | Recargar configuración | \
             Abrir commands.toml | --- | Ajustes… | [ ] Iniciar con la sesión | Acerca de Zapdos | \
             --- | Salir"
        );
    }

    #[test]
    fn el_menu_muestra_avisos_cancelar_y_recientes() {
        let mut m = Model {
            running: Some("Corregir".into()),
            paused: true,
            autostart: true,
            ..Model::default()
        };
        m.alert("config", Some("Error en commands.toml (línea 3)".into()));
        m.push_recent("resumir", "Resumir");
        m.push_recent("corregir", "Corregir");
        let menu = m.menu();
        assert_eq!(
            dump(&menu),
            "(Error en commands.toml (línea 3)) | --- | Abrir launcher | Cancelar: Corregir | --- | \
             Corregir | Resumir | --- | [x] Pausar atajos | Recargar configuración | \
             Abrir commands.toml | --- | Ajustes… | [x] Iniciar con la sesión | Acerca de Zapdos | \
             --- | Salir"
        );
        let ids: Vec<_> = menu
            .iter()
            .map(|i| i.id.as_str())
            .filter(|i| i.starts_with("r"))
            .collect();
        assert_eq!(ids, ["recent:corregir", "recent:resumir", "reload"]);
    }
}
