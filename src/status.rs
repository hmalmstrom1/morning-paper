//! Shared applet/frontend backend: unread count, headline list, refresh,
//! and open-article actions. Used by the COSMIC applet (`applet`), the
//! `morning-paper-status` CLI consumed by the KDE plasmoid and GNOME Shell
//! extension, and nothing UI-specific lives here.

use anyhow::Result;

use crate::config::{self, Settings};
use crate::db::{self, Database};
use crate::models::Article;
use crate::refresh::{self, RefreshOutcome};

/// What every frontend displays: an unread badge count plus the latest
/// unread headlines.
#[derive(Debug, Default, Clone)]
pub struct StatusData {
    pub unread: i64,
    pub latest: Vec<Article>,
}

/// Load the unread count and the `limit` most recent unread articles.
#[must_use]
pub fn load_status(limit: i64) -> StatusData {
    match Database::open() {
        Ok(db) => StatusData {
            unread: db.unread_count().unwrap_or_default(),
            latest: db.latest_unread(limit).unwrap_or_default(),
        },
        Err(_) => StatusData::default(),
    }
}

/// Mark every unread article read; returns rows affected.
pub fn mark_all_read() -> Result<()> {
    Database::open()?.mark_all_read(None)
}

/// Fetch all enabled feeds now (blocking is the caller's concern).
pub async fn refresh() -> Result<RefreshOutcome> {
    refresh::refresh_all(&db::db_path()).await
}

/// Seconds between automatic refreshes from settings (0 = disabled).
#[must_use]
pub fn refresh_interval_secs() -> u64 {
    Settings::load()
        .0
        .refresh_interval_mins
        .saturating_mul(60)
}

/// Open an article: in the running app when `open_applet_links_in_app` is
/// set (single-instance forwards `--article` over `DBus`), else in the
/// system browser.
pub fn open_article(id: i64, url: &str) {
    if config::get::<bool>("open_applet_links_in_app").unwrap_or(false) {
        let _ = std::process::Command::new("morning-paper")
            .arg("--article")
            .arg(id.to_string())
            .spawn();
    } else if !url.is_empty() {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// Open the article resolved from the database by id.
pub fn open_article_by_id(id: i64) -> Result<()> {
    let db = Database::open()?;
    if let Some(article) = db.article(id)? {
        open_article(article.id, &article.url);
    }
    Ok(())
}

/// Launch the reader app.
pub fn open_app() {
    let _ = std::process::Command::new("morning-paper").spawn();
}

/// Send a desktop notification for newly fetched articles, unless the user
/// opted out in settings.
pub fn notify_new(outcome: &RefreshOutcome) {
    let enabled = config::get::<bool>("notifications_enabled").unwrap_or(true);
    if !enabled || outcome.new_articles == 0 {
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
