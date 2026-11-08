//! Ajustes de la app que no son de `commands.toml`: los tiempos de la Invocación.
//! Viven en `settings.json` junto a `commands.toml`; se leen en cada Invocación.

use crate::invocation::RESTORE_DELAY;
use crate::llm::Timeouts;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Retardo antes de restaurar el clipboard tras pegar.
    pub restore_delay_ms: u64,
    /// Timeout de conexión al proveedor.
    pub connect_s: u64,
    /// Máximo sin recibir datos del stream.
    pub idle_s: u64,
    /// Minutos sin actividad tras los que se limpia el chat.
    pub chat_ttl_min: u64,
}

impl Default for Settings {
    fn default() -> Self {
        let t = Timeouts::default();
        Settings {
            restore_delay_ms: RESTORE_DELAY.as_millis() as u64,
            connect_s: t.connect.as_secs(),
            idle_s: t.idle.as_secs(),
            chat_ttl_min: 5,
        }
    }
}

impl Settings {
    /// Lee `settings.json`; lo ilegible da los valores por defecto y lo fuera de rango se recorta.
    pub fn parse(json: &str) -> Settings {
        serde_json::from_str::<Settings>(json)
            .unwrap_or_default()
            .clamped()
    }

    /// Limita cada valor a un rango usable (un timeout de 0 s no deja conectar nunca).
    pub fn clamped(self) -> Settings {
        Settings {
            restore_delay_ms: self.restore_delay_ms.min(5000),
            connect_s: self.connect_s.clamp(1, 120),
            idle_s: self.idle_s.clamp(1, 600),
            chat_ttl_min: self.chat_ttl_min.clamp(1, 1440),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("ajustes serializables")
    }

    pub fn timeouts(&self) -> Timeouts {
        Timeouts {
            connect: Duration::from_secs(self.connect_s),
            idle: Duration::from_secs(self.idle_s),
        }
    }

    pub fn chat_ttl(&self) -> Duration {
        Duration::from_secs(self.chat_ttl_min * 60)
    }

    pub fn restore_delay(&self) -> Duration {
        Duration::from_millis(self.restore_delay_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn por_defecto_300_ms_10_s_y_60_s() {
        let s = Settings::parse("");
        assert_eq!(s.restore_delay(), Duration::from_millis(300));
        assert_eq!(s.timeouts().connect, Duration::from_secs(10));
        assert_eq!(s.timeouts().idle, Duration::from_secs(60));
        assert_eq!(s.chat_ttl(), Duration::from_secs(300));
    }

    #[test]
    fn un_campo_que_falta_toma_su_valor_por_defecto() {
        let s = Settings::parse(r#"{"idle_s": 5}"#);
        assert_eq!((s.restore_delay_ms, s.connect_s, s.idle_s), (300, 10, 5));
    }

    #[test]
    fn los_valores_fuera_de_rango_se_recortan() {
        let s = Settings::parse(r#"{"restore_delay_ms": 99999, "connect_s": 0, "idle_s": 0}"#);
        assert_eq!((s.restore_delay_ms, s.connect_s, s.idle_s), (5000, 1, 1));
        assert_eq!(Settings::parse(r#"{"chat_ttl_min": 0}"#).chat_ttl_min, 1);
    }

    #[test]
    fn se_guarda_y_se_vuelve_a_leer_igual() {
        let s = Settings {
            restore_delay_ms: 800,
            connect_s: 3,
            idle_s: 20,
            chat_ttl_min: 12,
        };
        assert_eq!(Settings::parse(&s.to_json()), s);
    }
}
