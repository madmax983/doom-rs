//! The Options-page settings in `default.cfg`: `show_messages`,
//! `detaillevel`, `screenblocks` and `mouse_sensitivity`.

use doom_game::menu::OptionSettings;

use crate::config::{Config, Value};

/// Read the Options-page settings, falling back to vanilla defaults for
/// missing or out-of-range values.
pub fn config_options(cfg: &Config) -> OptionSettings {
    let defaults = OptionSettings::default();
    let read = |key: &str, default: u8| {
        cfg.get_int(key)
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(default)
    };
    OptionSettings {
        show_messages: cfg
            .get_int("show_messages")
            .map_or(defaults.show_messages, |v| v != 0),
        low_detail: cfg
            .get_int("detaillevel")
            .map_or(defaults.low_detail, |v| v != 0),
        screenblocks: read("screenblocks", defaults.screenblocks),
        mouse_sensitivity: read("mouse_sensitivity", defaults.mouse_sensitivity),
    }
    .clamped()
}

/// Write the Options-page settings back for saving.
pub fn store_config_options(cfg: &mut Config, options: OptionSettings) {
    let options = options.clamped();
    cfg.set(
        "show_messages",
        Value::Int(i64::from(options.show_messages)),
    );
    cfg.set("detaillevel", Value::Int(i64::from(options.low_detail)));
    cfg.set("screenblocks", Value::Int(i64::from(options.screenblocks)));
    cfg.set(
        "mouse_sensitivity",
        Value::Int(i64::from(options.mouse_sensitivity)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vanilla_defaults() {
        assert_eq!(
            config_options(&Config::with_defaults()),
            OptionSettings::default()
        );
        assert_eq!(
            config_options(&Config::parse_raw("")),
            OptionSettings::default()
        );
    }

    #[test]
    fn reads_clamps_and_round_trips() {
        let mut cfg = Config::parse_with_defaults(
            "show_messages 0\ndetaillevel 1\nscreenblocks 42\nmouse_sensitivity -3\n",
        );
        let o = config_options(&cfg);
        assert!(!o.show_messages);
        assert!(o.low_detail);
        assert_eq!(o.screenblocks, 11);
        assert_eq!(o.mouse_sensitivity, 5, "negative falls back to the default");

        let changed = OptionSettings {
            show_messages: true,
            low_detail: false,
            screenblocks: 4,
            mouse_sensitivity: 8,
        };
        store_config_options(&mut cfg, changed);
        assert_eq!(cfg.get_int("show_messages"), Some(1));
        assert_eq!(cfg.get_int("detaillevel"), Some(0));
        assert_eq!(config_options(&cfg), changed);
    }
}
