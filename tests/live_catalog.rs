//! Live network verification of the catalog crawlers and feed fetching.
//! Ignored by default — run with `cargo test --test live_catalog -- --ignored`.

use morning_paper::catalog;
use morning_paper::db::Database;
use morning_paper::fetch::{self, FetchOutcome};

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("morning-paper-live");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{name}.db"))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "hits the real network"]
async fn syncs_real_catalogs() {
    let path = temp_db("catalog");
    let _ = std::fs::remove_file(&path);

    let result = catalog::sync(&path).await.expect("catalog sync failed");
    eprintln!("sync result: {result:?}");
    assert!(result.fetched > 0, "no feeds fetched");
    assert!(result.upserted > 0, "no feeds upserted");

    let db = Database::open_at(&path).unwrap();
    let total = db.catalog_count().unwrap();
    eprintln!("catalog rows: {total}");
    assert!(total > 100, "suspiciously few catalog entries: {total}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "hits the real network"]
async fn fetches_real_feed() {
    let path = temp_db("fetch");
    let _ = std::fs::remove_file(&path);

    // Sync first so we have a real catalog feed URL.
    let _ = catalog::sync(&path).await;
    let db = Database::open_at(&path).unwrap();
    let feeds = db.catalog_feeds("", None, None, 1, 0).unwrap();
    let url = feeds.first().expect("catalog empty").url.clone();

    let client = reqwest::Client::new();
    let outcome = fetch::fetch_feed(&client, &url, None, None)
        .await
        .expect("feed fetch failed");
    let FetchOutcome::Updated(parsed) = outcome else {
        panic!("expected updated feed, got not-modified");
    };
    eprintln!(
        "feed {:?} has {} articles",
        parsed.title,
        parsed.articles.len()
    );
    assert!(!parsed.articles.is_empty(), "feed parsed but had no articles");
}
