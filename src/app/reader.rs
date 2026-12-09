//! Reader pane: displays an article in text-only or rich (markdown) mode,
//! with reading themes applied to the pane.

use cosmic::Element;
use cosmic::iced::{self, Alignment, Length};
use cosmic::widget::{self, button, container, dropdown, markdown, text};

use super::{App, Message, WebFetch};
use crate::models::{READING_THEMES, ReadingMode};
use crate::themes;

const MODE_NAMES: &[&str] = &["Rich", "Text", "Raw", "Web"];

impl App {
    #[allow(clippy::too_many_lines)] // view fns grow with widget count
    pub(crate) fn view_reader(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        let Some(reader) = &self.reader else {
            return container(text::body("No article"))
                .center(Length::Fill)
                .into();
        };

        // --- toolbar -----------------------------------------------------
        let mode_idx = match reader.mode {
            ReadingMode::Rich => 0,
            ReadingMode::Text => 1,
            ReadingMode::Raw => 2,
            ReadingMode::Web => 3,
        };

        let theme_names: Vec<String> = READING_THEMES.iter().map(ToString::to_string).collect();
        let theme_idx = READING_THEMES
            .iter()
            .position(|t| *t == self.settings.reading_theme)
            .unwrap_or(0);

        let toolbar = widget::row::with_capacity(7)
            .push(button::text("Back").on_press(Message::BackToList))
            .push(widget::space::horizontal())
            .push(dropdown(
                MODE_NAMES,
                Some(mode_idx),
                |i| {
                    Message::SetReadingMode(match i {
                        1 => ReadingMode::Text,
                        2 => ReadingMode::Raw,
                        3 => ReadingMode::Web,
                        _ => ReadingMode::Rich,
                    })
                },
            ))
            .push(dropdown(
                theme_names,
                Some(theme_idx),
                Message::SetReadingTheme,
            ))
            .push(
                button::icon(
                    widget::icon::from_name(if reader.article.starred {
                        "starred-symbolic"
                    } else {
                        "non-starred-symbolic"
                    })
                    .handle(),
                )
                .on_press(Message::ToggleStar),
            )
            .push(
                button::text(if reader.article.read {
                    "Mark unread"
                } else {
                    "Mark read"
                })
                .on_press(Message::ToggleRead),
            )
            .push(
                button::suggested("Open in browser")
                    .on_press(Message::OpenInBrowser(reader.article.url.clone())),
            )
            .spacing(spacing.space_s)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        // --- article content ---------------------------------------------
        let palette = self.settings.reading_theme.palette(
            &cosmic::theme::active(),
            themes::parse_hex(&self.settings.custom_bg),
            themes::parse_hex(&self.settings.custom_text),
            themes::parse_hex(&self.settings.custom_accent),
        );

        let mut meta = widget::row::with_capacity(4).spacing(spacing.space_xs);
        if let Some(author) = &reader.article.author {
            meta = meta.push(text::caption(format!("by {author}")).class(palette.muted));
        }
        meta = meta.push(
            text::caption(reader.article.feed_title.clone()).class(palette.muted),
        );

        // Scrollable body content (already scrollable; not nested again).
        let body: Element<'_, Message> = match reader.mode {
            ReadingMode::Text => widget::scrollable(
                text::body(reader.plain_text.clone()).class(palette.text),
            )
            .id(self.reader_scroll_id.clone())
            .spacing(spacing.space_s)
            .into(),
            ReadingMode::Raw => widget::scrollable(
                text::body(reader.raw_source.clone())
                    .font(cosmic::font::mono())
                    .class(palette.text),
            )
            .id(self.reader_scroll_id.clone())
            .spacing(spacing.space_s)
            .into(),
            ReadingMode::Rich => md_element(
                &reader.markdown,
                self.reader_scroll_id.clone(),
                palette,
                &reader.images,
            ),
            ReadingMode::Web => match &reader.web {
                WebFetch::Ready(items) => md_element(
                    items,
                    self.reader_scroll_id.clone(),
                    palette,
                    &reader.images,
                ),
                WebFetch::Failed(err) => container(
                    widget::column::with_capacity(2)
                        .push(
                            text::body(format!("Couldn't extract the article: {err}"))
                                .class(palette.text),
                        )
                        .push(
                            text::caption(
                                "Press 'o' to open the article in your browser instead.",
                            )
                            .class(palette.muted),
                        )
                        .spacing(spacing.space_s),
                )
                .center(Length::Fill)
                .into(),
                WebFetch::NotStarted | WebFetch::Loading => container(
                    text::body("Fetching article from the web…").class(palette.muted),
                )
                .center(Length::Fill)
                .into(),
            },
        };

        let article = container(
            widget::column::with_capacity(8)
                .push(text::title2(reader.article.title.clone()).class(palette.text))
                .push(meta)
                .push(body)
                .spacing(spacing.space_m)
                .padding(spacing.space_l)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_theme| iced::widget::container::Style {
            background: Some(palette.bg.into()),
            text_color: Some(palette.text),
            ..Default::default()
        });

        Element::from(
            widget::column::with_capacity(8)
                .push(toolbar)
                .push(article)
                .padding(spacing.space_s)
                .width(Length::Fill)
                .height(Length::Fill),
        )
    }
}

/// Shared markdown body for the Rich and Web reading modes.
fn md_element<'a>(
    items: &'a [markdown::Item],
    scroll_id: cosmic::iced::core::widget::Id,
    palette: themes::ReadingPalette,
    images: &'a std::collections::HashMap<String, cosmic::widget::image::Handle>,
) -> Element<'a, Message> {
    let style = markdown::Style {
        font: iced::Font::DEFAULT,
        inline_code_highlight: markdown::Highlight {
            background: palette.surface.into(),
            border: iced::border::rounded(4),
        },
        inline_code_padding: iced::padding::left(1).right(1),
        inline_code_color: palette.text,
        inline_code_font: iced::Font::MONOSPACE,
        code_block_font: iced::Font::MONOSPACE,
        link_color: palette.accent,
    };
    let settings = markdown::Settings::with_text_size(17.0, style);
    // markdown::view_with emits Uri (String) messages for links.
    let view: iced::Element<'a, String, cosmic::Theme, cosmic::Renderer> =
        markdown::view_with(items, settings, &MdViewer { images });
    widget::scrollable(view.map(Message::OpenInBrowser))
        .id(scroll_id)
        .spacing(cosmic::theme::spacing().space_s)
        .into()
}

/// Renders markdown images from downloaded handles; falls back to iced's
/// alt-text box while an image downloads.
struct MdViewer<'a> {
    images: &'a std::collections::HashMap<String, cosmic::widget::image::Handle>,
}

impl<'a> markdown::Viewer<'a, String, cosmic::Theme, cosmic::Renderer>
    for MdViewer<'a>
{
    fn on_link_click(url: markdown::Uri) -> String {
        url
    }

    fn image(
        &self,
        settings: markdown::Settings,
        url: &'a markdown::Uri,
        _title: &'a str,
        alt: &markdown::Text,
    ) -> iced::Element<'a, String, cosmic::Theme, cosmic::Renderer> {
        if let Some(handle) = self.images.get(url.as_str()) {
            return widget::image(handle.clone())
                .width(Length::Fill)
                .content_fit(iced::ContentFit::ScaleDown)
                .into();
        }
        container(
            iced::widget::rich_text(alt.spans(settings.style))
                .on_link_click(Self::on_link_click),
        )
        .padding(settings.spacing.0)
        .class(<cosmic::Theme as markdown::Catalog>::code_block())
        .into()
    }
}
