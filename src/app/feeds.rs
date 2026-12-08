//! Feeds page: subscribed feeds sidebar + article list. Hosts the reader
//! pane when an article is open.

use cosmic::Element;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, container, text, toggler};

use super::{App, ListPane, Message};
use crate::models::Article;

impl App {
    pub(crate) fn view_feeds(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();

        // --- feed sidebar ------------------------------------------------
        let mut sidebar = widget::column::with_capacity(8).spacing(spacing.space_xxs);
        sidebar = sidebar.push(feed_row(
            "All articles",
            i64::try_from(self.articles.len()).unwrap_or(i64::MAX),
            self.selected_feed.is_none(),
            None,
        ));

        for sub in &self.subscriptions {
            sidebar = sidebar.push(feed_row(
                &sub.title,
                sub.unread,
                self.selected_feed == Some(sub.id),
                Some(sub.id),
            ));
        }

        let sidebar = container(widget::scrollable(sidebar))
            .width(Length::Fixed(240.0))
            .height(Length::Fill)
            .class(cosmic::theme::Container::List);

        // --- article list ------------------------------------------------
        let mut list = widget::column::with_capacity(8).spacing(spacing.space_xxs);
        if self.articles.is_empty() {
            list = list.push(
                container(
                    text::body(if self.subscriptions.is_empty() {
                        "No subscriptions yet. Discover feeds to subscribe to."
                    } else if self.unread_only {
                        "All caught up. Turn off 'Unread only' to browse read articles."
                    } else {
                        "No articles. Try refreshing."
                    }),
                )
                .center(Length::Fill),
            );
        } else {
            for (i, article) in self.articles.iter().enumerate() {
                let selected =
                    self.pane == ListPane::Articles && self.article_cursor == Some(i);
                list = list.push(article_row(article, selected));
            }
        }

        let mut toolbar = widget::row::with_capacity(5)
            .push(
                widget::row::with_capacity(4)
                    .push(text::body("Unread only"))
                    .push(toggler(self.unread_only).on_toggle(Message::ToggleUnreadOnly))
                    .spacing(spacing.space_xs)
                    .align_y(Alignment::Center),
            )
            .push(widget::space::horizontal())
            .push(text::caption(&self.refresh_status))
            .push(
                button::standard("Refresh")
                    .on_press(Message::RefreshNow),
            )
            .push(button::text("Mark all read").on_press(Message::MarkAllRead));

        // Unsubscribe applies to the selected feed; "All articles" has none.
        if let Some(feed_id) = self.selected_feed {
            toolbar = toolbar.push(
                button::icon(widget::icon::from_name("edit-delete-symbolic").handle())
                    .on_press(Message::AskUnsubscribe(feed_id)),
            );
        }

        let toolbar = toolbar
            .spacing(spacing.space_s)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let articles_pane = widget::column::with_capacity(8)
            .push(toolbar)
            .push(
                widget::scrollable(list)
                    .id(self.articles_scroll_id.clone()),
            )
            .spacing(spacing.space_m)
            .padding(spacing.space_s)
            .width(Length::Fill)
            .height(Length::Fill);

        Element::from(
            widget::row::with_capacity(2)
                .push(sidebar)
                .push(articles_pane)
                .spacing(spacing.space_s)
                .width(Length::Fill)
                .height(Length::Fill),
        )
    }
}

fn feed_row(
    title: &str,
    unread: i64,
    selected: bool,
    feed_id: Option<i64>,
) -> Element<'_, Message> {
    let spacing = cosmic::theme::spacing();
    let mut row = widget::row::with_capacity(3)
        .push(text::body(title).width(Length::Fill))
        .align_y(Alignment::Center)
        .spacing(spacing.space_xs);

    if unread > 0 {
        row = row.push(
            container(text::caption(unread.to_string()))
                .padding([2, 8])
                .class(cosmic::theme::Container::Primary),
        );
    }

    let button = button::custom(row)
        .width(Length::Fill)
        .class(if selected {
            cosmic::theme::Button::Standard
        } else {
            cosmic::theme::Button::Text
        })
        .on_press(Message::SelectFeed(feed_id));

    container(button)
        .padding([spacing.space_xxs, spacing.space_xs])
        .width(Length::Fill)
        .into()
}

/// One article entry in a list: title + meta + summary snippet, with a
/// pin/unpin icon button. Shared by the feeds list and the pins page.
pub(crate) fn article_row(article: &Article, selected: bool) -> Element<'_, Message> {
    let spacing = cosmic::theme::spacing();

    let title_style = if article.read {
        text::body(article.title.clone())
    } else {
        text::body(article.title.clone()).font(cosmic::font::semibold())
    };

    let mut meta = String::new();
    if let Some(ts) = article.published_at {
        meta.push_str(&format_timestamp(ts));
    }
    if !article.feed_title.is_empty() {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push_str(&article.feed_title);
    }

    let mut row = widget::column::with_capacity(8)
        .push(title_style)
        .push(text::caption(meta))
        .spacing(spacing.space_xxs)
        .width(Length::Fill);

    if let Some(summary) = article
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let snippet: String = strip_tags(summary).chars().take(140).collect();
        row = row.push(text::caption(snippet));
    }

    let pin = button::icon(
        widget::icon::from_name(if article.starred {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        })
        .handle(),
    )
    .on_press(Message::SetPinned(article.id, !article.starred));

    widget::row::with_capacity(2)
        .push(
            button::custom(container(row).width(Length::Fill))
                .class(if selected {
                    cosmic::theme::Button::Standard
                } else {
                    cosmic::theme::Button::Text
                })
                .width(Length::Fill)
                .on_press(Message::OpenArticle(article.id)),
        )
        .push(pin)
        .align_y(Alignment::Center)
        .spacing(spacing.space_xxs)
        .width(Length::Fill)
        .into()
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_timestamp(ts: i64) -> String {
    jiff::Timestamp::from_second(ts).map_or_else(
        |_| String::new(),
        |t| t.strftime("%Y-%m-%d %H:%M").to_string(),
    )
}
