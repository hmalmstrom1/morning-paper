//! Crawler for the `InfoBubble` public sources catalog
//! (`wokenlex/infobubble-support` → `Sources/all.sources.rss.yaml`).
//!
//! The YAML is `Country -> Category -> [feed urls]`; categories in the app
//! become `Country / Category`.

use anyhow::Result;
use serde_yaml::Value;

use crate::db::NewCatalogFeed;
use crate::normalize;

pub const SOURCE: &str = "infobubble";

const URL: &str =
    "https://raw.githubusercontent.com/wokenlex/infobubble-support/main/Sources/all.sources.rss.yaml";

pub async fn fetch(client: &reqwest::Client) -> Result<Vec<NewCatalogFeed>> {
    let text = client
        .get(URL)
        .header(reqwest::header::USER_AGENT, "morning-paper/0.1")
        .send()
        .await?
        .text()
        .await?;
    Ok(parse_yaml(&text))
}

fn parse_yaml(text: &str) -> Vec<NewCatalogFeed> {
    let Ok(Value::Mapping(countries)) = serde_yaml::from_str::<Value>(text) else {
        return Vec::new();
    };

    let mut feeds = Vec::new();
    for (country, cats) in countries {
        let Some(country) = country.as_str() else { continue };
        let Value::Mapping(cats) = cats else { continue };
        for (category, urls) in cats {
            let Some(category) = category.as_str() else {
                continue;
            };
            let Value::Sequence(urls) = urls else { continue };
            for url in urls {
                let Some(url) = url.as_str() else { continue };
                if !url.starts_with("http") {
                    continue;
                }
                feeds.push(NewCatalogFeed {
                    url: url.to_string(),
                    title: normalize::url_label(url),
                    category: format!("{country} / {category}"),
                    source: SOURCE.into(),
                    site_url: normalize::site_url(url),
                    description: None,
                });
            }
        }
    }
    feeds
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r"
Afghanistan:
  'Business & Economy':
    - 'https://www.ndc.gov.af/feed'
  'Local News':
    - 'https://km.gov.af/rss'
Albania:
  Other:
    - 'https://example.al/feed/'
";

    #[test]
    fn parses_country_category_map() {
        let feeds = parse_yaml(SAMPLE);
        assert_eq!(feeds.len(), 3);
        assert_eq!(feeds[0].category, "Afghanistan / Business & Economy");
        assert_eq!(feeds[0].title, "ndc.gov.af");
        assert_eq!(feeds[2].site_url.as_deref(), Some("https://example.al"));
    }
}
