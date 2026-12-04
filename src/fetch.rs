//! HTTP feed fetching with conditional-request support and `feed-rs` parsing.

use anyhow::{Context, Result};
use feed_rs::model::Feed;
use reqwest::StatusCode;
use reqwest::header;

use crate::models::NewArticle;

/// Outcome of fetching one feed.
#[derive(Debug)]
pub enum FetchOutcome {
    /// Server returned 304 — nothing changed since last fetch.
    NotModified,
    /// Fresh content parsed.
    Updated(Box<ParsedFeed>),
}

#[derive(Debug)]
pub struct ParsedFeed {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub articles: Vec<NewArticle>,
}

/// Fetch a feed with `ETag` / `Last-Modified` validators.
pub async fn fetch_feed(
    client: &reqwest::Client,
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<FetchOutcome> {
    let mut req = client
        .get(url)
        .header(header::USER_AGENT, "morning-paper/0.1")
        .header(header::ACCEPT, "application/rss+xml, application/atom+xml, application/feed+json, application/xml, text/xml;q=0.9, */*;q=0.1");
    if let Some(etag) = etag {
        req = req.header(header::IF_NONE_MATCH, etag);
    }
    if let Some(lm) = last_modified {
        req = req.header(header::IF_MODIFIED_SINCE, lm);
    }

    let resp = req.send().await.context("feed request failed")?;
    if resp.status() == StatusCode::NOT_MODIFIED {
        return Ok(FetchOutcome::NotModified);
    }
    let resp = resp.error_for_status().context("feed request error")?;

    let etag = resp
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let last_modified = resp
        .headers()
        .get(header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let bytes = resp.bytes().await?;
    let feed = feed_rs::parser::parse(&bytes[..]).context("feed parse failed")?;
    Ok(FetchOutcome::Updated(Box::new(parse_feed(
        feed,
        etag,
        last_modified,
    ))))
}

/// Fetch a full web page's HTML (readability source for the Web reader mode).
pub async fn fetch_page(client: &reqwest::Client, url: &str) -> Result<String> {
    let resp = client
        .get(url)
        .header(header::USER_AGENT, "morning-paper/0.1")
        .send()
        .await
        .context("page request failed")?
        .error_for_status()
        .context("page request error")?;
    Ok(resp.text().await?)
}

/// Fetch an article image: `image/*` content types only, capped at 15 MiB.
pub async fn fetch_image(
    client: &reqwest::Client,
    url: &str,
) -> Result<Vec<u8>> {
    const MAX_BYTES: u64 = 15 * 1024 * 1024;
    let resp = client
        .get(url)
        .header(header::USER_AGENT, "morning-paper/0.1")
        .header(header::ACCEPT, "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8")
        .send()
        .await
        .context("image request failed")?
        .error_for_status()
        .context("image request error")?;
    if resp
        .content_length()
        .is_some_and(|len| len > MAX_BYTES)
    {
        anyhow::bail!("image too large");
    }
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    // Some servers omit/!genericize the type; only reject explicit non-images.
    if !content_type.is_empty()
        && !content_type.starts_with("image/")
        && content_type != "application/octet-stream"
    {
        anyhow::bail!("not an image: {content_type}");
    }
    let bytes = resp.bytes().await?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_BYTES {
        anyhow::bail!("image too large");
    }
    Ok(bytes.to_vec())
}

/// Extract the readable article body from page HTML as markdown, using the
/// readabilityrs port of Mozilla's Readability (with its own markdown
/// standardization pass enabled).
pub fn extract_article_markdown(html: &str, url: &str) -> Result<String> {
    let options = readabilityrs::ReadabilityOptions::builder()
        .output_markdown(true)
        .build();
    let readability =
        readabilityrs::Readability::new(html, Some(url), Some(options))
            .context("readability init failed")?;
    let article = readability
        .parse()
        .context("no readable article found on page")?;
    article
        .markdown_content
        .filter(|m| !m.trim().is_empty())
        .context("readability extracted empty content")
}

fn parse_feed(feed: Feed, etag: Option<String>, last_modified: Option<String>) -> ParsedFeed {
    let title = feed.title.map(|t| t.content).filter(|t| !t.is_empty());
    let site_url = feed
        .links
        .iter()
        .find(|l| l.rel.as_deref() == Some("alternate") || l.rel.is_none())
        .map(|l| l.href.clone());

    let articles = feed
        .entries
        .into_iter()
        .map(|e| {
            let link = e.links.first().map_or_default(|l| l.href.clone());
            let published = e
                .published
                .or(e.updated)
                .map(|d| d.timestamp())
                .filter(|t| *t != 0);
            let title = e
                .title
                .map(|t| t.content)
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| link.clone());
            let author = e
                .authors
                .first()
                .map(|a| a.name.clone())
                .filter(|a| !a.is_empty());
            // Prefer full content; fall back to summary.
            let content_html = e
                .content
                .and_then(|c| c.body)
                .or_else(|| e.summary.clone().map(|s| s.content));
            let summary = e.summary.map(|s| s.content);
            // Stable dedupe key: guid > link > title+date.
            let uid = if !e.id.is_empty() {
                e.id
            } else if !link.is_empty() {
                link.clone()
            } else {
                format!("{title}-{}", published.unwrap_or_default())
            };
            NewArticle {
                uid,
                url: link,
                title,
                author,
                published_at: published,
                summary,
                content_html,
            }
        })
        .collect();

    ParsedFeed {
        etag,
        last_modified,
        title,
        site_url,
        articles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use feed_rs::parser;

    const RSS: &str = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel>
        <title>Test Feed</title><link>https://example.com</link>
        <item><title>Post One</title><link>https://example.com/one</link>
              <guid>guid-one</guid><pubDate>Mon, 04 Dec 2023 10:00:00 +0000</pubDate>
              <description>Summary one</description></item>
        </channel></rss>"#;

    #[test]
    fn parses_rss_entry() {
        let feed = parser::parse(RSS.as_bytes()).unwrap();
        let parsed = parse_feed(feed, None, None);
        assert_eq!(parsed.title.as_deref(), Some("Test Feed"));
        assert_eq!(parsed.articles.len(), 1);
        let a = &parsed.articles[0];
        assert_eq!(a.uid, "guid-one");
        assert_eq!(a.url, "https://example.com/one");
        assert_eq!(a.title, "Post One");
        assert!(a.published_at.is_some());
    }

    /// Live-network check of the web-mode image pipeline: fetch a real
    /// article page, extract markdown, resolve its image URLs, download
    /// one. Run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "requires network access"]
    async fn live_web_image_fetch() {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .unwrap();
        let page_url = "https://www.penny-arcade.com/news/post/2026/11/23/overpower-sponsored-stream-at-2pm-pst";
        let html = fetch_page(&client, page_url).await.unwrap();
        let md = extract_article_markdown(&html, page_url).unwrap();
        let items: Vec<cosmic::widget::markdown::Item> =
            cosmic::widget::markdown::parse(&md).collect();
        let mut urls = Vec::new();
        for item in &items {
            if let cosmic::widget::markdown::Item::Image { url, .. } = item {
                urls.push(url.clone());
            }
        }
        println!("image urls: {urls:?}");
        assert_ne!(urls, [] as [std::string::String; 0]);
        let bytes = fetch_image(&client, &urls[0]).await.unwrap();
        assert_ne!(bytes, [] as [u8; 0]);
        println!("fetched {} bytes", bytes.len());
    }

    const PAGE: &str = r#"<!DOCTYPE html><html><body>
        <nav><a href="/">Home</a></nav>
        <article><h1>Real Story</h1>
        <p>This is the actual article body. It is long enough to look like a
        real paragraph to the readability scorer, with real sentences and a
        few commas, so extraction should pick it up.</p>
        <p>A second paragraph to make it heavier.</p>
        </article>
        <footer>Copyright whatever</footer></body></html>"#;

    #[test]
    fn readability_extracts_markdown() {
        let md = extract_article_markdown(PAGE, "https://example.com/story")
            .expect("extraction should succeed");
        assert!(md.contains("actual article body"), "got: {md}");
    }
}
