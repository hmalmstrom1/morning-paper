//! The `morning-paper` reader application.

pub mod discover;
pub mod feeds;
pub mod pins;
pub mod reader;
pub mod settings;

use std::path::PathBuf;
use std::sync::Arc;

use cosmic::Application as _;
use cosmic::app::{Core, Task};
use cosmic::cosmic_config::{self, Config, CosmicConfigEntry};
use cosmic::iced::Subscription;
use cosmic::iced::time::Duration;
use cosmic::widget::nav_bar;
use cosmic::{Element, executor};

use crate::catalog::SyncResult;
use crate::config::Settings;
use crate::db::{self, Database};
use crate::models::{
    Article, CatalogFeed, ReadingMode, Subscription as FeedSubscription,
};
use crate::refresh::RefreshOutcome;
use crate::{APP_ID, catalog, fetch, refresh};

/// Result of a load of catalog feeds for the discover page.
#[derive(Clone, Debug)]
pub struct CatalogPage {
    pub feeds: Vec<Arc<CatalogFeed>>,
    pub regions: Vec<(String, i64)>,
    /// Topics scoped to the currently selected region.
    pub topics: Vec<(String, i64)>,
    pub total: i64,
}

/// Launch flags: `--article <id>` opens a specific article in the reader.
/// Forwarded over `DBus` by `run_single_instance` when a second instance is
/// spawned (e.g., an applet headline click).
#[derive(Debug, Clone, Default)]
pub struct Flags {
    pub article_id: Option<i64>,
    /// String form of `article_id`, sent as the action args.
    pub article_arg: Option<String>,
}

impl cosmic::app::CosmicFlags for Flags {
    type SubCommand = &'static str;
    type Args = Vec<String>;

    fn action(&self) -> Option<&&'static str> {
        static OPEN_ARTICLE: &str = "open-article";
        self.article_id.map(|_| &OPEN_ARTICLE)
    }

    fn args(&self) -> Vec<&str> {
        self.article_arg.iter().map(String::as_str).collect()
    }
}

/// Which pane of the My Feeds page j/k navigation acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListPane {
    Sidebar,
    Articles,
}

/// State of the Discover page's manual "add feed by URL" flow.
#[derive(Debug)]
pub enum ManualAdd {
    Idle,
    Adding,
    Failed(String),
}

/// Fetch/extract state for the readability "Web" reading mode — the page
/// is pulled on demand the first time the mode is activated.
#[derive(Debug)]
pub enum WebFetch {
    NotStarted,
    Loading,
    Ready(Vec<cosmic::widget::markdown::Item>),
    Failed(String),
}

#[derive(Debug)]
pub struct ReaderState {
    pub article: Article,
    /// Article ids of the list the reader was opened from — lets
    /// prev/next-article shortcuts keep working as the live list reloads.
    pub context_ids: Vec<i64>,
    /// Parsed markdown items for rich mode (built on demand).
    pub markdown: Vec<cosmic::widget::markdown::Item>,
    pub plain_text: String,
    /// Unprocessed feed content for raw mode (`content_html`, else summary).
    pub raw_source: String,
    pub mode: ReadingMode,
    pub web: WebFetch,
    /// Downloaded article images, keyed by the markdown image URL.
    /// Populated lazily by `ImageLoaded` tasks.
    pub images: std::collections::HashMap<String, cosmic::widget::image::Handle>,
}

#[derive(Clone, Debug)]
pub enum Message {
    // Navigation
    NavSelect(nav_bar::Id),
    // Discover page
    SearchChanged(String),
    RegionChanged(usize),
    CategoryChanged(usize),
    CatalogLoaded(std::result::Result<CatalogPage, String>),
    SyncCatalog,
    CatalogSyncDone(std::result::Result<SyncResult, String>),
    LoadMore,
    Subscribe(i64, String),
    Unsubscribe(String),
    /// Feeds page: trash icon on the article list — open the confirm dialog
    /// for unsubscribing from the selected subscription.
    AskUnsubscribe(i64),
    ConfirmUnsubscribe,
    CancelUnsubscribe,
    // Manual feed add (Discover page)
    ManualFeedUrlChanged(String),
    AddManualFeed,
    /// (submitted URL, outcome): the URL rides along so the input is only
    /// cleared when the user hasn't already started typing the next one.
    ManualFeedAdded(std::result::Result<(String, String), String>),
    // Feeds page
    SubscriptionsLoaded(Vec<FeedSubscription>),
    SelectFeed(Option<i64>),
    ArticlesLoaded(Vec<Article>),
    ToggleUnreadOnly(bool),
    MarkAllRead,
    // Pins page
    PinSearchChanged(String),
    PinnedLoaded(Vec<Article>),
    SetPinned(i64, bool),
    // Keyboard shortcuts
    KeyEvent {
        key: cosmic::iced::keyboard::Key,
        modifiers: cosmic::iced::keyboard::Modifiers,
        physical_key: cosmic::iced::keyboard::key::Physical,
    },
    Shortcut(crate::keybinds::Action),
    StartRebind(crate::keybinds::Action),
    ResetKeybinds,
    // Reader
    OpenArticle(i64),
    ArticleLoaded(Option<Article>),
    WebLoaded(Result<String, String>),
    /// An article image finished (or failed) downloading.
    ImageLoaded(String, Option<cosmic::widget::image::Handle>),
    /// Open a specific article via `--article`/applet activation.
    AppletOpenArticle(i64),
    BackToList,
    ToggleRead,
    ToggleStar,
    SetReadingMode(ReadingMode),
    OpenInBrowser(String),
    // Settings
    SetNotifications(bool),
    SetAppletLinksInApp(bool),
    SetRefreshInterval(u64),
    SetReadingTheme(usize),
    SetCustomColor(u8, String),
    ConfigUpdated(Settings),
    // Refresh
    RefreshNow,
    RefreshTick(cosmic::iced::time::Instant),
    RefreshDone(std::result::Result<RefreshOutcome, String>),
}

pub struct App {
    core: Core,
    nav_model: nav_bar::Model,
    nav_discover: nav_bar::Id,
    nav_feeds: nav_bar::Id,
    nav_pins: nav_bar::Id,
    nav_settings: nav_bar::Id,
    settings: Settings,
    config: Config,
    db_path: PathBuf,

    // discover
    search: String,
    region_index: usize,
    regions: Vec<(String, i64)>,
    /// Topic filter index into `topics` (0 = all topics).
    category_index: usize,
    topics: Vec<(String, i64)>,
    catalog: Vec<Arc<CatalogFeed>>,
    catalog_total: i64,
    catalog_syncing: bool,
    catalog_error: Option<String>,

    // manual feed add
    manual_feed_url: String,
    manual_add: ManualAdd,

    // feeds
    subscriptions: Vec<FeedSubscription>,
    selected_feed: Option<i64>,
    /// Subscription awaiting the unsubscribe confirmation dialog.
    confirm_unsub: Option<i64>,
    articles: Vec<Article>,
    unread_only: bool,
    // pins
    pins: Vec<Article>,
    pin_search: String,

    // keyboard
    binds: crate::keybinds::Binds,
    /// Action currently waiting for a key press to be bound to it.
    capturing: Option<crate::keybinds::Action>,
    search_input_id: cosmic::iced::core::widget::Id,
    pin_search_id: cosmic::iced::core::widget::Id,
    /// Focused pane on the My Feeds page (sidebar vs. article list).
    pane: ListPane,
    /// j/k selection index into the visible article list.
    article_cursor: Option<usize>,
    articles_scroll_id: cosmic::iced::core::widget::Id,
    pins_scroll_id: cosmic::iced::core::widget::Id,
    reader_scroll_id: cosmic::iced::core::widget::Id,

    // reader
    reader: Option<ReaderState>,
    /// Article-list context captured when `OpenArticle` fires; moved into
    /// `ReaderState` once the article loads.
    pending_reader_ctx: Vec<i64>,
    /// Article to open once its feed's list finishes loading (applet path).
    pending_open_article: Option<i64>,

    refreshing: bool,
    refresh_status: String,
    status_message: Option<String>,
}

impl App {
    /// The region filter currently applied (index 0 = all regions).
    fn selected_region(&self) -> Option<&str> {
        if self.region_index == 0 {
            None
        } else {
            self.regions
                .get(self.region_index - 1)
                .map(|(r, _)| r.as_str())
        }
    }

    /// The topic filter currently applied (index 0 = all topics).
    fn selected_topic(&self) -> Option<&str> {
        if self.category_index == 0 {
            None
        } else {
            self.topics
                .get(self.category_index - 1)
                .map(|(t, _)| t.as_str())
        }
    }

    fn reload_catalog(&self) -> Task<Message> {
        let path = self.db_path.clone();
        let search = self.search.clone();
        let region = self.selected_region().map(str::to_string);
        let topic = self.selected_topic().map(str::to_string);
        cosmic::task::future(async move {
            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<CatalogPage> {
                let db = Database::open_at(&path)?;
                let feeds = db
                    .catalog_feeds(&search, region.as_deref(), topic.as_deref(), 200, 0)?
                    .into_iter()
                    .map(Arc::new)
                    .collect();
                let regions = db.catalog_regions()?;
                let topics = db.catalog_topics(region.as_deref())?;
                let total = db.catalog_count()?;
                Ok(CatalogPage {
                    feeds,
                    regions,
                    topics,
                    total,
                })
            })
            .await;
            match result {
                Ok(Ok(page)) => Ok(page),
                Ok(Err(e)) => Err(e.to_string()),
                Err(e) => Err(e.to_string()),
            }
        })
        .map(|r: Result<CatalogPage, String>| {
            cosmic::Action::App(Message::CatalogLoaded(r))
        })
    }

    fn reload_subscriptions(&self) -> Task<Message> {
        let path = self.db_path.clone();
        cosmic::task::future(async move {
            let result = tokio::task::spawn_blocking(move || {
                Database::open_at(&path)?.subscriptions(false)
            })
            .await;
            match result {
                Ok(Ok(subs)) => subs,
                _ => Vec::new(),
            }
        })
        .map(|subs| cosmic::Action::App(Message::SubscriptionsLoaded(subs)))
    }

    fn reload_articles(&self) -> Task<Message> {
        let path = self.db_path.clone();
        let feed = self.selected_feed;
        let unread = self.unread_only;
        cosmic::task::future(async move {
            let result = tokio::task::spawn_blocking(move || {
                Database::open_at(&path)?.articles(feed, unread, false, 300)
            })
            .await;
            match result {
                Ok(Ok(a)) => a,
                _ => Vec::new(),
            }
        })
        .map(|a| cosmic::Action::App(Message::ArticlesLoaded(a)))
    }

    fn reload_pins(&self) -> Task<Message> {
        let path = self.db_path.clone();
        let search = self.pin_search.clone();
        cosmic::task::future(async move {
            let result = tokio::task::spawn_blocking(move || {
                Database::open_at(&path)?.pinned_articles(&search)
            })
            .await;
            match result {
                Ok(Ok(a)) => a,
                _ => Vec::new(),
            }
        })
        .map(|a| cosmic::Action::App(Message::PinnedLoaded(a)))
    }

    fn trigger_refresh(&self) -> Task<Message> {
        let path = self.db_path.clone();
        cosmic::task::future(async move {
            refresh::refresh_all(&path)
                .await
                .map_err(|e| e.to_string())
        })
        .map(|r| cosmic::Action::App(Message::RefreshDone(r)))
    }

    /// Ids of the article list the user is looking at right now — the pins
    /// list on the Pins page, the feed article list elsewhere.
    fn visible_article_ids(&self) -> Vec<i64> {
        let list: &[Article] = if self.nav_model.active() == self.nav_pins {
            &self.pins
        } else {
            &self.articles
        };
        list.iter().map(|a| a.id).collect()
    }

    /// Close the reader and refresh the list it came from.
    fn close_reader(&mut self) -> Task<Message> {
        self.reader = None;
        cosmic::task::batch(vec![self.reload_articles(), self.reload_subscriptions()])
    }

    /// Step to the next/previous article in the reader's captured context.
    fn step_article(&mut self, dir: isize) -> Task<Message> {
        let Some(reader) = &self.reader else {
            return cosmic::task::none();
        };
        let Some(pos) = reader
            .context_ids
            .iter()
            .position(|id| *id == reader.article.id)
        else {
            return cosmic::task::none();
        };
        match pos
            .checked_add_signed(dir)
            .and_then(|n| reader.context_ids.get(n))
        {
            Some(id) => cosmic::task::message(Message::OpenArticle(*id)),
            None => cosmic::task::none(),
        }
    }

    /// j/k outside the reader: move the selection within the focused pane —
    /// subscriptions in the feeds sidebar, articles in the article list
    /// (or the pins list on the Pins page).
    #[allow(clippy::cast_precision_loss)]
    fn move_cursor(&mut self, dir: isize) -> Task<Message> {
        let on_feeds = self.nav_model.active() == self.nav_feeds;
        let on_pins = self.nav_model.active() == self.nav_pins;

        if on_feeds && self.pane == ListPane::Sidebar {
            let count = self.subscriptions.len() + 1; // +1 for "All articles"
            let cur = self.selected_feed.map_or(0, |id| {
                self.subscriptions
                    .iter()
                    .position(|s| s.id == id)
                    .map_or(0, |p| p + 1)
            });
            let Some(next) = cur.checked_add_signed(dir).filter(|n| *n < count) else {
                return cosmic::task::none();
            };
            let feed = if next == 0 {
                None
            } else {
                Some(self.subscriptions[next - 1].id)
            };
            return cosmic::task::message(Message::SelectFeed(feed));
        }

        if !on_feeds && !on_pins {
            return cosmic::task::none();
        }
        let len = if on_pins {
            self.pins.len()
        } else {
            self.articles.len()
        };
        if len == 0 {
            return cosmic::task::none();
        }
        let next = self.article_cursor.map_or_else(
            || if dir < 0 { len - 1 } else { 0 },
            |c| c.checked_add_signed(dir).unwrap_or(0).min(len - 1),
        );
        self.article_cursor = Some(next);

        let scroll_id = if on_pins {
            self.pins_scroll_id.clone()
        } else {
            self.articles_scroll_id.clone()
        };
        let y = if len > 1 {
            next as f32 / (len - 1) as f32
        } else {
            0.0
        };
        cosmic::iced::widget::scrollable::snap_to(
            scroll_id,
            cosmic::iced::widget::scrollable::RelativeOffset { x: None, y: Some(y) },
        )
    }

    /// Alt+Right: descend one level — sidebar → article list → reader —
    /// and step forward through articles once inside the reader.
    fn forward(&mut self) -> Task<Message> {
        if self.reader.is_some() {
            return self.step_article(1);
        }
        if self.nav_model.active() == self.nav_feeds && self.pane == ListPane::Sidebar {
            self.pane = ListPane::Articles;
            return cosmic::task::none();
        }
        self.open_cursor_article()
    }

    /// Enter: open the cursor-selected article (first row when unset).
    fn open_cursor_article(&mut self) -> Task<Message> {
        let ids = self.visible_article_ids();
        let idx = self
            .article_cursor
            .unwrap_or(0)
            .min(ids.len().saturating_sub(1));
        match ids.get(idx) {
            Some(id) => cosmic::task::message(Message::OpenArticle(*id)),
            None => cosmic::task::none(),
        }
    }

    /// Spawn download tasks for every image referenced by the reader's
    /// markdown — the rich-mode body plus the web-mode extraction when
    /// ready. Images already fetched are skipped.
    fn article_image_tasks(&self) -> Vec<Task<Message>> {
        let Some(r) = &self.reader else {
            return Vec::new();
        };
        let mut urls = collect_image_urls(&r.markdown);
        if let WebFetch::Ready(items) = &r.web {
            urls.extend(collect_image_urls(items));
        }
        urls.retain(|u| !r.images.contains_key(u));
        urls.sort();
        urls.dedup();
        let base = r.article.url.clone();
        urls.into_iter()
            .filter_map(|raw| {
                resolve_image_url(&base, &raw).map(|fetch_url| (raw, fetch_url))
            })
            .map(|(raw, fetch_url)| {
                cosmic::task::future(async move {
                    let handle = fetch_image_handle(&fetch_url).await;
                    (raw, handle)
                })
                .map(|(u, h)| cosmic::Action::App(Message::ImageLoaded(u, h)))
            })
            .collect()
    }

    /// Fetch + readability-extract the article's webpage for Web mode.
    /// No-op unless the reader is in Web mode and hasn't loaded the page yet.
    fn ensure_web_fetch(&mut self) -> Task<Message> {
        let Some(r) = &mut self.reader else {
            return cosmic::task::none();
        };
        if r.mode != ReadingMode::Web
            || matches!(r.web, WebFetch::Loading | WebFetch::Ready(_))
        {
            return cosmic::task::none();
        }
        if r.article.url.is_empty() {
            r.web = WebFetch::Failed("Article has no URL to fetch.".into());
            return cosmic::task::none();
        }
        r.web = WebFetch::Loading;
        let url = r.article.url.clone();
        cosmic::task::future(async move {
            let res = async {
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(30))
                    .redirect(reqwest::redirect::Policy::limited(5))
                    .build()?;
                fetch::fetch_page(&client, &url).await
            }
            .await
            .map_err(|e| e.to_string());
            match res {
                Err(e) => Err(e),
                Ok(html) => tokio::task::spawn_blocking(move || {
                    fetch::extract_article_markdown(&html, &url)
                        .map_err(|e| e.to_string())
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string())),
            }
        })
        .map(|r| cosmic::Action::App(Message::WebLoaded(r)))
    }

    /// Space/Shift+Space: page-scroll the article body in the reader.
    fn scroll_reader(&mut self, dy: f32) -> Task<Message> {
        if self.reader.is_none() {
            return cosmic::task::none();
        }
        cosmic::iced::widget::scrollable::scroll_by(
            self.reader_scroll_id.clone(),
            cosmic::iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: dy },
        )
    }

    /// Alt+Left: ascend one level — reader → article list → sidebar.
    fn back(&mut self) -> Task<Message> {
        if self.reader.is_some() {
            return self.close_reader();
        }
        if self.nav_model.active() == self.nav_feeds && self.pane == ListPane::Articles {
            self.pane = ListPane::Sidebar;
        }
        cosmic::task::none()
    }

    /// Keep `article_cursor` in range after a list reload (clamped, and
    /// cleared when the list is empty).
    fn clamp_cursor(&mut self) {
        let len = if self.nav_model.active() == self.nav_pins {
            self.pins.len()
        } else {
            self.articles.len()
        };
        self.article_cursor = self
            .article_cursor
            .and_then(|c| (len > 0).then(|| c.min(len - 1)));
    }

    /// Route a keyboard action through the regular message handlers.
    fn dispatch_shortcut(&mut self, action: crate::keybinds::Action) -> Task<Message> {
        use crate::keybinds::Action as A;
        match action {
            A::NavDiscover => self.on_nav_select(self.nav_discover),
            A::NavFeeds => self.on_nav_select(self.nav_feeds),
            A::NavPins => self.on_nav_select(self.nav_pins),
            A::NavSettings => self.on_nav_select(self.nav_settings),
            A::Refresh => self.update(Message::RefreshNow),
            A::Back => self.back(),
            A::Forward => self.forward(),
            // j/k: article stepping in the reader, list cursor otherwise.
            A::NextArticle => {
                if self.reader.is_some() {
                    self.step_article(1)
                } else {
                    self.move_cursor(1)
                }
            }
            A::PrevArticle => {
                if self.reader.is_some() {
                    self.step_article(-1)
                } else {
                    self.move_cursor(-1)
                }
            }
            A::TogglePin => self.update(Message::ToggleStar),
            A::ToggleRead => self.update(Message::ToggleRead),
            A::ScrollDown => self.scroll_reader(600.0),
            A::ScrollUp => self.scroll_reader(-600.0),
            A::OpenInBrowser => {
                if let Some(r) = &self.reader {
                    cosmic::task::message(Message::OpenInBrowser(r.article.url.clone()))
                } else {
                    cosmic::task::none()
                }
            }
            // Enter: open the selected row as an article card.
            A::OpenSelected => {
                if self.reader.is_some() {
                    cosmic::task::none()
                } else {
                    self.open_cursor_article()
                }
            }
            // 'q': close the article card, focus returns to the list.
            A::CloseReader => {
                if self.reader.is_some() {
                    self.close_reader()
                } else {
                    cosmic::task::none()
                }
            }
            // 'v': one-time web view — switches reader mode without
            // touching the persisted default.
            A::WebView => {
                if let Some(r) = &mut self.reader {
                    r.mode = ReadingMode::Web;
                }
                self.ensure_web_fetch()
            }
        }
    }
}

/// `listen_with` callback: emit `KeyEvent` only for key presses no widget
/// consumed — `Status::Captured` means a focused text field saw the key, so
/// plain-letter shortcuts never fire while the user is typing.
fn on_key_event(
    event: cosmic::iced::Event,
    status: cosmic::iced::event::Status,
    _window: cosmic::iced::window::Id,
) -> Option<Message> {
    use cosmic::iced::keyboard;

    if status != cosmic::iced::event::Status::Ignored {
        return None;
    }
    match event {
        cosmic::iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            physical_key,
            ..
        }) => Some(Message::KeyEvent {
            key,
            modifiers,
            physical_key,
        }),
        _ => None,
    }
}

impl cosmic::Application for App {
    type Executor = executor::multi::Executor;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, flags: Self::Flags) -> (Self, Task<Message>) {
        let mut nav_model = nav_bar::Model::default();
        let nav_discover = nav_model
            .insert()
            .text("Discover")
            .icon(cosmic::widget::icon::from_name("search-symbolic").icon())
            .id();
        let nav_feeds = nav_model
            .insert()
            .text("My Feeds")
            .icon(cosmic::widget::icon::from_name("feed-symbolic").icon())
            .id();
        let nav_pins = nav_model
            .insert()
            .text("Pins")
            .icon(cosmic::widget::icon::from_name("starred-symbolic").icon())
            .id();
        let nav_settings = nav_model
            .insert()
            .text("Settings")
            .icon(cosmic::widget::icon::from_name("settings-symbolic").icon())
            .id();
        nav_model.activate(nav_discover);

        let (settings, config) = Settings::load();
        let db_path = db::db_path();
        let binds = crate::keybinds::Binds::load(&settings.key_binds);

        let app = App {
            core,
            nav_model,
            nav_discover,
            nav_feeds,
            nav_pins,
            nav_settings,
            settings,
            config,
            db_path,
            search: String::new(),
            region_index: 0,
            regions: Vec::new(),
            category_index: 0,
            topics: Vec::new(),
            catalog: Vec::new(),
            catalog_total: 0,
            catalog_syncing: false,
            catalog_error: None,
            manual_feed_url: String::new(),
            manual_add: ManualAdd::Idle,
            subscriptions: Vec::new(),
            selected_feed: None,
            confirm_unsub: None,
            articles: Vec::new(),
            unread_only: true,
            pins: Vec::new(),
            pin_search: String::new(),
            binds,
            capturing: None,
            search_input_id: cosmic::iced::core::widget::Id::unique(),
            pin_search_id: cosmic::iced::core::widget::Id::unique(),
            pane: ListPane::Articles,
            article_cursor: None,
            articles_scroll_id: cosmic::iced::core::widget::Id::unique(),
            pins_scroll_id: cosmic::iced::core::widget::Id::unique(),
            reader_scroll_id: cosmic::iced::core::widget::Id::unique(),
            reader: None,
            pending_reader_ctx: Vec::new(),
            pending_open_article: None,
            refreshing: false,
            refresh_status: String::new(),
            status_message: None,
        };

        let mut tasks = vec![
            app.reload_subscriptions(),
            app.reload_catalog(),
            app.reload_pins(),
        ];

        // Kick off a catalog sync on first run.
        let needs_sync = !app.settings.catalog_synced
            || Database::open()
                .and_then(|d| d.last_catalog_sync())
                .map_or(true, |ts| ts.is_none());
        if needs_sync {
            tasks.push(cosmic::task::message(Message::SyncCatalog));
        }
        // Fetch fresh articles on launch.
        tasks.push(cosmic::task::message(Message::RefreshNow));

        // `--article <id>` from an applet headline click.
        if let Some(id) = flags.article_id {
            tasks.push(cosmic::task::message(Message::AppletOpenArticle(id)));
        }

        (app, cosmic::task::batch(tasks))
    }

    /// A second `morning-paper --article <id>` instance forwards its action
    /// here over `DBus`; the window is activated by the runtime.
    fn dbus_activation(
        &mut self,
        msg: cosmic::dbus_activation::Message,
    ) -> Task<Message> {
        if let cosmic::dbus_activation::Details::ActivateAction { action, args } =
            msg.msg
            && action == "open-article"
            && let Some(id) = args.first().and_then(|s| s.parse::<i64>().ok())
        {
            return cosmic::task::message(Message::AppletOpenArticle(id));
        }
        cosmic::task::none()
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        Some(&self.nav_model)
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> Task<Message> {
        self.nav_model.activate(id);
        let mut tasks = Vec::new();
        // The reader overlays the active page — close it so top-level
        // navigation is visible.
        if self.reader.is_some() {
            tasks.push(self.close_reader());
        }
        if id == self.nav_pins {
            tasks.push(self.reload_pins());
        }
        cosmic::task::batch(tasks)
    }

    /// Escape (via `cosmic::keyboard_nav`): cancel a rebind capture, or go
    /// back from the reader to the article list.
    fn on_escape(&mut self) -> Task<Message> {
        if self.confirm_unsub.is_some() {
            self.confirm_unsub = None;
            return cosmic::task::none();
        }
        if self.capturing.is_some() {
            self.capturing = None;
            return cosmic::task::none();
        }
        if self.reader.is_some() {
            return self.close_reader();
        }
        cosmic::task::none()
    }

    /// Ctrl+F (via `cosmic::keyboard_nav`): jump to the page's search field.
    fn on_search(&mut self) -> Task<Message> {
        if self.nav_model.active() == self.nav_pins {
            return cosmic::widget::text_input::focus(self.pin_search_id.clone());
        }
        cosmic::task::batch(vec![
            self.on_nav_select(self.nav_discover),
            cosmic::widget::text_input::focus(self.search_input_id.clone()),
            self.reload_catalog(),
        ])
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            // Watch config for changes (shared with the applet).
            cosmic::cosmic_config::config_subscription(
                0,
                std::borrow::Cow::Borrowed(APP_ID),
                Settings::VERSION,
            )
            .map(|u: cosmic_config::Update<Settings>| Message::ConfigUpdated(u.config)),
        ];

        // Custom keyboard shortcuts (raw keys not consumed by widgets).
        subs.push(cosmic::iced::event::listen_with(on_key_event));

        if self.settings.refresh_interval_mins > 0 {
            subs.push(cosmic::iced::time::every(Duration::from_secs(
                self.settings.refresh_interval_mins * 60,
            ))
            .map(Message::RefreshTick));
        }

        Subscription::batch(subs)
    }

    /// Centered confirmation dialog shown while `confirm_unsub` is set.
    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        let id = self.confirm_unsub?;
        let title = self
            .subscriptions
            .iter()
            .find(|s| s.id == id)
            .map_or_else(|| "this feed".to_string(), |s| s.title.clone());
        Some(
            cosmic::widget::dialog()
                .title("Unsubscribe")
                .icon(cosmic::widget::icon::from_name("edit-delete-symbolic").size(48))
                .body(format!(
                    "Are you sure you want to unsubscribe from '{title}'? Its articles will be removed."
                ))
                .primary_action(
                    cosmic::widget::button::destructive("Unsubscribe")
                        .on_press(Message::ConfirmUnsubscribe),
                )
                .secondary_action(
                    cosmic::widget::button::standard("Cancel")
                        .on_press(Message::CancelUnsubscribe),
                )
                .into(),
        )
    }

    #[allow(clippy::too_many_lines)] // central message dispatch is easiest read as one match
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::NavSelect(id) => {
                return self.on_nav_select(id);
            }

            Message::SearchChanged(s) => {
                self.search = s;
                return self.reload_catalog();
            }
            Message::RegionChanged(i) => {
                self.region_index = i;
                // The topic list is scoped to the region — reset it.
                self.category_index = 0;
                return self.reload_catalog();
            }
            Message::CategoryChanged(i) => {
                self.category_index = i;
                return self.reload_catalog();
            }
            Message::CatalogLoaded(Ok(page)) => {
                self.catalog = page.feeds;
                self.regions = page.regions;
                self.topics = page.topics;
                self.catalog_total = page.total;
                self.catalog_error = None;
            }
            Message::CatalogLoaded(Err(e)) => {
                self.catalog_error = Some(e);
            }
            Message::LoadMore => {
                // Paging handled lazily; bump the visible limit by refetching.
                // For v1 we reload the full filtered set (bounded at 200).
                return self.reload_catalog();
            }
            Message::SyncCatalog => {
                if !self.catalog_syncing {
                    self.catalog_syncing = true;
                    let path = self.db_path.clone();
                    return cosmic::task::future(async move {
                        catalog::sync(&path).await.map_err(|e| e.to_string())
                    })
                    .map(|r| cosmic::Action::App(Message::CatalogSyncDone(r)));
                }
            }
            Message::CatalogSyncDone(result) => {
                self.catalog_syncing = false;
                match result {
                    Ok(res) => {
                        self.settings.catalog_synced = true;
                        self.settings.save(&self.config);
                        self.status_message = Some(format!(
                            "Catalog synced: {} feeds ({} new)",
                            res.fetched, res.upserted
                        ));
                        if !res.errors.is_empty() {
                            self.catalog_error = Some(res.errors.join("; "));
                        }
                    }
                    Err(e) => self.catalog_error = Some(e),
                }
                return self.reload_catalog();
            }
            Message::Subscribe(catalog_id, normalized_url) => {
                let feed = self
                    .catalog
                    .iter()
                    .find(|f| f.normalized_url == normalized_url)
                    .map(|f| (f.url.clone(), f.title.clone(), f.site_url.clone(), f.category.clone()));
                if let Some((url, title, site, cat)) = feed
                    && let Ok(db) = Database::open_at(&self.db_path)
                {
                    let _ = db.subscribe(
                        Some(catalog_id),
                        &url,
                        &title,
                        site.as_deref(),
                        Some(&cat),
                    );
                }
                return cosmic::task::batch(vec![
                    self.reload_catalog(),
                    self.reload_subscriptions(),
                    // Fetch the new feed's articles immediately.
                    cosmic::task::message(Message::RefreshNow),
                ]);
            }
            Message::Unsubscribe(normalized_url) => {
                if let Ok(db) = Database::open_at(&self.db_path) {
                    let _ = db.unsubscribe(&normalized_url);
                }
                return cosmic::task::batch(vec![self.reload_catalog(), self.reload_subscriptions()]);
            }
            Message::AskUnsubscribe(id) => {
                self.confirm_unsub = Some(id);
            }
            Message::ConfirmUnsubscribe => {
                let Some(id) = self.confirm_unsub.take() else {
                    return cosmic::task::none();
                };
                if let Ok(db) = Database::open_at(&self.db_path) {
                    let _ = db.unsubscribe_id(id);
                }
                if self.selected_feed == Some(id) {
                    self.selected_feed = None;
                }
                // Deleting the subscription cascade-deletes its articles —
                // drop the reader if it's showing one.
                if self
                    .reader
                    .as_ref()
                    .is_some_and(|r| r.article.feed_id == id)
                {
                    self.reader = None;
                }
                return cosmic::task::batch(vec![
                    self.reload_catalog(),
                    self.reload_subscriptions(),
                    self.reload_articles(),
                ]);
            }
            Message::CancelUnsubscribe => {
                self.confirm_unsub = None;
            }
            Message::ManualFeedUrlChanged(s) => {
                self.manual_feed_url = s;
                if matches!(self.manual_add, ManualAdd::Failed(_)) {
                    self.manual_add = ManualAdd::Idle;
                }
            }
            Message::AddManualFeed => {
                let url = self.manual_feed_url.trim().to_string();
                if url.is_empty() || matches!(self.manual_add, ManualAdd::Adding) {
                    return cosmic::task::none();
                }
                if crate::normalize::normalize_url(&url).is_none() {
                    self.manual_add = ManualAdd::Failed("Enter a valid http(s) URL.".into());
                    return cosmic::task::none();
                }
                self.manual_add = ManualAdd::Adding;
                let path = self.db_path.clone();
                return cosmic::task::future(async move {
                    let outcome = refresh::add_feed(&path, &url)
                        .await
                        .map(|r| {
                            if r.already_subscribed {
                                "Already subscribed to that feed.".to_string()
                            } else {
                                format!(
                                    "Subscribed to '{}' — {} new articles.",
                                    r.title, r.new_articles
                                )
                            }
                        })
                        .map_err(|e| e.to_string());
                    outcome.map(|msg| (url, msg))
                })
                .map(|r| cosmic::Action::App(Message::ManualFeedAdded(r)));
            }
            Message::ManualFeedAdded(result) => {
                match result {
                    Ok((url, msg)) => {
                        self.manual_add = ManualAdd::Idle;
                        if self.manual_feed_url.trim() == url {
                            self.manual_feed_url.clear();
                        }
                        self.status_message = Some(msg);
                        return cosmic::task::batch(vec![
                            self.reload_catalog(),
                            self.reload_subscriptions(),
                            self.reload_articles(),
                        ]);
                    }
                    Err(e) => self.manual_add = ManualAdd::Failed(e),
                }
            }

            Message::SubscriptionsLoaded(subs) => {
                self.subscriptions = subs;
            }
            Message::SelectFeed(id) => {
                self.selected_feed = id;
                return self.reload_articles();
            }
            Message::ArticlesLoaded(articles) => {
                self.articles = articles;
                self.clamp_cursor();
                // Deferred open (e.g. applet click): now that the target
                // feed's list is loaded, `OpenArticle` captures the right
                // j/k context.
                if let Some(id) = self.pending_open_article.take() {
                    return cosmic::task::message(Message::OpenArticle(id));
                }
            }
            Message::ToggleUnreadOnly(v) => {
                self.unread_only = v;
                return self.reload_articles();
            }
            Message::MarkAllRead => {
                if let Ok(db) = Database::open_at(&self.db_path) {
                    let _ = db.mark_all_read(self.selected_feed);
                }
                return cosmic::task::batch(vec![
                    self.reload_articles(),
                    self.reload_subscriptions(),
                ]);
            }

            Message::PinSearchChanged(s) => {
                self.pin_search = s;
                return self.reload_pins();
            }
            Message::PinnedLoaded(pins) => {
                self.pins = pins;
                self.clamp_cursor();
            }
            Message::SetPinned(id, pinned) => {
                if let Ok(db) = Database::open_at(&self.db_path) {
                    let _ = db.set_starred(id, pinned);
                }
                if let Some(r) = &mut self.reader
                    && r.article.id == id
                {
                    r.article.starred = pinned;
                }
                return cosmic::task::batch(vec![self.reload_articles(), self.reload_pins()]);
            }

            Message::KeyEvent {
                key,
                modifiers,
                physical_key,
            } => {
                if let Some(action) = self.capturing {
                    // Wait for a real key — bare modifier presses don't bind.
                    if crate::keybinds::is_modifier_key(&key) {
                        return cosmic::task::none();
                    }
                    if key != cosmic::iced::keyboard::Key::Named(
                        cosmic::iced::keyboard::key::Named::Escape,
                    ) {
                        self.binds
                            .set(action, crate::keybinds::bind_from_press(modifiers, key));
                        self.settings.key_binds = self.binds.to_config();
                        self.settings.save(&self.config);
                    }
                    self.capturing = None;
                    return cosmic::task::none();
                }
                if let Some(action) =
                    self.binds.action_for(modifiers, &key, Some(&physical_key))
                {
                    return cosmic::task::message(Message::Shortcut(action));
                }
            }
            Message::Shortcut(action) => {
                return self.dispatch_shortcut(action);
            }
            Message::StartRebind(action) => {
                self.capturing = Some(action);
            }
            Message::ResetKeybinds => {
                self.binds.reset();
                self.settings.key_binds = self.binds.to_config();
                self.settings.save(&self.config);
            }

            Message::OpenArticle(id) => {
                // Snapshot the list context so j/k stepping survives reloads.
                self.pending_reader_ctx = self.visible_article_ids();
                // Keep the list cursor on the article being opened.
                if let Some(pos) = self
                    .pending_reader_ctx
                    .iter()
                    .position(|x| *x == id)
                {
                    self.article_cursor = Some(pos);
                }
                let path = self.db_path.clone();
                return cosmic::task::future(async move {
                    tokio::task::spawn_blocking(move || {
                        Database::open_at(&path).ok()?.article(id).ok()?
                    })
                    .await
                    .ok()
                    .flatten()
                })
                .map(|a| cosmic::Action::App(Message::ArticleLoaded(a)));
            }
            Message::ArticleLoaded(article) => {
                if let Some(article) = article {
                    // Mark read when opened.
                    if let Ok(db) = Database::open_at(&self.db_path) {
                        let _ = db.mark_read(article.id, true);
                    }
                    let html = article
                        .content_html
                        .clone()
                        .or_else(|| article.summary.clone())
                        .unwrap_or_default();
                    let plain_text = html2text::from_read(html.as_bytes(), 100)
                        .unwrap_or_else(|_| html.clone());
                    let md = html2md::parse_html(&html);
                    let markdown = cosmic::widget::markdown::parse(&md).collect();
                    self.reader = Some(ReaderState {
                        article,
                        context_ids: std::mem::take(&mut self.pending_reader_ctx),
                        markdown,
                        plain_text,
                        raw_source: html,
                        mode: self.settings.reading_mode,
                        web: WebFetch::NotStarted,
                        images: std::collections::HashMap::new(),
                    });
                    let mut tasks = vec![
                        self.reload_articles(),
                        self.reload_subscriptions(),
                        self.ensure_web_fetch(),
                    ];
                    tasks.extend(self.article_image_tasks());
                    return cosmic::task::batch(tasks);
                }
            }
            Message::WebLoaded(res) => {
                if let Some(r) = &mut self.reader {
                    r.web = match res {
                        Ok(md) => WebFetch::Ready(
                            cosmic::widget::markdown::parse(&md).collect(),
                        ),
                        Err(e) => WebFetch::Failed(e),
                    };
                    return cosmic::task::batch(self.article_image_tasks());
                }
            }
            Message::ImageLoaded(url, handle) => {
                if let (Some(r), Some(h)) = (&mut self.reader, handle) {
                    r.images.insert(url, h);
                }
            }
            Message::AppletOpenArticle(id) => {
                // Select the article's subscription, then open the reader —
                // brings the article into focus within its feed.
                if let Ok(db) = Database::open_at(&self.db_path)
                    && let Ok(Some(article)) = db.article(id)
                {
                    self.nav_model.activate(self.nav_feeds);
                    self.pane = ListPane::Articles;
                    self.selected_feed = Some(article.feed_id);
                    self.pending_open_article = Some(id);
                    return self.reload_articles();
                }
            }
            Message::BackToList => {
                return self.close_reader();
            }
            Message::ToggleRead => {
                if let Some(reader) = &self.reader {
                    let id = reader.article.id;
                    let new = !reader.article.read;
                    if let Ok(db) = Database::open_at(&self.db_path) {
                        let _ = db.mark_read(id, new);
                    }
                    if let Some(r) = &mut self.reader {
                        r.article.read = new;
                    }
                }
            }
            Message::ToggleStar => {
                if let Some(reader) = &self.reader {
                    let id = reader.article.id;
                    let new = !reader.article.starred;
                    if let Ok(db) = Database::open_at(&self.db_path) {
                        let _ = db.set_starred(id, new);
                    }
                    if let Some(r) = &mut self.reader {
                        r.article.starred = new;
                    }
                    return self.reload_pins();
                }
            }
            Message::SetReadingMode(mode) => {
                self.settings.reading_mode = mode;
                self.settings.save(&self.config);
                if let Some(r) = &mut self.reader {
                    r.mode = mode;
                }
                return self.ensure_web_fetch();
            }
            Message::OpenInBrowser(url) => {
                if !url.is_empty() {
                    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
                }
            }

            Message::SetNotifications(v) => {
                let _ = self
                    .settings
                    .set_notifications_enabled(&self.config, v);
            }
            Message::SetAppletLinksInApp(v) => {
                let _ = self
                    .settings
                    .set_open_applet_links_in_app(&self.config, v);
            }
            Message::SetRefreshInterval(v) => {
                let _ = self
                    .settings
                    .set_refresh_interval_mins(&self.config, v.max(1));
            }
            Message::SetReadingTheme(i) => {
                if let Some(theme) = crate::models::READING_THEMES.get(i).cloned() {
                    let _ = self.settings.set_reading_theme(&self.config, theme);
                }
            }
            Message::SetCustomColor(which, value) => {
                let _ = match which {
                    0 => self
                        .settings
                        .set_custom_bg(&self.config, value),
                    1 => self
                        .settings
                        .set_custom_text(&self.config, value),
                    _ => self
                        .settings
                        .set_custom_accent(&self.config, value),
                };
            }
            Message::ConfigUpdated(update) => {
                self.settings = update;
            }

            Message::RefreshNow | Message::RefreshTick(_) => {
                if !self.refreshing {
                    self.refreshing = true;
                    self.refresh_status = "Refreshing…".into();
                    return self.trigger_refresh();
                }
            }
            Message::RefreshDone(result) => {
                self.refreshing = false;
                match result {
                    Ok(o) => {
                        self.refresh_status = format!(
                            "{} new articles",
                            o.new_articles
                        );
                    }
                    Err(e) => {
                        self.refresh_status = format!("Refresh failed: {e}");
                    }
                }
                return cosmic::task::batch(vec![
                    self.reload_articles(),
                    self.reload_subscriptions(),
                ]);
            }
        }
        cosmic::task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        // The reader overlays whichever page opened the article.
        if self.reader.is_some() {
            return self.view_reader();
        }
        let active = self.nav_model.active();
        if active == self.nav_discover {
            self.view_discover()
        } else if active == self.nav_settings {
            self.view_settings()
        } else if active == self.nav_pins {
            self.view_pins()
        } else {
            self.view_feeds()
        }
    }
}

/// Collect the raw `src` of every image in markdown items (recursing into
/// quoted blocks).
fn collect_image_urls(
    items: &[cosmic::widget::markdown::Item],
) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        match item {
            cosmic::widget::markdown::Item::Image { url, .. } => {
                out.push(url.clone());
            }
            cosmic::widget::markdown::Item::Quote(inner) => {
                out.extend(collect_image_urls(inner));
            }
            _ => {}
        }
    }
    out
}

/// Resolve an image `src` against the article URL; relative `src`s become
/// absolute, `http(s)` stays, anything else is dropped.
fn resolve_image_url(base: &str, img: &str) -> Option<String> {
    if img.starts_with("http://") || img.starts_with("https://") {
        return Some(img.to_string());
    }
    let abs = url::Url::parse(base).ok()?.join(img).ok()?.to_string();
    abs.starts_with("http").then_some(abs)
}

/// Download an image and build a widget handle for it.
async fn fetch_image_handle(
    url: &str,
) -> Option<cosmic::widget::image::Handle> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .ok()?;
    let bytes = fetch::fetch_image(&client, url).await.ok()?;
    Some(cosmic::widget::image::Handle::from_bytes(bytes))
}


#[cfg(test)]
mod tests {
    use super::{collect_image_urls, resolve_image_url};

    #[test]
    fn resolve_image_url_cases() {
        let base = "https://example.com/blog/post/1";
        // Absolute stays.
        assert_eq!(
            resolve_image_url(base, "https://cdn.example.com/a.png")
                .as_deref(),
            Some("https://cdn.example.com/a.png")
        );
        // Root-relative and relative resolve against the article URL.
        assert_eq!(
            resolve_image_url(base, "/img/a.png").as_deref(),
            Some("https://example.com/img/a.png")
        );
        assert_eq!(
            resolve_image_url(base, "a.png").as_deref(),
            Some("https://example.com/blog/post/a.png")
        );
        // data: URIs and empty bases are dropped.
        assert!(resolve_image_url(base, "data:image/png;base64,AAA=").is_none());
        assert!(resolve_image_url("", "/img/a.png").is_none());
    }

    #[test]
    fn collect_image_urls_finds_images() {
        let items = cosmic::widget::markdown::parse(
            "Text\n\n![alt](https://x/a.png)\n\n> ![in quote](https://x/b.png)\n\nMore",
        )
        .collect::<Vec<_>>();
        let urls = collect_image_urls(&items);
        assert!(urls.contains(&"https://x/a.png".to_string()));
        assert!(urls.contains(&"https://x/b.png".to_string()));
    }
}
