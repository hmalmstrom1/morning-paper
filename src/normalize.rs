use url::Url;

/// Query parameters stripped during normalization (tracking params that do not
/// identify a feed).
const STRIP_PARAMS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "fbclid",
    "gclid",
    "ref",
];

/// Normalize a feed URL for deduplication. Returns `None` for unparseable or
/// non-HTTP(S) input.
///
/// - Lowercases scheme and host, strips a leading `www.`
/// - Drops default ports, fragment, and tracking query params
/// - Sorts remaining query params for stable comparison
/// - Trims trailing slashes on the path
#[must_use]
pub fn normalize_url(raw: &str) -> Option<String> {
    let mut url = Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }

    let host = url.host_str()?.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    url.set_host(Some(&host)).ok()?;
    url.set_port(None).ok()?;
    url.set_fragment(None);

    let mut pairs: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| !STRIP_PARAMS.contains(&k.to_lowercase().as_str()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    pairs.sort();
    if pairs.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut().clear().extend_pairs(&pairs);
    }

    // Trim trailing slashes (keep "/" only when the path is otherwise empty).
    let path = url.path().trim_end_matches('/').to_string();
    let path = if path.is_empty() { "/".to_string() } else { path };
    url.set_path(&path);

    Some(url.to_string())
}

/// Short display label for a feed URL (host without `www.`).
#[must_use]
pub fn url_label(raw: &str) -> String {
    Url::parse(raw)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .map_or_else(
            || raw.to_string(),
            |h| h.strip_prefix("www.").unwrap_or(&h).to_string(),
        )
}

/// Best-effort site URL derived from a feed URL (scheme + host).
#[must_use]
pub fn site_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    Some(format!(
        "{}://{}",
        url.scheme(),
        url.host_str()?.to_lowercase()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercases_host_and_strips_www() {
        assert_eq!(
            normalize_url("HTTPS://WWW.Example.COM/feed.xml"),
            Some("https://example.com/feed.xml".into())
        );
    }

    #[test]
    fn strips_trailing_slash() {
        assert_eq!(
            normalize_url("https://example.com/feed/"),
            Some("https://example.com/feed".into())
        );
        assert_eq!(
            normalize_url("https://example.com/"),
            Some("https://example.com/".into())
        );
    }

    #[test]
    fn strips_tracking_params_sorts_rest() {
        assert_eq!(
            normalize_url("https://example.com/feed?b=2&utm_source=x&a=1"),
            Some("https://example.com/feed?a=1&b=2".into())
        );
    }

    #[test]
    fn drops_default_port_and_fragment() {
        assert_eq!(
            normalize_url("http://example.com:80/rss#frag"),
            Some("http://example.com/rss".into())
        );
    }

    #[test]
    fn rejects_non_http() {
        assert_eq!(normalize_url("ftp://example.com/feed"), None);
        assert_eq!(normalize_url("not a url"), None);
    }

    #[test]
    fn dedupes_equivalent_urls() {
        let a = normalize_url("https://www.example.com/atom.xml?utm_source=x").unwrap();
        let b = normalize_url("https://example.com/atom.xml").unwrap();
        assert_eq!(a, b);
    }
}
