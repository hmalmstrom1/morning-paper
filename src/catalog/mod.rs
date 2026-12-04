//! Feed discovery catalog: crawls public feed lists and upserts the results
//! into the local SQLite catalog.

pub mod all_about_rss;
pub mod awesome_rss;
pub mod infobubble;

use anyhow::Result;

use crate::db::{Database, NewCatalogFeed};

/// Result of a catalog sync run.
#[derive(Debug, Default, Clone)]
pub struct SyncResult {
    pub fetched: usize,
    pub upserted: usize,
    pub errors: Vec<String>,
}

/// Crawl all catalog sources and upsert feeds into the database.
/// Failures in one source do not prevent the others from being stored.
pub async fn sync(db_path: &std::path::Path) -> Result<SyncResult> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()?;

    let mut result = SyncResult::default();
    let mut feeds: Vec<NewCatalogFeed> = Vec::new();

    let (a, i, r) = tokio::join!(
        awesome_rss::fetch(&client),
        infobubble::fetch(&client),
        all_about_rss::fetch(&client),
    );

    for (name, res) in [
        (awesome_rss::SOURCE, a),
        (infobubble::SOURCE, i),
        (all_about_rss::SOURCE, r),
    ] {
        match res {
            Ok(f) => {
                result.fetched += f.len();
                feeds.extend(f);
            }
            Err(e) => {
                result.errors.push(format!("{name}: {e}"));
                tracing::warn!(source = name, error = %e, "catalog source failed");
            }
        }
    }

    // Upsert in a blocking task — sqlite writes are synchronous.
    let path = db_path.to_path_buf();
    result.upserted = tokio::task::spawn_blocking(move || -> Result<usize> {
        let db = Database::open_at(&path)?;
        let n = db.upsert_catalog_batch(&feeds)?;
        db.set_meta(
            "last_catalog_sync",
            &jiff::Timestamp::now().as_second().to_string(),
        )?;
        Ok(n)
    })
    .await??;

    Ok(result)
}
