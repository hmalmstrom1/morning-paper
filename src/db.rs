use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::category;
use crate::models::{Article, CatalogFeed, NewArticle, Subscription};
use crate::normalize;

const SCHEMA_VERSION: i64 = 2;

/// Location of the shared SQLite database.
#[must_use]
pub fn db_path() -> PathBuf {
    let base = directories::ProjectDirs::from("com.github.heathm", "", "morning-paper")
        .map_or_else(|| PathBuf::from("."), |dirs| dirs.data_dir().to_path_buf());
    base.join("morning-paper.db")
}

pub struct Database {
    conn: Connection,
}

/// A catalog feed parsed from a source, before upsert.
#[derive(Debug, Clone)]
pub struct NewCatalogFeed {
    pub url: String,
    pub title: String,
    pub category: String,
    pub source: String,
    pub site_url: Option<String>,
    pub description: Option<String>,
}

impl Database {
    /// Open (creating if necessary) the shared database and apply migrations.
    pub fn open() -> Result<Self> {
        Self::open_at(&db_path())
    }

    pub fn open_at(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path).context("open database")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS catalog_feeds (
                id INTEGER PRIMARY KEY,
                url TEXT NOT NULL,
                normalized_url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL DEFAULT '',
                category TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL DEFAULT '',
                site_url TEXT,
                description TEXT,
                added_at INTEGER NOT NULL DEFAULT (unixepoch())
            );
            CREATE INDEX IF NOT EXISTS idx_catalog_category ON catalog_feeds(category);
            CREATE INDEX IF NOT EXISTS idx_catalog_title ON catalog_feeds(title);

            CREATE TABLE IF NOT EXISTS subscriptions (
                id INTEGER PRIMARY KEY,
                catalog_id INTEGER REFERENCES catalog_feeds(id) ON DELETE SET NULL,
                url TEXT NOT NULL,
                normalized_url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL DEFAULT '',
                site_url TEXT,
                category TEXT,
                subscribed_at INTEGER NOT NULL DEFAULT (unixepoch()),
                etag TEXT,
                last_modified TEXT,
                last_fetched_at INTEGER,
                enabled INTEGER NOT NULL DEFAULT 1
            );

            CREATE TABLE IF NOT EXISTS articles (
                id INTEGER PRIMARY KEY,
                feed_id INTEGER NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
                uid TEXT NOT NULL,
                url TEXT NOT NULL DEFAULT '',
                title TEXT NOT NULL DEFAULT '',
                author TEXT,
                published_at INTEGER,
                summary TEXT,
                content_html TEXT,
                read INTEGER NOT NULL DEFAULT 0,
                starred INTEGER NOT NULL DEFAULT 0,
                fetched_at INTEGER NOT NULL DEFAULT (unixepoch()),
                UNIQUE (feed_id, uid)
            );
            CREATE INDEX IF NOT EXISTS idx_articles_feed ON articles(feed_id, read);
            CREATE INDEX IF NOT EXISTS idx_articles_published ON articles(published_at DESC);
            ",
        )?;
        self.migrate_category_columns()?;
        self.set_meta_i64("schema_version", SCHEMA_VERSION)?;
        Ok(())
    }

    /// Schema v2: normalized `region`/`topic` columns on `catalog_feeds`,
    /// derived from the raw `category` string. Uses the column's presence
    /// (not just the version marker) so a partial earlier migration can't
    /// leave the table half-altered.
    fn migrate_category_columns(&self) -> Result<()> {
        let has_region: bool = self.conn.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('catalog_feeds') WHERE name = 'region'",
            [],
            |r| r.get(0),
        )?;
        if has_region {
            return Ok(());
        }
        self.conn.execute_batch(
            "ALTER TABLE catalog_feeds ADD COLUMN region TEXT;
             ALTER TABLE catalog_feeds ADD COLUMN topic TEXT;
             CREATE INDEX idx_catalog_region ON catalog_feeds(region);
             CREATE INDEX idx_catalog_topic ON catalog_feeds(topic);",
        )?;

        let tx = self.conn.unchecked_transaction()?;
        {
            let mut sel = tx.prepare("SELECT id, category FROM catalog_feeds")?;
            let mut upd =
                tx.prepare("UPDATE catalog_feeds SET region = ?, topic = ? WHERE id = ?")?;
            let rows = sel.query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (id, category) = row?;
                let (region, topic) = category::split(&category);
                upd.execute(params![region, topic, id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // ---- meta ---------------------------------------------------------------

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES(?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn set_meta_i64(&self, key: &str, value: i64) -> Result<()> {
        self.set_meta(key, &value.to_string())
    }

    pub fn last_catalog_sync(&self) -> Result<Option<i64>> {
        Ok(self
            .meta("last_catalog_sync")?
            .and_then(|v| v.parse().ok()))
    }

    // ---- catalog ------------------------------------------------------------

    /// Insert or merge a catalog feed. Existing entries merge provenance,
    /// and fill in title/description only when currently empty.
    pub fn upsert_catalog_feed(&self, feed: &NewCatalogFeed) -> Result<()> {
        let Some(normalized) = normalize::normalize_url(&feed.url) else {
            return Ok(());
        };
        let (region, topic) = category::split(&feed.category);
        self.conn.execute(
            "INSERT INTO catalog_feeds(url, normalized_url, title, category, region, topic, source, site_url, description)
             VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(normalized_url) DO UPDATE SET
                source = CASE
                    WHEN instr(catalog_feeds.source, excluded.source) = 0
                    THEN catalog_feeds.source || ',' || excluded.source
                    ELSE catalog_feeds.source
                END,
                title = CASE WHEN catalog_feeds.title = '' THEN excluded.title ELSE catalog_feeds.title END,
                site_url = COALESCE(catalog_feeds.site_url, excluded.site_url),
                description = COALESCE(catalog_feeds.description, excluded.description),
                category = CASE WHEN catalog_feeds.category = '' THEN excluded.category ELSE catalog_feeds.category END,
                region = CASE WHEN catalog_feeds.category = '' THEN excluded.region ELSE catalog_feeds.region END,
                topic = CASE WHEN catalog_feeds.category = '' THEN excluded.topic ELSE catalog_feeds.topic END",
            params![
                feed.url,
                normalized,
                feed.title,
                feed.category,
                region,
                topic,
                feed.source,
                feed.site_url,
                feed.description
            ],
        )?;
        Ok(())
    }

    pub fn upsert_catalog_batch(&self, feeds: &[NewCatalogFeed]) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut count = 0;
        for feed in feeds {
            let Some(normalized) = normalize::normalize_url(&feed.url) else {
                continue;
            };
            let (region, topic) = category::split(&feed.category);
            tx.execute(
                "INSERT INTO catalog_feeds(url, normalized_url, title, category, region, topic, source, site_url, description)
                 VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(normalized_url) DO UPDATE SET
                    source = CASE
                        WHEN instr(catalog_feeds.source, excluded.source) = 0
                        THEN catalog_feeds.source || ',' || excluded.source
                        ELSE catalog_feeds.source
                    END,
                    title = CASE WHEN catalog_feeds.title = '' THEN excluded.title ELSE catalog_feeds.title END,
                    site_url = COALESCE(catalog_feeds.site_url, excluded.site_url),
                    description = COALESCE(catalog_feeds.description, excluded.description),
                    category = CASE WHEN catalog_feeds.category = '' THEN excluded.category ELSE catalog_feeds.category END,
                    region = CASE WHEN catalog_feeds.category = '' THEN excluded.region ELSE catalog_feeds.region END,
                    topic = CASE WHEN catalog_feeds.category = '' THEN excluded.topic ELSE catalog_feeds.topic END",
                params![
                    feed.url,
                    normalized,
                    feed.title,
                    feed.category,
                    region,
                    topic,
                    feed.source,
                    feed.site_url,
                    feed.description
                ],
            )?;
            count += 1;
        }
        tx.commit()?;
        Ok(count)
    }

    /// Distinct regions (countries etc.) with feed counts, alphabetical.
    pub fn catalog_regions(&self) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT region, COUNT(*) FROM catalog_feeds
             WHERE region IS NOT NULL GROUP BY region ORDER BY region COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Distinct topics with feed counts, optionally scoped to one region.
    /// Ordered by frequency so common topics surface first.
    pub fn catalog_topics(&self, region: Option<&str>) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT topic, COUNT(*) FROM catalog_feeds
             WHERE topic IS NOT NULL AND (? IS NULL OR region = ?)
             GROUP BY topic ORDER BY COUNT(*) DESC",
        )?;
        let rows = stmt.query_map(params![region, region], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Catalog feeds matching an optional search term, region, and topic.
    /// `subscribed` is computed against the subscriptions table.
    pub fn catalog_feeds(
        &self,
        search: &str,
        region: Option<&str>,
        topic: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<CatalogFeed>> {
        let pattern = format!("%{}%", search.to_lowercase());
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.url, c.normalized_url, c.title, c.category, c.source,
                    c.site_url, c.description,
                    EXISTS(SELECT 1 FROM subscriptions s
                           WHERE s.normalized_url = c.normalized_url) AS subscribed
             FROM catalog_feeds c
             WHERE (? = '' OR lower(c.title) LIKE ? OR lower(c.url) LIKE ?)
               AND (? IS NULL OR c.region = ?)
               AND (? IS NULL OR c.topic = ?)
             ORDER BY c.title COLLATE NOCASE
             LIMIT ? OFFSET ?",
        )?;
        let rows = stmt.query_map(
            params![
                search.to_lowercase(),
                pattern,
                pattern,
                region,
                region,
                topic,
                topic,
                limit,
                offset
            ],
            map_catalog_feed,
        )?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn catalog_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM catalog_feeds", [], |r| r.get(0))?)
    }

    /// Id of the catalog feed with this normalized URL, if present.
    pub fn catalog_id_by_url(&self, normalized_url: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM catalog_feeds WHERE normalized_url = ?",
                [normalized_url],
                |r| r.get(0),
            )
            .optional()?)
    }

    // ---- subscriptions ------------------------------------------------------

    pub fn subscribe(&self, catalog_id: Option<i64>, url: &str, title: &str, site_url: Option<&str>, category: Option<&str>) -> Result<i64> {
        let normalized = normalize::normalize_url(url)
            .ok_or_else(|| anyhow::anyhow!("invalid feed url: {url}"))?;
        self.conn.execute(
            "INSERT INTO subscriptions(catalog_id, url, normalized_url, title, site_url, category)
             VALUES(?, ?, ?, ?, ?, ?)
             ON CONFLICT(normalized_url) DO UPDATE SET enabled = 1",
            params![catalog_id, url, normalized, title, site_url, category],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn unsubscribe(&self, normalized_url: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM subscriptions WHERE normalized_url = ?",
            [normalized_url],
        )?;
        Ok(())
    }

    pub fn unsubscribe_id(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM subscriptions WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn subscription_by_url(&self, normalized_url: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM subscriptions WHERE normalized_url = ?",
                [normalized_url],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn subscriptions(&self, enabled_only: bool) -> Result<Vec<Subscription>> {
        let sql = format!(
            "SELECT s.id, s.catalog_id, s.url, s.normalized_url, s.title, s.site_url,
                    s.category, s.subscribed_at, s.etag, s.last_modified, s.last_fetched_at,
                    s.enabled,
                    (SELECT COUNT(*) FROM articles a WHERE a.feed_id = s.id AND a.read = 0) AS unread
             FROM subscriptions s {} ORDER BY s.title COLLATE NOCASE",
            if enabled_only { "WHERE s.enabled = 1" } else { "" }
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], map_subscription)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn set_subscription_meta(
        &self,
        id: i64,
        etag: Option<&str>,
        last_modified: Option<&str>,
        title: Option<&str>,
        site_url: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE subscriptions SET
                etag = COALESCE(?, etag),
                last_modified = COALESCE(?, last_modified),
                title = CASE WHEN title = '' OR title IS NULL THEN COALESCE(?, title) ELSE title END,
                site_url = COALESCE(site_url, ?),
                last_fetched_at = unixepoch()
             WHERE id = ?",
            params![etag, last_modified, title, site_url, id],
        )?;
        Ok(())
    }

    // ---- articles -----------------------------------------------------------

    /// Insert parsed articles for a feed. Returns the number of new rows.
    pub fn insert_articles(&self, feed_id: i64, articles: &[NewArticle]) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut new_count = 0;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO articles(feed_id, uid, url, title, author, published_at, summary, content_html)
                 VALUES(?, ?, ?, ?, ?, ?, ?, ?)",
            )?;
            for a in articles {
                new_count += stmt.execute(params![
                    feed_id,
                    a.uid,
                    a.url,
                    a.title,
                    a.author,
                    a.published_at,
                    a.summary,
                    a.content_html
                ])?;
            }
        }
        tx.commit()?;
        Ok(new_count)
    }

    pub fn articles(
        &self,
        feed_id: Option<i64>,
        unread_only: bool,
        starred_only: bool,
        limit: i64,
    ) -> Result<Vec<Article>> {
        let sql = format!(
            "SELECT a.id, a.feed_id, s.title, a.uid, a.url, a.title, a.author,
                    a.published_at, a.summary, a.content_html, a.read, a.starred
             FROM articles a JOIN subscriptions s ON s.id = a.feed_id
             WHERE (? IS NULL OR a.feed_id = ?)
             {} {}
             ORDER BY a.published_at IS NULL, a.published_at DESC, a.fetched_at DESC
             LIMIT ?",
            if unread_only { "AND a.read = 0" } else { "" },
            if starred_only { "AND a.starred = 1" } else { "" }
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![feed_id, feed_id, limit], map_article)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Pinned (starred) articles, newest first. `search` is a plain-text
    /// substring match against the locally stored title, summary, and body
    /// — it never queries the remote articles.
    pub fn pinned_articles(&self, search: &str) -> Result<Vec<Article>> {
        let pattern = format!("%{}%", search.to_lowercase());
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.feed_id, s.title, a.uid, a.url, a.title, a.author,
                    a.published_at, a.summary, a.content_html, a.read, a.starred
             FROM articles a JOIN subscriptions s ON s.id = a.feed_id
             WHERE a.starred = 1
               AND (? = '' OR lower(a.title) LIKE ?
                    OR lower(a.summary) LIKE ? OR lower(a.content_html) LIKE ?)
             ORDER BY a.published_at IS NULL, a.published_at DESC, a.fetched_at DESC
             LIMIT 500",
        )?;
        let rows = stmt.query_map(
            params![search.to_lowercase(), pattern, pattern, pattern],
            map_article,
        )?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn article(&self, id: i64) -> Result<Option<Article>> {
        Ok(self
            .conn
            .query_row(
                "SELECT a.id, a.feed_id, s.title, a.uid, a.url, a.title, a.author,
                        a.published_at, a.summary, a.content_html, a.read, a.starred
                 FROM articles a JOIN subscriptions s ON s.id = a.feed_id
                 WHERE a.id = ?",
                [id],
                map_article,
            )
            .optional()?)
    }

    pub fn mark_read(&self, id: i64, read: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE articles SET read = ? WHERE id = ?",
            params![i64::from(read), id],
        )?;
        Ok(())
    }

    pub fn mark_all_read(&self, feed_id: Option<i64>) -> Result<()> {
        match feed_id {
            Some(id) => self.conn.execute(
                "UPDATE articles SET read = 1 WHERE feed_id = ?",
                [id],
            )?,
            None => self.conn.execute("UPDATE articles SET read = 1", [])?,
        };
        Ok(())
    }

    pub fn set_starred(&self, id: i64, starred: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE articles SET starred = ? WHERE id = ?",
            params![i64::from(starred), id],
        )?;
        Ok(())
    }

    pub fn unread_count(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM articles WHERE read = 0",
            [],
            |r| r.get(0),
        )?)
    }

    /// Latest unread articles across all feeds (for the applet popup).
    pub fn latest_unread(&self, limit: i64) -> Result<Vec<Article>> {
        self.articles(None, true, false, limit)
    }
}

fn map_catalog_feed(r: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogFeed> {
    Ok(CatalogFeed {
        id: r.get(0)?,
        url: r.get(1)?,
        normalized_url: r.get(2)?,
        title: r.get(3)?,
        category: r.get(4)?,
        source: r.get(5)?,
        site_url: r.get(6)?,
        description: r.get(7)?,
        subscribed: r.get::<_, i64>(8)? != 0,
    })
}

fn map_subscription(r: &rusqlite::Row<'_>) -> rusqlite::Result<Subscription> {
    Ok(Subscription {
        id: r.get(0)?,
        catalog_id: r.get(1)?,
        url: r.get(2)?,
        normalized_url: r.get(3)?,
        title: r.get(4)?,
        site_url: r.get(5)?,
        category: r.get(6)?,
        subscribed_at: r.get(7)?,
        etag: r.get(8)?,
        last_modified: r.get(9)?,
        last_fetched_at: r.get(10)?,
        enabled: r.get::<_, i64>(11)? != 0,
        unread: r.get(12)?,
    })
}

fn map_article(r: &rusqlite::Row<'_>) -> rusqlite::Result<Article> {
    Ok(Article {
        id: r.get(0)?,
        feed_id: r.get(1)?,
        feed_title: r.get(2)?,
        uid: r.get(3)?,
        url: r.get(4)?,
        title: r.get(5)?,
        author: r.get(6)?,
        published_at: r.get(7)?,
        summary: r.get(8)?,
        content_html: r.get(9)?,
        read: r.get::<_, i64>(10)? != 0,
        starred: r.get::<_, i64>(11)? != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Database {
        Database::open_at(Path::new(":memory:")).unwrap()
    }

    fn feed(url: &str, title: &str, source: &str) -> NewCatalogFeed {
        NewCatalogFeed {
            url: url.into(),
            title: title.into(),
            category: "Tech".into(),
            source: source.into(),
            site_url: None,
            description: None,
        }
    }

    #[test]
    fn catalog_dedupes_by_normalized_url() {
        let db = test_db();
        db.upsert_catalog_feed(&feed("https://www.example.com/feed", "A", "src1"))
            .unwrap();
        db.upsert_catalog_feed(&feed("https://example.com/feed/", "B", "src2"))
            .unwrap();
        assert_eq!(db.catalog_count().unwrap(), 1);
        let feeds = db.catalog_feeds("", None, None, 10, 0).unwrap();
        assert_eq!(feeds[0].source, "src1,src2");
        assert_eq!(feeds[0].title, "A");
    }

    #[test]
    fn subscribe_marks_catalog_entries() {
        let db = test_db();
        db.upsert_catalog_feed(&feed("https://example.com/feed", "A", "src"))
            .unwrap();
        let id = db
            .subscribe(None, "https://example.com/feed", "A", None, None)
            .unwrap();
        assert!(id > 0);
        let feeds = db.catalog_feeds("", None, None, 10, 0).unwrap();
        assert!(feeds[0].subscribed);
        db.unsubscribe("https://example.com/feed").unwrap();
        let feeds = db.catalog_feeds("", None, None, 10, 0).unwrap();
        assert!(!feeds[0].subscribed);
    }

    #[test]
    fn insert_articles_dedupes_by_uid() {
        let db = test_db();
        let feed_id = db
            .subscribe(None, "https://example.com/feed", "A", None, None)
            .unwrap();
        let article = NewArticle {
            uid: "guid-1".into(),
            url: "https://example.com/post".into(),
            title: "Post".into(),
            author: None,
            published_at: Some(1_700_000_000),
            summary: None,
            content_html: None,
        };
        assert_eq!(db.insert_articles(feed_id, std::slice::from_ref(&article)).unwrap(), 1);
        assert_eq!(db.insert_articles(feed_id, &[article]).unwrap(), 0);
        assert_eq!(db.unread_count().unwrap(), 1);
        let articles = db.articles(Some(feed_id), false, false, 10).unwrap();
        db.mark_read(articles[0].id, true).unwrap();
        assert_eq!(db.unread_count().unwrap(), 0);
    }

    #[test]
    fn search_filters_catalog() {
        let db = test_db();
        db.upsert_catalog_feed(&feed("https://rust-blog.com/feed", "Rust Blog", "src"))
            .unwrap();
        db.upsert_catalog_feed(&feed("https://python.org/feed", "Python Blog", "src"))
            .unwrap();
        assert_eq!(db.catalog_feeds("rust", None, None, 10, 0).unwrap().len(), 1);
        assert_eq!(
            db.catalog_feeds("", None, Some("Tech"), 10, 0).unwrap().len(),
            2
        );
        assert_eq!(
            db.catalog_feeds("", None, Some("News"), 10, 0).unwrap().len(),
            0
        );
    }

    #[test]
    fn region_and_topic_filters() {
        let db = test_db();
        for (url, category) in [
            ("https://us-news.example/feed", "United States / Local News"),
            ("https://us-tech.example/feed", "United States / Science & Technology"),
            ("https://br-bundle.example/feed", "countries/Brazil"),
            ("https://topic.example/feed", "recommended/Tech"),
        ] {
            let mut f = feed(url, "Feed", "src");
            f.category = category.into();
            db.upsert_catalog_feed(&f).unwrap();
        }

        let regions = db.catalog_regions().unwrap();
        assert_eq!(
            regions,
            vec![
                ("Brazil".to_string(), 1),
                ("United States".to_string(), 2)
            ]
        );

        let us_topics = db.catalog_topics(Some("United States")).unwrap();
        assert_eq!(us_topics.len(), 2);
        let all_topics = db.catalog_topics(None).unwrap();
        assert_eq!(all_topics.len(), 3);

        // Region filter covers both "X / Y" and "countries/X" rows.
        assert_eq!(
            db.catalog_feeds("", Some("United States"), None, 10, 0)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            db.catalog_feeds("", Some("Brazil"), None, 10, 0)
                .unwrap()
                .len(),
            1
        );
        // Topic filter hits "recommended/Tech" (region-less) and is
        // independent of region selection.
        assert_eq!(
            db.catalog_feeds("", None, Some("Tech"), 10, 0)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            db.catalog_feeds("", Some("United States"), Some("Local News"), 10, 0)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            db.catalog_feeds("", Some("Brazil"), Some("Local News"), 10, 0)
                .unwrap()
                .len(),
            0
        );
    }

    #[test]
    fn pinned_articles_search_is_local() {
        let db = test_db();
        let feed_id = db
            .subscribe(None, "https://example.com/feed", "Example", None, None)
            .unwrap();
        let articles = [
            NewArticle {
                uid: "a1".into(),
                url: "https://example.com/a1".into(),
                title: "Rust async patterns".into(),
                author: None,
                published_at: Some(1_700_000_000),
                summary: Some("Channels and tasks".into()),
                content_html: None,
            },
            NewArticle {
                uid: "a2".into(),
                url: "https://example.com/a2".into(),
                title: "Cooking tips".into(),
                author: None,
                published_at: Some(1_700_000_100),
                summary: None,
                content_html: Some("<p>Sourdough fermentation</p>".into()),
            },
            NewArticle {
                uid: "a3".into(),
                url: "https://example.com/a3".into(),
                title: "Unrelated".into(),
                author: None,
                published_at: Some(1_700_000_200),
                summary: None,
                content_html: None,
            },
        ];
        db.insert_articles(feed_id, &articles).unwrap();
        let all = db.articles(None, false, false, 10).unwrap();
        for a in &all {
            if a.title != "Unrelated" {
                db.set_starred(a.id, true).unwrap();
            }
        }

        // All pinned, newest first.
        let pinned = db.pinned_articles("").unwrap();
        assert_eq!(pinned.len(), 2);
        assert_eq!(pinned[0].title, "Cooking tips");

        // Search hits title, summary, and body content.
        assert_eq!(db.pinned_articles("async").unwrap().len(), 1);
        assert_eq!(db.pinned_articles("fermentation").unwrap().len(), 1);
        assert_eq!(db.pinned_articles("nomatch").unwrap().len(), 0);
        // Unpinned articles never appear.
        assert!(db
            .pinned_articles("Unrelated")
            .unwrap()
            .is_empty());
    }
}
