//! Crawler for `plenaryapp/awesome-rss-feeds` — OPML files organized by topic
//! (`recommended/`) and country (`countries/`).

use anyhow::Result;
use futures_util::stream::{self, StreamExt};
use opml::OPML;
use serde::Deserialize;

use crate::db::NewCatalogFeed;
use crate::normalize;

pub const SOURCE: &str = "awesome-rss-feeds";

const TREE_API: &str =
    "https://api.github.com/repos/plenaryapp/awesome-rss-feeds/git/trees/master?recursive=1";
const RAW_BASE: &str = "https://raw.githubusercontent.com/plenaryapp/awesome-rss-feeds/master/";

#[derive(Deserialize)]
struct TreeResponse {
    tree: Vec<TreeEntry>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
}

/// Fetch and parse all OPML files in the repo. Returns feeds labeled by
/// `Topic/<name>` or `Country/<name>` categories.
pub async fn fetch(client: &reqwest::Client) -> Result<Vec<NewCatalogFeed>> {
    let tree: TreeResponse = client
        .get(TREE_API)
        .header(reqwest::header::USER_AGENT, "morning-paper/0.1")
        .send()
        .await?
        .json()
        .await?;
    if tree.truncated {
        tracing::warn!("awesome-rss-feeds tree listing truncated");
    }

    let paths: Vec<String> = tree
        .tree
        .iter()
        .map(|e| e.path.as_str())
        .filter(|p| {
            std::path::Path::new(p)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("opml"))
                && (p.starts_with("recommended/with_category/")
                    || p.starts_with("countries/with_category/"))
        })
        .map(str::to_string)
        .collect();

    let results = stream::iter(paths)
        .map(|path| {
            let client = client.clone();
            async move {
                let url = format!("{RAW_BASE}{path}");
                let text = client
                    .get(&url)
                    .header(reqwest::header::USER_AGENT, "morning-paper/0.1")
                    .send()
                    .await?
                    .text()
                    .await?;
                let group = path.split('/').next().unwrap_or("recommended");
                let file = std::path::Path::new(&path)
                    .file_stem()
                    .map_or_default(|s| s.to_string_lossy().into_owned());
                let category = format!("{group}/{file}");
                Ok::<_, anyhow::Error>(parse_opml(&text, &category))
            }
        })
        .buffer_unordered(8)
        .collect::<Vec<_>>()
        .await;

    let mut feeds = Vec::new();
    for result in results {
        match result {
            Ok(f) => feeds.extend(f),
            Err(e) => tracing::warn!(error = %e, "failed to fetch OPML file"),
        }
    }
    Ok(feeds)
}

/// Parse an OPML document, recursing into category outlines.
fn parse_opml(text: &str, category: &str) -> Vec<NewCatalogFeed> {
    let Ok(doc) = OPML::from_str(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for outline in &doc.body.outlines {
        collect_outline(outline, category, &mut out);
    }
    out
}

fn collect_outline(outline: &opml::Outline, category: &str, out: &mut Vec<NewCatalogFeed>) {
    if let Some(url) = outline.xml_url.as_deref().filter(|u| u.starts_with("http")) {
        let title = outline
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| outline.text.trim().to_string());
        out.push(NewCatalogFeed {
            url: url.to_string(),
            title: if title.is_empty() {
                normalize::url_label(url)
            } else {
                title
            },
            category: category.to_string(),
            source: SOURCE.into(),
            site_url: outline.html_url.clone().or_else(|| normalize::site_url(url)),
            description: outline.description.clone(),
        });
    }
    for child in &outline.outlines {
        collect_outline(child, category, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
        <opml version="2.0">
        <head><title>Tech</title></head>
        <body>
          <outline text="Tech">
            <outline text="Rust Blog" xmlUrl="https://blog.rust-lang.org/feed.xml" htmlUrl="https://blog.rust-lang.org"/>
            <outline text="Inside Rust" title="Inside Rust" xmlUrl="https://blog.rust-lang.org/inside-rust/feed.xml"/>
          </outline>
        </body>
        </opml>"#;

    #[test]
    fn parses_nested_opml() {
        let feeds = parse_opml(SAMPLE, "recommended/Tech");
        assert_eq!(feeds.len(), 2);
        assert_eq!(feeds[0].title, "Rust Blog");
        assert_eq!(feeds[0].category, "recommended/Tech");
        assert_eq!(feeds[0].site_url.as_deref(), Some("https://blog.rust-lang.org"));
        assert_eq!(feeds[1].title, "Inside Rust");
    }
}
