//! Panel applet: unread badge in the COSMIC panel, headline popup, periodic
//! background refresh, and optional desktop notifications.

use std::borrow::Cow;

use cosmic::app::{Core, Task};
use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::iced::core::window;
use cosmic::iced::time::Duration;
use cosmic::iced::window::Id;
use cosmic::iced::{Alignment, Length, Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::widget::{self, button, container, text};
use cosmic::{Element, executor};

use crate::config::Settings;
use crate::db;
use crate::refresh::{self, RefreshOutcome};
use crate::status::{self, StatusData};
use crate::{APPLET_ID, APP_ID};

const POPUP_MAX_ARTICLES: usize = 12;

pub struct Applet {
    core: Core,
    popup: Option<Id>,
    data: StatusData,
    refreshing: bool,
    settings: Settings,
}

#[derive(Clone, Debug)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    RefreshTick(cosmic::iced::time::Instant),
    RefreshNow,
    RefreshDone(std::result::Result<RefreshOutcome, String>),
    DataLoaded(StatusData),
    MarkAllRead,
    OpenArticle(i64, String),
    OpenApp,
    ConfigUpdated(Settings),
}

impl cosmic::Application for Applet {
    type Executor = executor::multi::Executor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APPLET_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<Message>) {
        let applet = Applet {
            core,
            popup: None,
            data: StatusData::default(),
            refreshing: false,
            settings: Settings::load().0,
        };
        (
            applet,
            cosmic::task::batch(vec![
                cosmic::task::message(Message::RefreshNow),
                cosmic::task::future(async { load_data() })
                    .map(|d| cosmic::Action::App(Message::DataLoaded(d))),
            ]),
        )
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        let (settings, _config) = Settings::load();
        let mut subs = vec![
            cosmic_config::config_subscription(
                0,
                std::borrow::Cow::Borrowed(APP_ID),
                Settings::VERSION,
            )
            .map(|u: cosmic_config::Update<Settings>| Message::ConfigUpdated(u.config)),
        ];

        if settings.refresh_interval_mins > 0 {
            subs.push(
                cosmic::iced::time::every(Duration::from_secs(
                    settings.refresh_interval_mins.max(1) * 60,
                ))
                .map(Message::RefreshTick),
            );
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Surface(a));
            }
            Message::PopupClosed(id) => {
                if self.popup.as_ref() == Some(&id) {
                    self.popup = None;
                }
            }
            Message::TogglePopup => {} // handled in view via surface actions
            Message::RefreshTick(_) | Message::RefreshNow => {
                if !self.refreshing {
                    self.refreshing = true;
                    return cosmic::task::future(async {
                        refresh::refresh_all(&db::db_path())
                            .await
                            .map_err(|e| e.to_string())
                    })
                    .map(|r| cosmic::Action::App(Message::RefreshDone(r)));
                }
            }
            Message::RefreshDone(result) => {
                self.refreshing = false;
                if let Ok(outcome) = &result
                    && outcome.new_articles > 0
                {
                    status::notify_new(outcome);
                }
                return cosmic::task::future(async { load_data() })
                    .map(|d| cosmic::Action::App(Message::DataLoaded(d)));
            }
            Message::DataLoaded(data) => {
                self.data = data;
            }
            Message::MarkAllRead => {
                let _ = status::mark_all_read();
                return cosmic::task::future(async { load_data() })
                    .map(|d| cosmic::Action::App(Message::DataLoaded(d)));
            }
            Message::OpenArticle(id, url) => {
                status::open_article(id, &url);
            }
            Message::OpenApp => {
                status::open_app();
            }
            Message::ConfigUpdated(update) => {
                // Subscription interval adapts on next Subscription rebuild;
                // refresh data now so the popup reflects any changes.
                self.settings = update;
                return cosmic::task::future(async { load_data() })
                    .map(|d| cosmic::Action::App(Message::DataLoaded(d)));
            }
        }
        cosmic::task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let have_popup = self.popup;
        let unread = self.data.unread;
        let suggested = self.core.applet.suggested_size(true);

        let icon = widget::icon(
            widget::icon::from_name("com.github.heathm.MorningPaper-symbolic")
                .fallback(Some(widget::icon::IconFallback::Names(vec![
                    Cow::Borrowed("application-rss+xml-symbolic"),
                    Cow::Borrowed("feed-subscribe"),
                    Cow::Borrowed("application-rss+xml"),
                ])))
                .handle(),
        )
        .class(cosmic::theme::Svg::custom(|theme| {
            cosmic::iced::widget::svg::Style {
                color: Some(theme.cosmic().background(theme.transparent).on.into()),
            }
        }))
        .width(Length::Fixed(f32::from(suggested.0)))
        .height(Length::Fixed(f32::from(suggested.1)));

        let btn = self
            .core
            .applet
            .button_from_element(icon, true)
            .on_press_with_rectangle(move |offset, bounds| {
                if let Some(id) = have_popup {
                    Message::Surface(destroy_popup(id))
                } else {
                    Message::Surface(app_popup::<Applet>(
                        |_| cosmic::surface::action::LiveSettings::default(),
                        move |state: &mut Applet| {
                            let new_id = Id::unique();
                            state.popup = Some(new_id);
                            let mut popup_settings = state.core.applet.get_popup_settings(
                                state.core.main_window_id().unwrap_or(Id::RESERVED),
                                new_id,
                                None,
                                None,
                                None,
                            );
                            #[allow(clippy::cast_possible_truncation)]
                            {
                                popup_settings.positioner.anchor_rect = Rectangle {
                                    x: (bounds.x - offset.x) as i32,
                                    y: (bounds.y - offset.y) as i32,
                                    width: bounds.width as i32,
                                    height: bounds.height as i32,
                                };
                            }
                            popup_settings
                        },
                        Some(Box::new(|state: &Applet| state.popup_view())),
                    ))
                }
            });

        let content: Element<'_, Message> = if unread > 0 {
            let badge_text = if unread > 99 {
                String::from("99+")
            } else {
                unread.to_string()
            };
            cosmic::iced::widget::stack![
                Element::from(btn),
                container(
                    container(text::caption(badge_text))
                        .padding([0, 4])
                        .class(cosmic::theme::Container::Primary)
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
            ]
            .into()
        } else {
            btn.into()
        };

        let with_tooltip = self.core.applet.applet_tooltip::<Message>(
            content,
            "Morning Paper",
            self.popup.is_some(),
            Message::Surface,
            None,
        );

        Element::from(self.core.applet.autosize_window(with_tooltip))
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

impl Applet {
    /// The popup content, rendered through the `app_popup` surface action.
    fn popup_view(&self) -> Element<'_, cosmic::Action<Message>> {
        let spacing = cosmic::theme::spacing();

        let mut list = widget::column::with_capacity(8).spacing(spacing.space_xxs);

        if self.data.latest.is_empty() {
            list = list.push(
                container(text::body("No unread articles")).padding(spacing.space_s),
            );
        } else {
            for article in self.data.latest.iter().take(POPUP_MAX_ARTICLES) {
                list = list.push(
                    button::custom(
                        widget::column::with_capacity(8)
                            .push(text::body(article.title.clone()))
                            .push(text::caption(article.feed_title.clone()))
                            .spacing(2),
                    )
                    .class(cosmic::theme::Button::Text)
                    .width(Length::Fill)
                    .on_press(Message::OpenArticle(article.id, article.url.clone())),
                );
            }
        }

        let unread_label = format!("{} unread", self.data.unread);
        let footer = widget::row::with_capacity(4)
            .push(text::caption(unread_label))
            .push(widget::space::horizontal())
            .push(button::text("Refresh").on_press(Message::RefreshNow))
            .push(button::text("Mark all read").on_press(Message::MarkAllRead))
            .push(button::suggested("Open Morning Paper").on_press(Message::OpenApp))
            .spacing(spacing.space_xs)
            .align_y(Alignment::Center);

        let content = widget::column::with_capacity(8)
            .push(widget::container(widget::scrollable(list)).max_height(380.0))
            .push(footer)
            .spacing(spacing.space_s)
            .padding(spacing.space_s)
            .width(Length::Fixed(400.0));

        Element::from(self.core.applet.popup_container(content)).map(cosmic::Action::App)
    }
}

fn load_data() -> StatusData {
    status::load_status(i64::try_from(POPUP_MAX_ARTICLES).unwrap_or(i64::MAX))
}
