//! What a crawler reads from a page's HTML: whether it may be indexed, its
//! title and description, canonical address, structured data and analytics
//! tag. Whether the wording is any good is beedle-review's job.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

#[derive(Debug, Default, PartialEq)]
pub struct Page {
    pub title: Option<String>,
    pub description: Option<String>,
    pub canonical: Option<String>,
    /// From `<meta name="robots">` or `googlebot`.
    pub noindex: bool,
    /// The `@type` of every node in the page's JSON-LD.
    pub types: Vec<String>,
    /// JSON-LD blocks that aren't valid JSON, by their parse error.
    pub bad_json_ld: Vec<String>,
    /// GA4 measurement ids the page loads or configures.
    pub ga4: Vec<String>,
    /// Google Tag Manager containers, which may load GA4 where the HTML can't show it.
    pub gtm: Vec<String>,
}

static TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<title\b[^>]*>(.*?)</title>").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<(meta|link)\b([^>]*)>").unwrap());
static ATTR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)([a-zA-Z_:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#).unwrap()
});
static SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<script\b([^>]*)>(.*?)</script>").unwrap());
static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
static GA4: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:googletagmanager\.com/gtag/js\?id=|gtag\(\s*['"]config['"]\s*,\s*['"])(G-[A-Z0-9]{4,16})"#,
    )
    .unwrap()
});
static GTM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"googletagmanager\.com/(?:gtm\.js\?id=|ns\.html\?id=)(GTM-[A-Z0-9]+)|['"](GTM-[A-Z0-9]{4,12})['"]"#)
        .unwrap()
});

impl Page {
    pub fn parse(html: &str) -> Self {
        let html = COMMENT.replace_all(html, "");
        let mut page = Page {
            title: TITLE
                .captures(&html)
                .map(|c| clean(&c[1]))
                .filter(|t| !t.is_empty()),
            ..Page::default()
        };

        for tag in TAG.captures_iter(&html) {
            let attrs = attrs(&tag[2]);
            let get = |name: &str| {
                attrs
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.as_str())
            };
            match tag[1].to_ascii_lowercase().as_str() {
                "meta" => {
                    let name = get("name").unwrap_or("").to_ascii_lowercase();
                    let content = get("content").unwrap_or("");
                    match name.as_str() {
                        "description" if page.description.is_none() => {
                            page.description = Some(clean(content)).filter(|d| !d.is_empty());
                        }
                        "robots" | "googlebot" => {
                            page.noindex |= has_noindex(content);
                        }
                        _ => {}
                    }
                }
                _ => {
                    let rel = get("rel").unwrap_or("").to_ascii_lowercase();
                    if rel.split_whitespace().any(|r| r == "canonical") && page.canonical.is_none()
                    {
                        page.canonical = get("href").map(|h| decode(h).trim().to_owned());
                    }
                }
            }
        }

        for script in SCRIPT.captures_iter(&html) {
            let attrs = attrs(&script[1]);
            let is_json_ld = attrs
                .iter()
                .any(|(k, v)| k == "type" && v.trim().eq_ignore_ascii_case("application/ld+json"));
            if !is_json_ld {
                continue;
            }
            match serde_json::from_str::<Value>(script[2].trim()) {
                Ok(value) => collect_types(&value, &mut page.types),
                Err(e) => page.bad_json_ld.push(e.to_string()),
            }
        }

        for c in GA4.captures_iter(&html) {
            push_unique(&mut page.ga4, &c[1]);
        }
        for c in GTM.captures_iter(&html) {
            if let Some(id) = c.get(1).or(c.get(2)) {
                push_unique(&mut page.gtm, id.as_str());
            }
        }
        page
    }

    /// A node for a business with an address or area, the markup a local
    /// listing is matched against.
    pub fn has_local_business(&self) -> bool {
        self.types
            .iter()
            .any(|t| t.ends_with("Business") || t == "ProfessionalService" || t.ends_with("Store"))
    }
}

/// Whether an `X-Robots-Tag` or robots meta value keeps the page out of the index.
pub fn has_noindex(value: &str) -> bool {
    value
        .split([',', ' '])
        .map(|v| v.trim().to_ascii_lowercase())
        .any(|v| v == "noindex" || v == "none")
}

fn attrs(text: &str) -> Vec<(String, String)> {
    ATTR.captures_iter(text)
        .map(|c| {
            let value = c
                .get(2)
                .or(c.get(3))
                .or(c.get(4))
                .map_or("", |m| m.as_str());
            (c[1].to_ascii_lowercase(), decode(value))
        })
        .collect()
}

fn collect_types(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|v| collect_types(v, out)),
        Value::Object(map) => {
            match map.get("@type") {
                Some(Value::String(t)) => push_unique(out, t),
                Some(Value::Array(ts)) => ts
                    .iter()
                    .filter_map(Value::as_str)
                    .for_each(|t| push_unique(out, t)),
                _ => {}
            }
            if let Some(graph) = map.get("@graph") {
                collect_types(graph, out);
            }
        }
        _ => {}
    }
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|i| i == item) {
        list.push(item.to_owned());
    }
}

/// Text with entities decoded and runs of whitespace made one space.
fn clean(text: &str) -> String {
    decode(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<!doctype html><html><head>
<meta charset="utf-8">
<title>
  Photo booth rental &amp; more | The Alleyway
</title>
<meta content="Booths for parties in Phoenix." name='description'>
<meta name="robots" content="index, follow">
<link rel="canonical" href="https://thealleyway.info/">
<!-- <meta name="robots" content="noindex"> -->
<script async src="https://www.googletagmanager.com/gtag/js?id=G-AB12CD34EF"></script>
<script>gtag('config', 'G-AB12CD34EF', {allow_ad_personalization_signals: false});</script>
<script type="application/ld+json">
{"@context":"https://schema.org","@graph":[{"@type":"EntertainmentBusiness","name":"The Alleyway"},{"@type":["WebSite","Thing"]}]}
</script>
<script type="application/ld+json">{"@type": "FAQPage",}</script>
</head><body></body></html>"#;

    #[test]
    fn reads_the_head() {
        let p = Page::parse(PAGE);
        assert_eq!(
            p.title.as_deref(),
            Some("Photo booth rental & more | The Alleyway")
        );
        assert_eq!(
            p.description.as_deref(),
            Some("Booths for parties in Phoenix.")
        );
        assert_eq!(p.canonical.as_deref(), Some("https://thealleyway.info/"));
        assert!(!p.noindex, "a commented-out tag doesn't count");
        assert_eq!(p.ga4, vec!["G-AB12CD34EF"]);
        assert!(p.gtm.is_empty());
        assert_eq!(p.types, vec!["EntertainmentBusiness", "WebSite", "Thing"]);
        assert_eq!(p.bad_json_ld.len(), 1);
        assert!(p.has_local_business());
    }

    #[test]
    fn an_empty_page_has_nothing() {
        let p = Page::parse("<html><title>  </title></html>");
        assert_eq!(p, Page::default());
        assert!(!p.has_local_business());
    }

    #[test]
    fn sees_noindex_and_tag_manager() {
        let p = Page::parse(
            r#"<meta name="ROBOTS" content="NOINDEX,nofollow"><script src="https://www.googletagmanager.com/gtm.js?id=GTM-ABC123"></script>"#,
        );
        assert!(p.noindex);
        assert_eq!(p.gtm, vec!["GTM-ABC123"]);
        assert!(has_noindex("none"));
        assert!(!has_noindex("nofollow"));
    }
}
