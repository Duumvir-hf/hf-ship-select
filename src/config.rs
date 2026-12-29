//! `Modloader/config/ship_select.json` - settings for the improved ship selection screen.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub(crate) const PATH: &str = "Modloader/config/ship_select.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Config {
    /// Log scroll bar creation, range changes and camera/slider syncing.
    pub verbose_logging: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            verbose_logging: false,
        }
    }
}

static VERBOSE: OnceLock<bool> = OnceLock::new();

pub(crate) fn install(config: Config) {
    let _ = VERBOSE.set(config.verbose_logging);
}

pub(crate) fn verbose() -> bool {
    VERBOSE.get().copied().unwrap_or(false)
}

pub(crate) fn load() -> Config {
    match std::fs::read_to_string(PATH) {
        Ok(text) => {
            let text = text.trim_start_matches('\u{feff}');
            serde_json::from_str(text).unwrap_or_else(|error| {
                log::error!("hf_ship_select: bad {PATH}: {error}; using defaults");
                Config::default()
            })
        }
        Err(_) => {
            let config = Config::default();
            if let Ok(text) = serde_json::to_string_pretty(&config) {
                let _ = std::fs::write(PATH, text);
            }
            config
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_quiet() {
        let config = Config::default();
        assert!(!config.verbose_logging);
    }

    #[test]
    fn the_shipped_config_parses_and_matches_the_defaults() {
        let config: Config =
            serde_json::from_str(include_str!("../release/Modloader/config/ship_select.json"))
                .expect("the shipped config parses");
        assert_eq!(config, Config::default());
    }
}
