//! Configurable keyboard shortcuts.
//!
//! Bindings are stored in cosmic-config as `"action" = "Ctrl+X"` strings and
//! matched with `cosmic::widget::menu::key_bind::KeyBind`, the same type other
//! COSMIC apps use (it also falls back to the physical key position on
//! non-Latin layouts). Defaults follow common COSMIC/desktop conventions.

use std::collections::HashMap;

use cosmic::iced::keyboard::{Key, Modifiers, key::Named};
use cosmic::iced::keyboard::key::Physical;
use cosmic::widget::menu::key_bind::{KeyBind, Modifier};

/// Every rebindable action in the app.
/// (Tab/Shift+Tab focus traversal, F11 fullscreen, Escape, and Ctrl+F are
/// handled by `cosmic::keyboard_nav` like other COSMIC apps and are not
/// listed here.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    NavDiscover,
    NavFeeds,
    NavPins,
    NavSettings,
    Refresh,
    Back,
    Forward,
    NextArticle,
    PrevArticle,
    TogglePin,
    ToggleRead,
    OpenInBrowser,
    WebView,
    CloseReader,
    OpenSelected,
    ScrollDown,
    ScrollUp,
}

impl Action {
    pub const ALL: &[Self] = &[
        Self::NavDiscover,
        Self::NavFeeds,
        Self::NavPins,
        Self::NavSettings,
        Self::Refresh,
        Self::Back,
        Self::Forward,
        Self::NextArticle,
        Self::PrevArticle,
        Self::TogglePin,
        Self::ToggleRead,
        Self::OpenInBrowser,
        Self::WebView,
        Self::CloseReader,
        Self::OpenSelected,
        Self::ScrollDown,
        Self::ScrollUp,
    ];

    /// Stable key used in config files.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::NavDiscover => "nav.discover",
            Self::NavFeeds => "nav.feeds",
            Self::NavPins => "nav.pins",
            Self::NavSettings => "nav.settings",
            Self::Refresh => "app.refresh",
            Self::Back => "nav.back",
            Self::Forward => "nav.forward",
            Self::NextArticle => "article.next",
            Self::PrevArticle => "article.prev",
            Self::TogglePin => "article.toggle_pin",
            Self::ToggleRead => "article.toggle_read",
            Self::OpenInBrowser => "article.open_in_browser",
            Self::WebView => "article.web_view",
            Self::CloseReader => "article.close",
            Self::OpenSelected => "article.open_selected",
            Self::ScrollDown => "article.scroll_down",
            Self::ScrollUp => "article.scroll_up",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NavDiscover => "Go to Discover",
            Self::NavFeeds => "Go to My Feeds",
            Self::NavPins => "Go to Pins",
            Self::NavSettings => "Go to Settings",
            Self::Refresh => "Refresh feeds",
            Self::Back => "Back",
            Self::Forward => "Forward / open article",
            Self::NextArticle => "Next article / move down",
            Self::PrevArticle => "Previous article / move up",
            Self::TogglePin => "Pin / unpin article",
            Self::ToggleRead => "Toggle read / unread",
            Self::OpenInBrowser => "Open article in browser",
            Self::WebView => "Web view (one-time, readability)",
            Self::CloseReader => "Close article / back to list",
            Self::OpenSelected => "Open selected article",
            Self::ScrollDown => "Scroll down in article",
            Self::ScrollUp => "Scroll up in article",
        }
    }
}

fn bind(mods: &[Modifier], key: Key) -> KeyBind {
    KeyBind {
        modifiers: mods.to_vec(),
        key,
    }
}

fn ctrl(key: Key) -> KeyBind {
    bind(&[Modifier::Ctrl], key)
}

fn plain(key: Key) -> KeyBind {
    bind(&[], key)
}

/// Factory bindings, applied where the user hasn't overridden them.
#[must_use]
pub fn defaults() -> Vec<(Action, KeyBind)> {
    vec![
        (Action::NavDiscover, ctrl(Key::Character("1".into()))),
        (Action::NavFeeds, ctrl(Key::Character("2".into()))),
        (Action::NavPins, ctrl(Key::Character("3".into()))),
        (Action::NavSettings, ctrl(Key::Character(",".into()))),
        (Action::Refresh, plain(Key::Named(Named::F5))),
        (
            Action::Back,
            bind(&[Modifier::Alt], Key::Named(Named::ArrowLeft)),
        ),
        (
            Action::Forward,
            bind(&[Modifier::Alt], Key::Named(Named::ArrowRight)),
        ),
        // Reader stepping — RSS-reader conventions (feedly/TinyRSS j/k).
        (Action::NextArticle, plain(Key::Character("j".into()))),
        (Action::PrevArticle, plain(Key::Character("k".into()))),
        (Action::TogglePin, plain(Key::Character("p".into()))),
        (Action::ToggleRead, plain(Key::Character("u".into()))),
        (Action::OpenInBrowser, plain(Key::Character("o".into()))),
        (Action::WebView, plain(Key::Character("v".into()))),
        (Action::CloseReader, plain(Key::Character("q".into()))),
        (Action::OpenSelected, plain(Key::Named(Named::Enter))),
        // Page-style scrolling — browser conventions.
        (Action::ScrollDown, plain(Key::Character(" ".into()))),
        (
            Action::ScrollUp,
            bind(&[Modifier::Shift], Key::Character(" ".into())),
        ),
    ]
}

/// The live binding set: defaults overlaid with the user's config map.
#[derive(Clone, Debug)]
pub struct Binds {
    map: HashMap<Action, KeyBind>,
}

impl Binds {
    #[must_use]
    pub fn load(config: &HashMap<String, String>) -> Self {
        let mut map: HashMap<Action, KeyBind> = defaults().into_iter().collect();
        for action in Action::ALL {
            if let Some(stored) = config.get(action.id())
                && let Some(bind) = parse_binding(stored)
            {
                map.insert(*action, bind);
            }
        }
        Self { map }
    }

    /// Serialize every binding for storage in the config entry.
    #[must_use]
    pub fn to_config(&self) -> HashMap<String, String> {
        Action::ALL
            .iter()
            .map(|a| (a.id().to_string(), format_binding(&self.map[a])))
            .collect()
    }

    pub fn set(&mut self, action: Action, bind: KeyBind) {
        self.map.insert(action, bind);
    }

    pub fn reset(&mut self) {
        self.map = defaults().into_iter().collect();
    }

    #[must_use]
    pub fn binding(&self, action: Action) -> Option<&KeyBind> {
        self.map.get(&action)
    }

    /// First action bound to this key chord, if any.
    #[must_use]
    pub fn action_for(
        &self,
        modifiers: Modifiers,
        key: &Key,
        physical_key: Option<&Physical>,
    ) -> Option<Action> {
        self.map
            .iter()
            .find(|(_, b)| b.matches(modifiers, key, physical_key))
            .map(|(a, _)| *a)
    }
}

/// Human-readable and round-trippable form: `Ctrl+Shift+X`, `Alt+ArrowLeft`,
/// `F5`, `Escape`, `J`, …
#[must_use]
pub fn format_binding(bind: &KeyBind) -> String {
    let mut parts: Vec<String> = bind
        .modifiers
        .iter()
        .map(|m| {
            match m {
                Modifier::Ctrl => "Ctrl",
                Modifier::Alt => "Alt",
                Modifier::Shift => "Shift",
                Modifier::Super => "Super",
            }
            .to_string()
        })
        .collect();
    // Canonical modifier order for display and round-trip stability.
    parts.sort();
    parts.push(key_name(&bind.key).unwrap_or_else(|| "?".into()));
    parts.join("+")
}

/// Parse a `format_binding` string back into a `KeyBind`.
#[must_use]
pub fn parse_binding(raw: &str) -> Option<KeyBind> {
    let mut modifiers = Vec::new();
    let mut iter = raw.split('+');
    // The key is the final segment (which can itself be "+").
    let key_str = iter.next_back().unwrap_or_default();
    for m in iter {
        match m {
            "Ctrl" => modifiers.push(Modifier::Ctrl),
            "Alt" => modifiers.push(Modifier::Alt),
            "Shift" => modifiers.push(Modifier::Shift),
            "Super" => modifiers.push(Modifier::Super),
            _ => return None,
        }
    }
    let key = if key_str.len() == 1 {
        Key::Character(key_str.to_lowercase().into())
    } else if key_str == "Space" {
        Key::Character(" ".into())
    } else {
        named_key(key_str).map(Key::Named)?
    };
    Some(KeyBind { modifiers, key })
}

/// Name for a key as used in `format_binding`. `None` for exotic keys.
#[must_use]
pub fn key_name(key: &Key) -> Option<String> {
    match key {
        Key::Character(c) if c.as_str() == " " => Some("Space".to_string()),
        Key::Character(c) => {
            let up = c.to_uppercase();
            if up.is_empty() {
                None
            } else {
                Some(up)
            }
        }
        Key::Named(named) => Some(named_name(*named)?.to_string()),
        Key::Unidentified => None,
    }
}

fn named_name(named: Named) -> Option<&'static str> {
    Some(match named {
        Named::Escape => "Escape",
        Named::Enter => "Enter",
        Named::Tab => "Tab",
        Named::Backspace => "Backspace",
        Named::Delete => "Delete",
        Named::Insert => "Insert",
        Named::Home => "Home",
        Named::End => "End",
        Named::PageUp => "PageUp",
        Named::PageDown => "PageDown",
        Named::ArrowUp => "ArrowUp",
        Named::ArrowDown => "ArrowDown",
        Named::ArrowLeft => "ArrowLeft",
        Named::ArrowRight => "ArrowRight",
        Named::F1 => "F1",
        Named::F2 => "F2",
        Named::F3 => "F3",
        Named::F4 => "F4",
        Named::F5 => "F5",
        Named::F6 => "F6",
        Named::F7 => "F7",
        Named::F8 => "F8",
        Named::F9 => "F9",
        Named::F10 => "F10",
        Named::F11 => "F11",
        Named::F12 => "F12",
        _ => return None,
    })
}

fn named_key(name: &str) -> Option<Named> {
    Some(match name {
        "Escape" => Named::Escape,
        "Enter" => Named::Enter,
        "Tab" => Named::Tab,
        "Backspace" => Named::Backspace,
        "Delete" => Named::Delete,
        "Insert" => Named::Insert,
        "Home" => Named::Home,
        "End" => Named::End,
        "PageUp" => Named::PageUp,
        "PageDown" => Named::PageDown,
        "ArrowUp" => Named::ArrowUp,
        "ArrowDown" => Named::ArrowDown,
        "ArrowLeft" => Named::ArrowLeft,
        "ArrowRight" => Named::ArrowRight,
        "F1" => Named::F1,
        "F2" => Named::F2,
        "F3" => Named::F3,
        "F4" => Named::F4,
        "F5" => Named::F5,
        "F6" => Named::F6,
        "F7" => Named::F7,
        "F8" => Named::F8,
        "F9" => Named::F9,
        "F10" => Named::F10,
        "F11" => Named::F11,
        "F12" => Named::F12,
        _ => return None,
    })
}

/// Modifier-only presses shouldn't end a capture session.
#[must_use]
pub fn is_modifier_key(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            Named::Shift
                | Named::Alt
                | Named::Control
                | Named::Super
                | Named::Meta
                | Named::AltGraph
        )
    )
}

/// Build a `KeyBind` from a live key press.
#[must_use]
pub fn bind_from_press(modifiers: Modifiers, key: Key) -> KeyBind {
    let mut mods = Vec::new();
    if modifiers.control() {
        mods.push(Modifier::Ctrl);
    }
    if modifiers.alt() {
        mods.push(Modifier::Alt);
    }
    if modifiers.shift() {
        mods.push(Modifier::Shift);
    }
    if modifiers.logo() {
        mods.push(Modifier::Super);
    }
    KeyBind {
        modifiers: mods,
        key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_round_trips() {
        for (_, b) in defaults() {
            let s = format_binding(&b);
            let parsed = parse_binding(&s).expect(&s);
            assert!(parsed.matches(
                {
                    let mut m = Modifiers::empty();
                    for x in &b.modifiers {
                        m |= match x {
                            Modifier::Ctrl => Modifiers::CTRL,
                            Modifier::Alt => Modifiers::ALT,
                            Modifier::Shift => Modifiers::SHIFT,
                            Modifier::Super => Modifiers::LOGO,
                        };
                    }
                    m
                },
                &b.key,
                None
            ));
        }
    }

    #[test]
    fn parses_named_and_char_keys() {
        let esc = parse_binding("Escape").unwrap();
        assert_eq!(esc.key, Key::Named(Named::Escape));
        assert_eq!(esc.modifiers.len(), 0);

        let b = parse_binding("Ctrl+Alt+ArrowLeft").unwrap();
        assert_eq!(b.key, Key::Named(Named::ArrowLeft));
        assert_eq!(b.modifiers.len(), 2);
    }
}
