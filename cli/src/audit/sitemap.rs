//! sitemap.xml: a list of pages, or an index of more sitemaps.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, PartialEq, Eq)]
pub enum Sitemap {
    Pages(Vec<String>),
    Index(Vec<String>),
}

static ROOT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(?:[A-Za-z0-9_]+:)?(urlset|sitemapindex)\b").unwrap());
static LOC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<(?:[A-Za-z0-9_]+:)?loc>\s*(?:<!\[CDATA\[)?(.*?)(?:\]\]>)?\s*</(?:[A-Za-z0-9_]+:)?loc>")
        .unwrap()
});

impl Sitemap {
    /// The sitemap's addresses, or why it isn't a sitemap.
    pub fn parse(xml: &str) -> Result<Self, String> {
        let root = ROOT
            .captures(xml)
            .ok_or("has no <urlset> or <sitemapindex>")?;
        let locs = LOC
            .captures_iter(xml)
            .map(|c| c[1].trim().replace("&amp;", "&"))
            .collect();
        Ok(if &root[1] == "urlset" {
            Sitemap::Pages(locs)
        } else {
            Sitemap::Index(locs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pages() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://a.test/</loc><lastmod>2026-12-01</lastmod></url>
  <url><loc>
    https://a.test/ask?x=1&amp;y=2
  </loc></url>
</urlset>"#;
        assert_eq!(
            Sitemap::parse(xml),
            Ok(Sitemap::Pages(vec![
                "https://a.test/".into(),
                "https://a.test/ask?x=1&y=2".into()
            ]))
        );
    }

    #[test]
    fn reads_an_index() {
        let xml = "<sitemapindex><sitemap><loc><![CDATA[https://a.test/s1.xml]]></loc></sitemap></sitemapindex>";
        assert_eq!(
            Sitemap::parse(xml),
            Ok(Sitemap::Index(vec!["https://a.test/s1.xml".into()]))
        );
    }

    #[test]
    fn html_is_not_a_sitemap() {
        assert!(Sitemap::parse("<html><body>Not found</body></html>").is_err());
    }
}
