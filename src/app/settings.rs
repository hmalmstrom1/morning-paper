//! Settings page.

use cosmic::Element;
use cosmic::iced::Length;
use cosmic::widget::{self, button, settings, spin_button, text, text_input, toggler};

use super::{App, Message};
use crate::models::ReadingMode;

impl App {
    #[allow(clippy::too_many_lines)]
    pub(crate) fn view_settings(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();

        let sync_label = self
            .db_last_sync_label();

        let general = settings::section()
            .title("General")
            .add(settings::item(
                "Refresh interval (minutes)",
                spin_button(
                    format!("{}", self.settings.refresh_interval_mins),
                    "refresh interval",
                    self.settings.refresh_interval_mins,
                    5,
                    5,
                    1440,
                    Message::SetRefreshInterval,
                ),
            ))
            .add(settings::item(
                "Desktop notifications for new articles",
                toggler(self.settings.notifications_enabled)
                    .on_toggle(Message::SetNotifications),
            ))
            .add(settings::item(
                "Applet links open in app (not browser)",
                toggler(self.settings.open_applet_links_in_app)
                    .on_toggle(Message::SetAppletLinksInApp),
            ))
            .add(settings::item(
                "Default reading mode",
                widget::dropdown(
                    ["Rich", "Text", "Raw", "Web"].as_slice(),
                    Some(match self.settings.reading_mode {
                        ReadingMode::Rich => 0,
                        ReadingMode::Text => 1,
                        ReadingMode::Raw => 2,
                        ReadingMode::Web => 3,
                    }),
                    |i| {
                        Message::SetReadingMode(match i {
                            1 => ReadingMode::Text,
                            2 => ReadingMode::Raw,
                            3 => ReadingMode::Web,
                            _ => ReadingMode::Rich,
                        })
                    },
                ),
            ));

        let theme_names: Vec<String> = crate::models::READING_THEMES
            .iter()
            .map(ToString::to_string)
            .collect();
        let theme_idx = crate::models::READING_THEMES
            .iter()
            .position(|t| *t == self.settings.reading_theme)
            .unwrap_or(0);

        let mut appearance = settings::section()
            .title("Reading theme")
            .add(settings::item(
                "Theme",
                widget::dropdown(
                    theme_names,
                    Some(theme_idx),
                    Message::SetReadingTheme,
                ),
            ));

        if self.settings.reading_theme == crate::models::ReadingThemeName::Custom {
            appearance = appearance
                .add(settings::item(
                    "Custom background (hex)",
                    text_input("#faf6ee", &self.settings.custom_bg)
                        .on_input(|v| Message::SetCustomColor(0, v))
                        .width(Length::Fixed(140.0)),
                ))
                .add(settings::item(
                    "Custom text (hex)",
                    text_input("#3b3428", &self.settings.custom_text)
                        .on_input(|v| Message::SetCustomColor(1, v))
                        .width(Length::Fixed(140.0)),
                ))
                .add(settings::item(
                    "Custom accent (hex)",
                    text_input("#8a5a2b", &self.settings.custom_accent)
                        .on_input(|v| Message::SetCustomColor(2, v))
                        .width(Length::Fixed(140.0)),
                ));
        }

        let catalog = settings::section()
            .title("Feed catalog")
            .add(settings::item(
                "Catalog status",
                text::body(sync_label),
            ))
            .add(settings::item(
                "Re-sync catalog",
                button::standard("Sync now").on_press(Message::SyncCatalog),
            ));

        // --- keyboard shortcuts ------------------------------------------
        let mut keys = settings::section().title("Keyboard shortcuts");
        for action in crate::keybinds::Action::ALL {
            let label = if self.capturing == Some(*action) {
                "Press keys…  (Esc cancels)".to_string()
            } else {
                self.binds
                    .binding(*action)
                    .map_or_default(crate::keybinds::format_binding)
            };
            keys = keys.add(settings::item(
                action.label(),
                button::text(label).on_press(Message::StartRebind(*action)),
            ));
        }
        keys = keys.add(settings::item(
            "Restore defaults",
            button::text("Reset shortcuts").on_press(Message::ResetKeybinds),
        ));

        let content = settings::view_column(vec![
            general.into(),
            appearance.into(),
            catalog.into(),
            keys.into(),
        ])
        .padding(spacing.space_s);

        widget::scrollable(content).into()
    }

    fn db_last_sync_label(&self) -> String {
        match crate::db::Database::open().and_then(|d| d.last_catalog_sync()) {
            Ok(Some(ts)) => {
                let pretty = jiff::Timestamp::from_second(ts).map_or_else(
                    |_| ts.to_string(),
                    |t| t.strftime("%Y-%m-%d %H:%M").to_string(),
                );
                format!("{} feeds · last synced {pretty}", self.catalog_total)
            }
            _ => format!("{} feeds · never synced", self.catalog_total),
        }
    }
}
