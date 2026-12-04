//! App settings persisted via `cosmic-config` (RON files under the COSMIC
//! config dir), shared between the reader app and the panel applet.

use cosmic::cosmic_config::{self, Config, ConfigGet, CosmicConfigEntry};

use crate::APP_ID;
use crate::models::{ReadingMode, ReadingThemeName};

#[derive(Clone, Debug, PartialEq, cosmic_config::cosmic_config_derive::CosmicConfigEntry)]
#[version = 1]
pub struct Settings {
    /// Minutes between automatic feed refreshes. `0` disables auto-refresh.
    pub refresh_interval_mins: u64,
    /// Whether new articles produce desktop notifications.
    pub notifications_enabled: bool,
    /// When true, applet headline clicks open the article in the app
    /// instead of the browser.
    pub open_applet_links_in_app: bool,
    /// Default reading mode for articles.
    pub reading_mode: ReadingMode,
    /// Reading theme for the article pane.
    pub reading_theme: ReadingThemeName,
    /// Custom theme colors (hex `#rrggbb`), used when `reading_theme` is `Custom`.
    pub custom_bg: String,
    pub custom_text: String,
    pub custom_accent: String,
    /// Whether the discovery catalog has been synced at least once.
    pub catalog_synced: bool,
    /// User keyboard bindings: `keybinds::Action::id()` → `"Ctrl+X"`.
    /// Actions missing here fall back to `keybinds::defaults()`.
    pub key_binds: std::collections::HashMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh_interval_mins: 30,
            notifications_enabled: true,
            open_applet_links_in_app: false,
            reading_mode: ReadingMode::default(),
            reading_theme: ReadingThemeName::default(),
            custom_bg: "#faf6ee".into(),
            custom_text: "#3b3428".into(),
            custom_accent: "#8a5a2b".into(),
            catalog_synced: false,
            key_binds: std::collections::HashMap::new(),
        }
    }
}

impl Settings {
    /// Load settings, falling back to defaults on any error.
    ///
    /// # Panics
    /// Panics only if a config cannot be opened even under the system temp dir.
    #[must_use]
    pub fn load() -> (Self, Config) {
        let config = Config::new(APP_ID, Self::VERSION)
            .unwrap_or_else(|_| Config::with_custom_path(APP_ID, Self::VERSION, std::env::temp_dir()).unwrap());
        let settings = Self::get_entry(&config).unwrap_or_else(|(_errors, s)| s);
        (settings, config)
    }

    pub fn save(&self, config: &Config) {
        if let Err(e) = self.write_entry(config) {
            tracing::warn!(error = %e, "failed to write settings");
        }
    }
}

/// Read a single settings value (used by the applet, which re-reads on each
/// refresh tick anyway).
#[must_use]
pub fn get<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    Config::new(APP_ID, Settings::VERSION)
        .ok()
        .and_then(|c| c.get::<T>(key).ok())
}
