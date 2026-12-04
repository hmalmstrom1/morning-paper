use serde::{Deserialize, Serialize};

/// A feed discovered from one of the public catalogs.
#[derive(Debug, Clone)]
pub struct CatalogFeed {
    pub id: i64,
    pub url: String,
    pub normalized_url: String,
    pub title: String,
    pub category: String,
    /// Comma-separated provenance (e.g. "awesome-rss-feeds,infobubble").
    pub source: String,
    pub site_url: Option<String>,
    pub description: Option<String>,
    /// Whether this catalog entry is already subscribed to.
    pub subscribed: bool,
}

/// A feed the user has subscribed to.
#[derive(Debug, Clone)]
pub struct Subscription {
    pub id: i64,
    pub catalog_id: Option<i64>,
    pub url: String,
    pub normalized_url: String,
    pub title: String,
    pub site_url: Option<String>,
    pub category: Option<String>,
    pub subscribed_at: i64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub last_fetched_at: Option<i64>,
    pub enabled: bool,
    pub unread: i64,
}

/// A single article belonging to a subscription.
#[derive(Debug, Clone)]
pub struct Article {
    pub id: i64,
    pub feed_id: i64,
    pub feed_title: String,
    /// Dedupe key: guid when present, else link, else title+date hash.
    pub uid: String,
    pub url: String,
    pub title: String,
    pub author: Option<String>,
    pub published_at: Option<i64>,
    pub summary: Option<String>,
    pub content_html: Option<String>,
    pub read: bool,
    pub starred: bool,
}

/// A parsed article prior to insertion.
#[derive(Debug, Clone)]
pub struct NewArticle {
    pub uid: String,
    pub url: String,
    pub title: String,
    pub author: Option<String>,
    pub published_at: Option<i64>,
    pub summary: Option<String>,
    pub content_html: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadingMode {
    #[default]
    Rich,
    Text,
    Raw,
    /// Fetch the article's webpage and extract it with readability.
    Web,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadingThemeName {
    /// Follow the COSMIC theme.
    #[default]
    System,
    Light,
    Dark,
    Sepia,
    Newspaper,
    Book,
    Slate,
    Custom,
}

impl std::fmt::Display for ReadingThemeName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Sepia => "Sepia",
            Self::Newspaper => "Newspaper",
            Self::Book => "Book",
            Self::Slate => "Slate",
            Self::Custom => "Custom",
        };
        f.write_str(s)
    }
}

pub const READING_THEMES: [ReadingThemeName; 8] = [
    ReadingThemeName::System,
    ReadingThemeName::Light,
    ReadingThemeName::Dark,
    ReadingThemeName::Sepia,
    ReadingThemeName::Newspaper,
    ReadingThemeName::Book,
    ReadingThemeName::Slate,
    ReadingThemeName::Custom,
];
