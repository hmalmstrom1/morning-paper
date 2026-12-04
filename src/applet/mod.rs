//! Panel applet: unread badge in the COSMIC panel, headline popup, periodic
//! background refresh, and optional desktop notifications.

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
use crate::db::{self, Database};
use crate::models::Article;
use crate::refresh::{self, RefreshOutcome};
use crate::{APPLET_ID, APP_ID};

const POPUP_MAX_ARTICLES: usize = 12;

#[derive(Debug, Default, Clone)]
pub struct AppletData {
    pub unread: i64,
    pub latest: Vec<Article>,
}

pub struct Applet {
    core: Core,
    popup: Option<Id>,
    data: AppletData,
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
    DataLoaded(AppletData),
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
            data: AppletData::default(),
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
                    notify(outcome);
                }
                return cosmic::task::future(async { load_data() })
                    .map(|d| cosmic::Action::App(Message::DataLoaded(d)));
            }
            Message::DataLoaded(data) => {
                self.data = data;
            }
            Message::MarkAllRead => {
                if let Ok(db) = Database::open() {
                    let _ = db.mark_all_read(None);
                }
                return cosmic::task::future(async { load_data() })
                    .map(|d| cosmic::Action::App(Message::DataLoaded(d)));
            }
            Message::OpenArticle(id, url) => {
                if self.settings.open_applet_links_in_app {
                    // Single-instance: forwards `--article` to the running
                    // app (or spawns it) which opens the reader.
                    let _ = std::process::Command::new("morning-paper")
                        .arg("--article")
                        .arg(id.to_string())
                        .spawn();
                } else if !url.is_empty() {
                    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
                }
            }
            Message::OpenApp => {
                let _ = std::process::Command::new("morning-paper").spawn();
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

        let content = widget::row::with_capacity(2)
            .push(
                widget::icon::from_name("feed-symbolic")
                    .symbolic(true)
                    .icon(),
            )
            .push_maybe((unread > 0).then(|| {
                container(text::caption(unread.to_string()))
                    .padding([1, 5])
                    .class(cosmic::theme::Container::Primary)
            }))
            .spacing(4)
            .align_y(Alignment::Center);

        let btn = self
            .core
            .applet
            .button_from_element(content, true)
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

        Element::from(self.core.applet.applet_tooltip::<Message>(
            btn,
            "Morning Paper",
            self.popup.is_some(),
            Message::Surface,
            None,
        ))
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

fn load_data() -> AppletData {
    match Database::open() {
        Ok(db) => AppletData {
            unread: db.unread_count().unwrap_or_default(),
            latest: db
                .latest_unread(i64::try_from(POPUP_MAX_ARTICLES).unwrap_or(i64::MAX))
                .unwrap_or_default(),
        },
        Err(_) => AppletData::default(),
    }
}

/// Send a desktop notification for newly fetched articles, unless the user
/// opted out in settings.
fn notify(outcome: &RefreshOutcome) {
    let enabled = crate::config::get::<bool>("notifications_enabled").unwrap_or(true);
    if !enabled {
        return;
    }
    let body = if outcome.new_titles.len() <= 3 {
        outcome.new_titles.join("\n")
    } else {
        format!(
            "{}\n…and {} more",
            outcome.new_titles[..3].join("\n"),
            outcome.new_articles - 3
        )
    };
    let _ = notify_rust::Notification::new()
        .appname("Morning Paper")
        .summary(&format!("{} new articles", outcome.new_articles))
        .body(&body)
        .icon("feed-symbolic")
        .show();
}
