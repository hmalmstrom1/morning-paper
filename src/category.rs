//! Category normalization for the discover-page filters.
//!
//! Catalog sources store `category` in three formats:
//! - `"Country / Category"` (infobubble) — region and topic
//! - `"countries/X"` / `"recommended/X"` (awesome-rss-feeds) — region-only
//!   or topic-only, using the repo's directory names as prefixes
//! - flat strings (all-about-rss) — topic-only
//!
//! `split` normalizes these into `(region, topic)` pairs stored on each
//! catalog row so filtering and grouping don't need format knowledge.

fn nonempty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// Split a raw catalog category string into `(region, topic)`.
/// Either side may be `None` when the source format doesn't carry it.
#[must_use]
pub fn split(raw: &str) -> (Option<String>, Option<String>) {
    let raw = raw.trim();
    if let Some((region, topic)) = raw.split_once(" / ") {
        // infobubble "Country / Category" (topic may itself contain " / ")
        (nonempty(region), nonempty(topic))
    } else if let Some(rest) = raw.strip_prefix("countries/") {
        // awesome-rss-feeds per-country OPML bundles: region only
        (nonempty(rest), None)
    } else if let Some(rest) = raw.strip_prefix("recommended/") {
        // awesome-rss-feeds topic OPMLs: topic only
        (None, nonempty(rest))
    } else {
        (None, nonempty(raw))
    }
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn splits_country_slash_category() {
        assert_eq!(
            split("United States / Local News"),
            (Some("United States".into()), Some("Local News".into()))
        );
    }

    #[test]
    fn keeps_inner_slashes_in_topic() {
        assert_eq!(
            split("Honduras / World / International"),
            (Some("Honduras".into()), Some("World / International".into()))
        );
    }

    #[test]
    fn countries_prefix_is_region_only() {
        assert_eq!(split("countries/Brazil"), (Some("Brazil".into()), None));
    }

    #[test]
    fn recommended_prefix_is_topic_only() {
        assert_eq!(
            split("recommended/Tech"),
            (None, Some("Tech".into()))
        );
    }

    #[test]
    fn flat_and_slashless_topics() {
        assert_eq!(split("Jobs"), (None, Some("Jobs".into())));
        assert_eq!(
            split("RSS Feed Finding/Detection"),
            (None, Some("RSS Feed Finding/Detection".into()))
        );
        assert_eq!(split(""), (None, None));
    }
}
