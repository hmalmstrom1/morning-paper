//! Refresh engine: fetch all enabled subscriptions, insert new articles,
//! update validators, and report what changed.

use anyhow::{Context, Result};
use futures_util::stream::{self, StreamExt};

use crate::db::{Database, NewCatalogFeed};
use crate::fetch::{self, FetchOutcome};
use crate::models::Subscription;
use crate::normalize;

/// Summary of one refresh cycle.
#[derive(Debug, Default, Clone)]
pub struct RefreshOutcome {
    /// Number of new articles inserted.
    pub new_articles: usize,
    /// Number of feeds that returned fresh content.
    pub feeds_updated: usize,
    /// Number of feeds that failed.
    pub errors: usize,
    /// Titles of newly inserted articles (for notifications).
    pub new_titles: Vec<String>,
}

struct FeedResult {
    sub: Subscription,
    outcome: Result<FetchOutcome>,
}

/// Refresh every enabled subscription. Returns the aggregate outcome.
/// DB access happens in `spawn_blocking` so this is safe to run from any
/// async executor.
pub async fn refresh_all(db_path: &std::path::Path) -> Result<RefreshOutcome> {
    let subs: Vec<Subscription> = {
        let path = db_path.to_path_buf();
        tokio::task::spawn_blocking(move || -> Result<Vec<Subscription>> {
            Database::open_at(&path)?.subscriptions(true)
        })
        .await??
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()?;

    let results: Vec<FeedResult> = stream::iter(subs)
        .map(|sub| {
            let client = client.clone();
            async move {
                let outcome = fetch::fetch_feed(
                    &client,
                    &sub.url,
                    sub.etag.as_deref(),
                    sub.last_modified.as_deref(),
                )
                .await;
                FeedResult { sub, outcome }
            }
        })
        .buffer_unordered(8)
        .collect()
        .await;

    let path = db_path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<RefreshOutcome> {
        let db = Database::open_at(&path)?;
        let mut outcome = RefreshOutcome::default();
        for result in results {
            match result.outcome {
                Ok(FetchOutcome::NotModified) => {
                    let _ = db.set_subscription_meta(result.sub.id, None, None, None, None);
                }
                Ok(FetchOutcome::Updated(parsed)) => {
                    let _ = db.set_subscription_meta(
                        result.sub.id,
                        parsed.etag.as_deref(),
                        parsed.last_modified.as_deref(),
                        parsed.title.as_deref(),
                        parsed.site_url.as_deref(),
                    );
                    let new = db.insert_articles(result.sub.id, &parsed.articles)?;
                    outcome.new_articles += new;
                    outcome.feeds_updated += 1;
                    if new > 0 {
                        outcome
                            .new_titles
                            .extend(parsed.articles.iter().take(new).map(|a| a.title.clone()));
                    }
                }
                Err(e) => {
                    outcome.errors += 1;
                    tracing::warn!(feed = %result.sub.url, error = %e, "feed refresh failed");
                }
            }
        }
        Ok(outcome)
    })
    .await?
}

/// Summary of manually subscribing to a feed by URL.
#[derive(Debug)]
pub struct AddFeedResult {
    /// Resolved feed title (or the URL label when the document has none).
    pub title: String,
    /// Articles inserted by the first fetch.
    pub new_articles: usize,
    /// The URL was already in the subscriptions table.
    pub already_subscribed: bool,
}

/// Subscribe to a feed by URL: fetch and parse it — falling back to HTML
/// `<link>` discovery when the URL points at a site page — then store the
/// subscription, a `manual`-source catalog entry, and the initial articles.
/// Safe to run from any async executor.
pub async fn add_feed(db_path: &std::path::Path, url: &str) -> Result<AddFeedResult> {
    let normalized = normalize::normalize_url(url).context("not a valid http(s) URL")?;

    // Bail early if already subscribed — saves a network round-trip.
    let exists = {
        let path = db_path.to_path_buf();
        tokio::task::spawn_blocking(move || -> Result<bool> {
            Ok(Database::open_at(&path)?
                .subscription_by_url(&normalized)?
                .is_some())
        })
        .await??
    };
    if exists {
        return Ok(AddFeedResult {
            title: String::new(),
            new_articles: 0,
            already_subscribed: true,
        });
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()?;

    // Fetch the URL; when it isn't a feed document, look for a `<link>`
    // feed advertisement on the page and fetch that instead.
    let (parsed, feed_url) = match fetch::fetch_feed(&client, url, None, None).await {
        Ok(FetchOutcome::Updated(parsed)) => (*parsed, url.to_string()),
        Ok(FetchOutcome::NotModified) => anyhow::bail!("the server returned no feed content"),
        Err(err) => {
            let html = fetch::fetch_page(&client, url).await.map_err(|_| err)?;
            let found = fetch::discover_feed_url(&html, url).with_context(|| {
                format!("no feed found at {url} — the page advertises no feed link")
            })?;
            match fetch::fetch_feed(&client, &found, None, None).await? {
                FetchOutcome::Updated(parsed) => (*parsed, found),
                FetchOutcome::NotModified => {
                    anyhow::bail!("the server returned no feed content")
                }
            }
        }
    };

    let title = parsed
        .title
        .clone()
        .unwrap_or_else(|| normalize::url_label(&feed_url));
    let site_url = parsed
        .site_url
        .clone()
        .or_else(|| normalize::site_url(&feed_url));

    let path = db_path.to_path_buf();
    let feed_title = title.clone();
    let (new_articles, already_subscribed) =
        tokio::task::spawn_blocking(move || -> Result<(usize, bool)> {
            let db = Database::open_at(&path)?;
            let normalized_feed =
                normalize::normalize_url(&feed_url).context("invalid feed URL")?;
            // The input URL may have resolved (via <link> discovery) to a
            // feed already subscribed under a different address.
            if db.subscription_by_url(&normalized_feed)?.is_some() {
                return Ok((0, true));
            }
            // Record the feed in the catalog too, so it shows as subscribed
            // on the Discover page and can merge catalog provenance later.
            db.upsert_catalog_feed(&NewCatalogFeed {
                url: feed_url.clone(),
                title: title.clone(),
                category: String::new(),
                source: "manual".into(),
                site_url: site_url.clone(),
                description: None,
            })?;
            let catalog_id = db.catalog_id_by_url(&normalized_feed)?;
            let sub_id =
                db.subscribe(catalog_id, &feed_url, &title, site_url.as_deref(), None)?;
            db.set_subscription_meta(
                sub_id,
                parsed.etag.as_deref(),
                parsed.last_modified.as_deref(),
                None,
                None,
            )?;
            Ok((db.insert_articles(sub_id, &parsed.articles)?, false))
        })
        .await??;

    Ok(AddFeedResult {
        title: feed_title,
        new_articles,
        already_subscribed,
    })
}
