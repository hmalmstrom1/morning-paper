//! Pins page: saved (starred) articles across all subscriptions, with a
//! local text search over the stored titles, summaries, and bodies.

use cosmic::Element;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, container, text, text_input};

use super::feeds::article_row;
use super::{App, Message};

impl App {
    pub(crate) fn view_pins(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();

        let search = text_input("Search pinned articles…", &self.pin_search)
            .id(self.pin_search_id.clone())
            .on_input(Message::PinSearchChanged)
            .width(Length::Fixed(360.0));

        let mut list = widget::column::with_capacity(8).spacing(spacing.space_xxs);
        if self.pins.is_empty() {
            list = list.push(
                container(text::body(if self.pin_search.is_empty() {
                    "No pinned articles yet. Use the star on any article to save it here."
                } else {
                    "No pinned articles match your search."
                }))
                .center(Length::Fill),
            );
        } else {
            for (i, article) in self.pins.iter().enumerate() {
                list = list.push(article_row(article, self.article_cursor == Some(i)));
            }
        }

        let header = widget::row::with_capacity(3)
            .push(text::title3("Pinned articles"))
            .push(widget::space::horizontal())
            .push(search)
            .spacing(spacing.space_s)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        Element::from(
            widget::column::with_capacity(2)
                .push(header)
                .push(widget::scrollable(list).id(self.pins_scroll_id.clone()))
                .spacing(spacing.space_m)
                .padding(spacing.space_s)
                .width(Length::Fill)
                .height(Length::Fill),
        )
    }
}
