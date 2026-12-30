//! `Modloader/config/ship_select.json` - settings for the improved ship selection screen.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::sort::SortOrder;

pub(crate) const PATH: &str = "Modloader/config/ship_select.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Config {
    /// Log scroll bar creation, range changes and camera/slider syncing.
    pub verbose_logging: bool,
    /// Initial ship card sort order; the on-screen buttons cycle it for the session.
    pub sort_order: SortOrder,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            verbose_logging: false,
            sort_order: SortOrder::default(),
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
    fn the_defaults_are_quiet_and_keep_the_vanilla_price_order() {
        let config = Config::default();
        assert!(!config.verbose_logging);
        assert_eq!(config.sort_order, SortOrder::PriceAsc);
    }

    #[test]
    fn the_shipped_config_parses_and_matches_the_defaults() {
        let config: Config =
            serde_json::from_str(include_str!("../release/Modloader/config/ship_select.json"))
                .expect("the shipped config parses");
        assert_eq!(config, Config::default());
    }

    #[test]
    fn a_missing_sort_order_falls_back_to_the_default() {
        let config: Config = serde_json::from_str("{\"verbose_logging\": true}").unwrap();
        assert!(config.verbose_logging);
        assert_eq!(config.sort_order, SortOrder::PriceAsc);
    }

    #[test]
    fn a_configured_sort_order_is_read() {
        let config: Config = serde_json::from_str("{\"sort_order\": \"name_desc\"}").unwrap();
        assert_eq!(config.sort_order, SortOrder::NameDesc);
    }
}
