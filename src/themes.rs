//! Reading themes: color palettes applied to the article reader pane,
//! independent of the app-wide COSMIC theme.
#![allow(clippy::unreadable_literal)] // 0xRRGGBB literals are more readable without separators

use cosmic::iced::Color;

use crate::models::ReadingThemeName;

/// Colors applied to the article reader.
#[derive(Debug, Clone, Copy)]
pub struct ReadingPalette {
    pub bg: Color,
    pub surface: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
}

#[allow(clippy::cast_precision_loss)] // components are masked to 0xFF, lossless in f32
const fn rgb(hex: u32) -> Color {
    Color::from_rgb(
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    )
}

pub const LIGHT: ReadingPalette = ReadingPalette {
    bg: rgb(0xffffff),
    surface: rgb(0xf4f4f4),
    text: rgb(0x1c1c1e),
    muted: rgb(0x6e6e73),
    accent: rgb(0x0a84ff),
};

pub const DARK: ReadingPalette = ReadingPalette {
    bg: rgb(0x14141a),
    surface: rgb(0x1e1e26),
    text: rgb(0xe8e8ee),
    muted: rgb(0x9a9aa6),
    accent: rgb(0x5e9cec),
};

pub const SEPIA: ReadingPalette = ReadingPalette {
    bg: rgb(0xf4ecd8),
    surface: rgb(0xece1c8),
    text: rgb(0x4a3f2a),
    muted: rgb(0x8a7d5f),
    accent: rgb(0x9c6b1f),
};

/// Newsprint: bright paper, dense ink, restrained accent.
pub const NEWSPAPER: ReadingPalette = ReadingPalette {
    bg: rgb(0xf9f9f6),
    surface: rgb(0xefefea),
    text: rgb(0x111111),
    muted: rgb(0x555555),
    accent: rgb(0x1a4f8b),
};

/// Book: warm parchment, softer contrast.
pub const BOOK: ReadingPalette = ReadingPalette {
    bg: rgb(0xf6f1e7),
    surface: rgb(0xede5d5),
    text: rgb(0x33291e),
    muted: rgb(0x7d6f5a),
    accent: rgb(0x74563a),
};

/// Slate: cool mid-gray "night mode" that is lighter than full dark.
pub const SLATE: ReadingPalette = ReadingPalette {
    bg: rgb(0x2b3138),
    surface: rgb(0x363d46),
    text: rgb(0xd9dee4),
    muted: rgb(0x98a2ac),
    accent: rgb(0x7aa2d4),
};

impl ReadingThemeName {
    /// Resolve to a palette. `custom` provides (bg, text, accent) for `Custom`;
    /// `system` provides the theme to mirror for `System`.
    #[must_use]
    pub fn palette(
        &self,
        system: &cosmic::Theme,
        custom_bg: Option<Color>,
        custom_text: Option<Color>,
        custom_accent: Option<Color>,
    ) -> ReadingPalette {
        match self {
            Self::Light => LIGHT,
            Self::Dark => DARK,
            Self::Sepia => SEPIA,
            Self::Newspaper => NEWSPAPER,
            Self::Book => BOOK,
            Self::Slate => SLATE,
            Self::Custom => ReadingPalette {
                bg: custom_bg.unwrap_or(BOOK.bg),
                surface: custom_bg.unwrap_or(BOOK.surface),
                text: custom_text.unwrap_or(BOOK.text),
                muted: custom_text.unwrap_or(BOOK.muted),
                accent: custom_accent.unwrap_or(BOOK.accent),
            },
            Self::System => {
                let c = system.cosmic();
                ReadingPalette {
                    bg: c.bg_color().into(),
                    surface: c.primary(false).base.into(),
                    text: c.on_bg_color().into(),
                    muted: c.on_bg_color().into(),
                    accent: c.accent.base.into(),
                }
            }
        }
    }
}

/// Parse a `#rrggbb` or `#rgb` hex color.
#[must_use]
pub fn parse_hex(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    let (r, g, b) = match s.len() {
        6 => (
            u8::from_str_radix(&s[0..2], 16).ok()?,
            u8::from_str_radix(&s[2..4], 16).ok()?,
            u8::from_str_radix(&s[4..6], 16).ok()?,
        ),
        3 => (
            u8::from_str_radix(&s[0..1], 16).ok()? * 17,
            u8::from_str_radix(&s[1..2], 16).ok()? * 17,
            u8::from_str_radix(&s[2..3], 16).ok()? * 17,
        ),
        _ => return None,
    };
    Some(Color::from_rgb8(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_colors() {
        assert_eq!(parse_hex("#ffffff"), Some(Color::WHITE));
        assert_eq!(parse_hex("fff"), Some(Color::WHITE));
        assert_eq!(parse_hex("#000"), Some(Color::BLACK));
        assert!(parse_hex("nope").is_none());
    }
}
