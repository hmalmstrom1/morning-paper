//! Refresh engine: fetch all enabled subscriptions, insert new articles,
//! update validators, and report what changed.

use anyhow::Result;
use futures_util::stream::{self, StreamExt};

use crate::db::Database;
use crate::fetch::{self, FetchOutcome};
use crate::models::Subscription;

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
