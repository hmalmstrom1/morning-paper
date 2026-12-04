//! Best-effort crawler for `AboutRSS/ALL-about-RSS` README.md.
//!
//! The repository is a directory of RSS tools/services rather than a clean feed
//! list, so extraction is heuristic: feed-shaped URLs found in link targets and
//! inline code spans are collected and grouped under the nearest heading. Some
//! noise is expected; URL normalization and dedupe happen downstream.

use anyhow::Result;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use crate::db::NewCatalogFeed;
use crate::normalize;

pub const SOURCE: &str = "all-about-rss";

const URL: &str = "https://raw.githubusercontent.com/AboutRSS/ALL-about-RSS/master/README.md";

static FEED_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://[^\s<>)"'`]+(?:/feed(?:s)?(?:/|\.xml|\?|$)|/rss(?:/|\.xml|\?|$)|/atom(?:\.xml|/|$)|\.(?:rss|atom|xml)(?:\?|$)|feed\.xml|/rss\.xml|rsshub)"#)
        .unwrap()
});

static BARE_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"https?://[^\s<>)"'`\]]+"#).unwrap());

/// Hosts that never contain user-feed content (badges, code hosts, CDNs).
const SKIP_HOSTS: &[&str] = &[
    "img.shields.io",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
    "bitbucket.org",
    "apps.apple.com",
    "play.google.com",
    "t.me",
    "twitter.com",
    "x.com",
    "creativecommons.org",
    "opensource.org",
    "w3.org",
    "wikipedia.org",
    "user-images.githubusercontent.com",
    "camo.githubusercontent.com",
];

/// Heading sections that are clearly not feed listings.
const SKIP_SECTIONS: &[&str] = &[
    "apps",
    "readers",
    "players",
    "instances",
    "rsshub",
    "opml",
    "cli",
    "telegram",
    "bots",
    "wechat",
    "freshrss",
    "miniflux",
    "tiny tiny rss",
    "feedly",
    "inoreader",
    "feedbin",
    "chrome",
    "firefox",
    "safari",
    "webpage",
    "docs",
    "communities",
    "tutorials",
];

pub async fn fetch(client: &reqwest::Client) -> Result<Vec<NewCatalogFeed>> {
    let text = client
        .get(URL)
        .header(reqwest::header::USER_AGENT, "morning-paper/0.1")
        .send()
        .await?
        .text()
        .await?;
    Ok(parse_markdown(&text))
}

fn is_feed_like(url: &str) -> bool {
    if !FEED_URL.is_match(url) {
        return false;
    }
    match url::Url::parse(url) {
        Ok(u) => {
            let host = u.host_str().unwrap_or_default().to_lowercase();
            !SKIP_HOSTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
                && !std::path::Path::new(u.path())
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        e.eq_ignore_ascii_case("png")
                            || e.eq_ignore_ascii_case("jpg")
                            || e.eq_ignore_ascii_case("jpeg")
                            || e.eq_ignore_ascii_case("svg")
                            || e.eq_ignore_ascii_case("gif")
                            || e.eq_ignore_ascii_case("webp")
                    })
        }
        Err(_) => false,
    }
}

fn section_ok(heading: &str) -> bool {
    let h = heading.to_lowercase();
    !SKIP_SECTIONS.iter().any(|s| h.contains(s))
}

fn parse_markdown(text: &str) -> Vec<NewCatalogFeed> {
    let mut feeds = Vec::new();
    let mut seen = BTreeSet::new();
    let mut heading = String::from("Uncategorized");
    let mut in_heading = false;
    let mut in_link_url: Option<String> = None;
    let mut link_text = String::new();

    for event in Parser::new(text) {
        match event {
            Event::Start(Tag::Heading { .. }) => {
                in_heading = true;
                heading.clear();
            }
            Event::End(TagEnd::Heading(_)) => {
                in_heading = false;
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                in_link_url = Some(dest_url.to_string());
                link_text.clear();
            }
            Event::End(TagEnd::Link) => {
                if let Some(url) = in_link_url.take()
                    && is_feed_like(&url)
                    && section_ok(&heading)
                    && seen.insert(url.clone())
                {
                    feeds.push(make_feed(&url, &link_text, &heading));
                }
            }
            Event::Text(t) => {
                if in_heading {
                    heading.push_str(&t);
                } else if in_link_url.is_some() {
                    link_text.push_str(&t);
                }
            }
            Event::Code(code) => {
                // Feed URLs are often shown as inline code. Scan the code span
                // for any feed-shaped URLs.
                for m in BARE_URL.find_iter(&code) {
                    let url = m.as_str();
                    if is_feed_like(url) && section_ok(&heading) && seen.insert(url.to_string()) {
                        feeds.push(make_feed(url, "", &heading));
                    }
                }
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                // Some entries embed feed links in raw HTML (e.g. <a href=...>).
                if html.contains("href") {
                    for m in BARE_URL.find_iter(&html) {
                        let url = m.as_str();
                        if is_feed_like(url)
                            && section_ok(&heading)
                            && seen.insert(url.to_string())
                        {
                            feeds.push(make_feed(url, "", &heading));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    feeds
}

fn make_feed(url: &str, title: &str, heading: &str) -> NewCatalogFeed {
    let title = title.trim();
    NewCatalogFeed {
        url: url.to_string(),
        title: if title.is_empty() {
            normalize::url_label(url)
        } else {
            title.to_string()
        },
        category: heading.trim().chars().take(60).collect(),
        source: SOURCE.into(),
        site_url: normalize::site_url(url),
        description: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r"
# RSS apps

- [Feeder](https://github.com/spacecowboy/Feeder): android reader
- badge ![stars](https://img.shields.io/badge.svg)

## Feed Resources/Providers/Recommendations

- [Acme News](https://acme.example.com/feed): daily news
- [Tech Wire](https://wire.example.com/rss.xml)
- `https://codel.example.com/atom.xml` some feed
";

    #[test]
    fn extracts_feed_links() {
        let feeds = parse_markdown(SAMPLE);
        let urls: Vec<_> = feeds.iter().map(|f| f.url.as_str()).collect();
        assert!(urls.contains(&"https://acme.example.com/feed"));
        assert!(urls.contains(&"https://wire.example.com/rss.xml"));
        assert!(urls.contains(&"https://codel.example.com/atom.xml"));
        assert!(!urls.iter().any(|u| u.contains("github.com")));
        assert!(!urls.iter().any(|u| u.contains("shields.io")));
    }

    #[test]
    fn titles_from_link_text() {
        let feeds = parse_markdown(SAMPLE);
        let acme = feeds
            .iter()
            .find(|f| f.url == "https://acme.example.com/feed")
            .unwrap();
        assert_eq!(acme.title, "Acme News");
        assert!(acme.category.contains("Feed Resources"));
    }
}
