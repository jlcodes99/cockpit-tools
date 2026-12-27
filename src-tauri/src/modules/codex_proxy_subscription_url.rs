//! Resolve pasted Clash Verge links before deduplication, storage and download.
//! Only the embedded HTTP(S) URL is a subscription. Never log it or a parse error.
use url::Url;

const INVALID: &str = "CATALOG_URL";

pub(super) struct Subscription {
    pub url: Url,
    pub name: Option<String>,
}

fn http_url(input: &str) -> Result<Url, String> {
    if input.len() > 8192 || input.chars().any(char::is_control) {
        return Err(INVALID.into());
    }
    let mut url = Url::parse(input).map_err(|_| INVALID)?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(INVALID.into());
    }
    url.set_fragment(None);
    // Some subscription generators append &key=value without the initial '?'.
    // Keep the original escapes, plus signs and parameter order for signed URLs.
    if url.query().is_none() {
        if let Some((path, query)) = url.path().split_once('&') {
            let (path, query) = (path.to_owned(), query.to_owned());
            url.set_path(&path);
            url.set_query(Some(&query));
        }
    }
    Ok(url)
}

/// An untrusted server may echo the path, token or password as a filename.
/// Use the same check for a wrapper name and for every origin in a redirect.
pub(super) fn safe_title(url: &Url, title: &str) -> bool {
    let contains_private_part = |part: &str| {
        part.len() >= 6
            && (title.contains(part)
                || urlencoding::decode(part).is_ok_and(|decoded| title.contains(decoded.as_ref())))
    };
    !url.password().is_some_and(contains_private_part)
        && !url
            .path_segments()
            .is_some_and(|mut parts| parts.any(contains_private_part))
        && !url.query_pairs().any(|(_, v)| contains_private_part(&v))
}

pub(super) fn parse(input: &str) -> Result<Subscription, String> {
    let input = input.trim().trim_start_matches('\u{feff}').trim();
    let scheme = input.split_once(':').map(|(s, _)| s).unwrap_or_default();
    if !scheme.eq_ignore_ascii_case("clash") && !scheme.eq_ignore_ascii_case("clash-verge") {
        return Ok(Subscription {
            url: http_url(input)?,
            name: None,
        });
    }
    let wrapper = Url::parse(input).map_err(|_| INVALID)?;
    let query = wrapper.query().ok_or(INVALID)?;
    // A raw nested URL owns everything after url=, including literal '&' and '+'.
    // query_pairs() would silently truncate its credentials or decode them twice.
    let (before, raw) = query
        .strip_prefix("url=")
        .map(|s| ("", s))
        .or_else(|| query.split_once("&url="))
        .ok_or(INVALID)?;
    let (mut raw, mut name_query) = (raw.trim(), before);
    if let Some((encoded, _)) = raw.split_once("&name=") {
        if !encoded.contains(['/', '?', '&']) {
            raw = encoded;
            name_query = query;
        }
    }
    let name = url::form_urlencoded::parse(name_query.as_bytes())
        .find(|(key, _)| key == "name")
        .and_then(|(_, value)| super::safe_generated_name(&value));
    let mut candidate = raw.to_owned();
    for _ in 0..2 {
        if Url::parse(&candidate).is_ok() {
            break;
        }
        candidate = urlencoding::decode(&candidate)
            .map_err(|_| INVALID)?
            .into_owned();
    }
    let url = http_url(&candidate)?;
    let name = name.filter(|title| safe_title(&url, title));
    Ok(Subscription { url, name })
}
