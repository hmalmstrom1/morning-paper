//! Discover page: filterable catalog of discoverable feeds shown as
//! subscribe-able cards.

use cosmic::Element;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, container, dropdown, text, text_input};

use super::{App, ManualAdd, Message};
use crate::models::CatalogFeed;

impl App {
    pub(crate) fn view_discover(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();

        // --- toolbar -----------------------------------------------------
        let search = text_input("Search feeds by title or URL…", &self.search)
            .id(self.search_input_id.clone())
            .on_input(Message::SearchChanged)
            .width(Length::Fill);

        let mut region_names: Vec<String> = Vec::with_capacity(self.regions.len() + 1);
        region_names.push("All regions".into());
        for (name, count) in &self.regions {
            region_names.push(format!("{name} ({count})"));
        }
        let region = dropdown(
            region_names,
            Some(self.region_index),
            Message::RegionChanged,
        )
        .width(Length::Fixed(240.0));

        let mut category_names: Vec<String> = Vec::with_capacity(self.topics.len() + 1);
        category_names.push("All categories".into());
        for (name, count) in &self.topics {
            category_names.push(format!("{name} ({count})"));
        }
        let category = dropdown(
            category_names,
            Some(self.category_index),
            Message::CategoryChanged,
        )
        .width(Length::Fixed(240.0));

        let mut sync_button = button::text("Syncing…");
        if !self.catalog_syncing {
            sync_button = button::text("Re-sync catalog").on_press(Message::SyncCatalog);
        }

        // flex_row wraps controls onto a second line on narrow windows;
        // the Fill-width items (search field, sync-button container) share
        // whatever space is left on each line.
        let toolbar = widget::flex_row(vec![
            search.into(),
            region.into(),
            category.into(),
            container(sync_button)
                .align_x(cosmic::iced::alignment::Horizontal::Right)
                .width(Length::Fill)
                .into(),
        ])
        .min_item_width(280.0)
        .width(Length::Fill)
        .row_spacing(spacing.space_s)
        .column_spacing(spacing.space_s)
        .align_items(Alignment::Center);

        // --- feed list ---------------------------------------------------
        let mut list = widget::column::with_capacity(8).spacing(spacing.space_xs);

        if let Some(err) = &self.catalog_error {
            list = list.push(
                container(text::body(format!("Catalog error: {err}")))
                    .padding(spacing.space_s)
                    .width(Length::Fill),
            );
        }

        if let Some(msg) = &self.status_message {
            list = list.push(
                container(text::body(msg.clone()))
                    .padding(spacing.space_s)
                    .width(Length::Fill),
            );
        }

        if self.catalog.is_empty() && !self.catalog_syncing {
            list = list.push(
                container(
                    widget::column::with_capacity(8)
                        .push(text::title3("No feeds discovered yet"))
                        .push(text::body(
                            "Run a catalog sync to fetch feed lists from the public catalogs — \
                             or paste a feed URL above.",
                        ))
                        .push(
                            button::suggested("Sync catalog now").on_press(Message::SyncCatalog),
                        )
                        .spacing(spacing.space_m)
                        .align_x(Alignment::Center),
                )
                .center(Length::Fill),
            );
        }

        for feed in &self.catalog {
            list = list.push(feed_card(feed));
        }

        let content = widget::column::with_capacity(8)
            .push(toolbar)
            .push(self.view_manual_add())
            .push(widget::scrollable(list))
            .spacing(spacing.space_m)
            .padding(spacing.space_s)
            .width(Length::Fill)
            .height(Length::Fill);

        Element::from(content)
    }

    /// The "paste a feed URL" row: text input, Add button, inline error.
    /// Enter in the input also submits.
    fn view_manual_add(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();

        let url_input = text_input(
            "Paste a feed or site URL to subscribe…",
            &self.manual_feed_url,
        )
        .on_input(Message::ManualFeedUrlChanged)
        .on_submit(|_| Message::AddManualFeed)
        .width(Length::Fill);

        let mut add_button = button::standard("Adding…");
        if !matches!(self.manual_add, ManualAdd::Adding) {
            add_button = button::standard("Add feed");
            if !self.manual_feed_url.trim().is_empty() {
                add_button = add_button.on_press(Message::AddManualFeed);
            }
        }

        let mut row = widget::column::with_capacity(2)
            .push(
                widget::row::with_capacity(2)
                    .push(url_input)
                    .push(add_button)
                    .spacing(spacing.space_s)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            )
            .spacing(spacing.space_xxs)
            .width(Length::Fill);

        if let ManualAdd::Failed(err) = &self.manual_add {
            row = row.push(text::caption(format!("Could not add feed: {err}")));
        }

        row.into()
    }
}

fn feed_card(feed: &CatalogFeed) -> Element<'_, Message> {
    let spacing = cosmic::theme::spacing();

    let title = if feed.title.is_empty() {
        crate::normalize::url_label(&feed.url)
    } else {
        feed.title.clone()
    };

    let mut meta = widget::row::with_capacity(4).spacing(spacing.space_xs).align_y(Alignment::Center);
    if !feed.category.is_empty() {
        meta = meta.push(
            container(text::caption(feed.category.clone()))
                .padding([spacing.space_xxs, spacing.space_xs])
                .class(cosmic::theme::Container::Secondary),
        );
    }
    meta = meta.push(text::caption(feed.source.replace(',', ", ")));

    let description = feed
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .unwrap_or(feed.url.as_str());

    let action: Element<'_, Message> = if feed.subscribed {
        button::standard("Subscribed")
            .on_press(Message::Unsubscribe(feed.normalized_url.clone()))
            .into()
    } else {
        button::suggested("Subscribe")
            .on_press(Message::Subscribe(
                feed.id,
                feed.normalized_url.clone(),
            ))
            .into()
    };

    let card = widget::row::with_capacity(3)
        .push(
            widget::column::with_capacity(8)
                .push(text::body(title).font(cosmic::font::semibold()))
                .push(meta)
                .push(text::caption(description.to_string()))
                .spacing(spacing.space_xxs)
                .width(Length::Fill),
        )
        .push(widget::space::horizontal())
        .push(action)
        .spacing(spacing.space_s)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    container(card)
        .padding(spacing.space_s)
        .width(Length::Fill)
        .class(cosmic::theme::Container::Card)
        .into()
}
