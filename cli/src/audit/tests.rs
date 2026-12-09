use std::collections::BTreeMap;

use super::fetch::{Canned, Reply};
use super::*;

fn target() -> Target {
    Target {
        site: "https://a.test".into(),
        host: "a.test".into(),
        kind: Some(Kind::LocalService),
        measurement_id: Some("G-AB12CD34EF".into()),
        pagespeed_key: None,
        max_pages: 30,
        speed: false,
        short_links: Vec::new(),
        notes: Vec::new(),
    }
}

fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> Result<Reply, String> {
    Ok(Reply {
        status,
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<BTreeMap<_, _>>(),
        body: body.into(),
    })
}

fn moved(to: &str) -> Result<Reply, String> {
    reply(301, &[("location", to)], "")
}

fn html(body: &str) -> Result<Reply, String> {
    reply(200, &[("content-type", "text/html; charset=utf-8")], body)
}

const GOOD_HEAD: &str = r#"<html><head><title>Photo booths | A</title>
<meta name="description" content="Booths for parties.">
<link rel="canonical" href="https://a.test/">
<script async src="https://www.googletagmanager.com/gtag/js?id=G-AB12CD34EF"></script>
<script type="application/ld+json">{"@type":"LocalBusiness","name":"A"}</script>
</head></html>"#;

const ASK: &str = r#"<html><head><title>Ask | A</title>
<meta name="description" content="Ask for a date.">
<link rel="canonical" href="/ask">
<script>gtag('config', 'G-AB12CD34EF');</script>
</head></html>"#;

/// A site with nothing missing.
fn good_site() -> Vec<(&'static str, Result<Reply, String>)> {
    vec![
        ("https://a.test/", html(GOOD_HEAD)),
        ("http://a.test/", moved("https://a.test/")),
        ("http://www.a.test/", moved("https://a.test/")),
        ("https://www.a.test/", moved("https://a.test/")),
        (
            "https://a.test/robots.txt",
            reply(
                200,
                &[("content-type", "text/plain")],
                "User-agent: *\nAllow: /\n\nUser-agent: GPTBot\nDisallow: /\n\nSitemap: https://a.test/sitemap.xml\n",
            ),
        ),
        (
            "https://a.test/sitemap.xml",
            reply(
                200,
                &[("content-type", "application/xml")],
                "<urlset><url><loc>https://a.test/</loc></url><url><loc>https://a.test/ask</loc></url></urlset>",
            ),
        ),
        ("https://a.test/ask", html(ASK)),
    ]
}

fn with(
    mut site: Vec<(&'static str, Result<Reply, String>)>,
    url: &'static str,
    r: Result<Reply, String>,
) -> Canned {
    site.retain(|(u, _)| *u != url);
    site.push((url, r));
    Canned(site)
}

fn messages(report: &Report) -> Vec<String> {
    report
        .gaps
        .iter()
        .map(|g| {
            format!(
                "{} {} {}: {} {:?}",
                g.severity, g.owner, g.area, g.message, g.pages
            )
        })
        .collect()
}

#[test]
fn a_good_site_has_no_gaps() {
    let report = audit(&Canned(good_site()), &target());
    assert!(report.gaps.is_empty(), "{:#?}", messages(&report));
    assert_eq!(report.pages, vec!["https://a.test/", "https://a.test/ask"]);
    assert_eq!(report.redirects.len(), 3);
    assert!(report.bots.iter().any(|b| b.bot == "GPTBot" && !b.allowed));
    assert!(report.notes[0].contains("GPTBot"), "{:?}", report.notes);
}

#[test]
fn an_unreachable_site_is_one_critical_gap() {
    let report = audit(&Canned(vec![]), &target());
    assert_eq!(report.gaps.len(), 1);
    assert_eq!(report.gaps[0].severity, Severity::Critical);
    assert_eq!(report.gaps[0].owner, Owner::Owner);
}

#[test]
fn blocking_search_and_ai_bots_is_ranked_first() {
    let web = with(
        good_site(),
        "https://a.test/robots.txt",
        reply(
            200,
            &[],
            "User-agent: *\nDisallow: /\n\nUser-agent: Googlebot\nAllow: /\n\nSitemap: https://a.test/sitemap.xml\n",
        ),
    );
    let report = audit(&web, &target());
    let first = &report.gaps[0];
    assert_eq!(
        (first.severity, first.owner),
        (Severity::Critical, Owner::Beedle)
    );
    assert!(first.message.contains("Bingbot"), "{}", first.message);
    assert!(!first.message.contains("Googlebot"));
    let ai = report
        .gaps
        .iter()
        .find(|g| g.owner == Owner::Owner)
        .unwrap();
    assert_eq!(ai.severity, Severity::High);
    assert!(ai.message.contains("OAI-SearchBot") && ai.message.contains("Claude-SearchBot"));
}

#[test]
fn a_missing_tag_and_head_are_split_by_owner() {
    let web = with(
        good_site(),
        "https://a.test/ask",
        html("<html><head><meta name=robots content=noindex></head></html>"),
    );
    let report = audit(&web, &target());
    let m = messages(&report);
    assert_eq!(
        m,
        vec![
            r#"high beedle pages: kept out of search by noindex ["/ask"]"#,
            r#"medium beedle pages: no <title> ["/ask"]"#,
            r#"medium beedle pages: no meta description ["/ask"]"#,
            r#"low beedle pages: no canonical address ["/ask"]"#,
            r#"low addison analytics: no analytics tag for G-AB12CD34EF; visits that start here aren't counted; fine if they're left out on purpose ["/ask"]"#,
        ]
    );
}

#[test]
fn a_noindex_home_page_is_critical() {
    let web = with(
        good_site(),
        "https://a.test/",
        reply(200, &[("x-robots-tag", "noindex")], GOOD_HEAD),
    );
    let report = audit(&web, &target());
    assert_eq!(report.gaps[0].severity, Severity::Critical);
    assert_eq!(report.gaps[0].pages, vec!["/"]);
}

#[test]
fn the_wrong_tag_is_caught() {
    let web = with(
        good_site(),
        "https://a.test/ask",
        html(&ASK.replace("G-AB12CD34EF", "G-OTHER1234")),
    );
    let report = audit(&web, &target());
    assert_eq!(
        messages(&report),
        vec![
            r#"high addison analytics: the analytics tag isn't the site file's G-AB12CD34EF ["/ask (G-OTHER1234)"]"#
        ]
    );
}

#[test]
fn an_unrecorded_tag_asks_for_the_site_file() {
    let mut t = target();
    t.measurement_id = None;
    let report = audit(&Canned(good_site()), &t);
    assert_eq!(
        messages(&report),
        vec![
            "low addison analytics: pages load G-AB12CD34EF, but the site file has no analytics.measurement_id to check it against []"
        ]
    );
}

#[test]
fn redirect_gaps() {
    let mut site = good_site();
    site.retain(|(u, _)| !u.contains("www") && *u != "http://a.test/");
    site.push(("http://a.test/", reply(200, &[], GOOD_HEAD)));
    site.push((
        "https://www.a.test/",
        reply(302, &[("location", "http://a.test/")], ""),
    ));
    let report = audit(&Canned(site), &target());
    let m = messages(&report);
    assert!(
        m.iter().any(|g| g
            .starts_with("high addison redirects: http://a.test/ ends at http://a.test/ (200)")),
        "{m:#?}"
    );
    assert!(
        m.iter().any(|g| g
            .starts_with("medium addison redirects: https://www.a.test/ ends at http://a.test/")),
        "{m:#?}"
    );
    assert!(
        m.iter()
            .any(|g| g.starts_with("low addison redirects: http://www.a.test/ doesn't answer")),
        "{m:#?}"
    );
}

#[test]
fn a_two_hop_temporary_redirect_is_low() {
    let web = with(
        good_site(),
        "http://a.test/",
        reply(302, &[("location", "http://www.a.test/")], ""),
    );
    let report = audit(&web, &target());
    let m = messages(&report);
    assert_eq!(
        m,
        vec![
            "low addison redirects: http://a.test/ takes 2 redirects to reach https://a.test/; one is enough []",
            "low addison redirects: http://a.test/ redirects with 302 (temporary); use 301 or 308 so search engines move to https://a.test/ []",
        ]
    );
}

#[test]
fn sitemap_problems() {
    let web = with(
        good_site(),
        "https://a.test/sitemap.xml",
        reply(
            200,
            &[],
            "<sitemapindex><sitemap><loc>https://a.test/pages.xml</loc></sitemap></sitemapindex>",
        ),
    );
    let mut site = web.0;
    site.push((
        "https://a.test/pages.xml",
        reply(200, &[], "<urlset><url><loc>https://a.test/ask</loc></url><url><loc>https://other.test/x</loc></url><url><loc>https://a.test/old</loc></url><url><loc>https://a.test/gone</loc></url></urlset>"),
    ));
    site.push(("https://a.test/old", moved("https://a.test/ask")));
    site.push(("https://a.test/gone", reply(404, &[], "")));
    let report = audit(&Canned(site), &target());
    assert_eq!(
        report.sitemaps,
        vec!["https://a.test/sitemap.xml", "https://a.test/pages.xml"]
    );
    assert_eq!(
        messages(&report),
        vec![
            r#"high beedle sitemap: the sitemap lists pages that don't load ["/gone (404)"]"#,
            r#"medium beedle sitemap: the sitemap lists addresses that aren't on https://a.test; crawlers skip them ["https://other.test/x"]"#,
            r#"medium beedle sitemap: the sitemap lists addresses that redirect; list where they end instead ["/old"]"#,
            "low beedle sitemap: the sitemap doesn't list the home page []",
        ]
    );
}

#[test]
fn no_robots_and_no_sitemap() {
    let mut site = good_site();
    site.retain(|(u, _)| !u.ends_with("robots.txt") && !u.ends_with("sitemap.xml"));
    site.push(("https://a.test/robots.txt", reply(404, &[], "")));
    site.push(("https://a.test/sitemap.xml", html("<html>not found</html>")));
    let report = audit(&Canned(site), &target());
    assert_eq!(
        messages(&report),
        vec![
            "high beedle sitemap: https://a.test/sitemap.xml isn't a sitemap: it has no <urlset> or <sitemapindex> []",
            "low beedle robots.txt: https://a.test/robots.txt answers 404: every crawler is let in, but nothing points them to the sitemap []",
        ]
    );
    assert!(report.bots.iter().all(|b| b.allowed));
}

#[test]
fn a_home_page_sent_off_the_site_is_critical() {
    let web = with(
        good_site(),
        "https://a.test/",
        moved("https://parked.test/"),
    );
    let mut site = web.0;
    site.push(("https://parked.test/", html(GOOD_HEAD)));
    let report = audit(&Canned(site), &target());
    assert_eq!(
        messages(&report)[0],
        "critical addison site: https://a.test/ redirects to https://parked.test/, off the site []"
    );
}

#[test]
fn local_business_markup_is_expected_on_a_local_service() {
    let web = with(
        good_site(),
        "https://a.test/",
        html(&GOOD_HEAD.replace("LocalBusiness", "WebSite")),
    );
    let report = audit(&web, &target());
    assert_eq!(report.gaps.len(), 1, "{:#?}", messages(&report));
    assert!(
        report.gaps[0]
            .message
            .starts_with("no page has LocalBusiness")
    );

    let mut product = target();
    product.kind = Some(Kind::Product);
    let web = with(
        good_site(),
        "https://a.test/",
        html(&GOOD_HEAD.replace("LocalBusiness", "WebSite")),
    );
    assert!(audit(&web, &product).gaps.is_empty());
}

#[test]
fn max_pages_limits_the_crawl() {
    let mut t = target();
    t.max_pages = 1;
    let report = audit(&Canned(good_site()), &t);
    assert_eq!(report.pages, vec!["https://a.test/"]);
    assert!(
        report.notes.iter().any(|n| n.contains("--max-pages")),
        "{:?}",
        report.notes
    );
}

#[test]
fn speed_scores_become_gaps() {
    let mut t = target();
    t.speed = true;
    let psi = |score: f64| {
        reply(
            200,
            &[("content-type", "application/json")],
            &format!(
                r#"{{"lighthouseResult":{{"categories":{{"performance":{{"score":{score}}}}},"audits":{{}}}}}}"#
            ),
        )
    };
    let mut site = good_site();
    site.push(("https://www.googleapis.com/pagespeedonline/v5/runPagespeed?url=https%3A%2F%2Fa.test%2F&strategy=mobile&category=performance", psi(0.42)));
    site.push(("https://www.googleapis.com/pagespeedonline/v5/runPagespeed?url=https%3A%2F%2Fa.test%2F&strategy=desktop&category=performance", reply(429, &[], r#"{"error":{"message":"Quota exceeded"}}"#)));
    let report = audit(&Canned(site), &t);
    assert_eq!(
        messages(&report),
        vec!["high beedle speed: phone speed scores 42 of 100 on https://a.test/: phone 42 []"]
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n
                .starts_with("desktop speed not checked: PageSpeed answered 429: Quota exceeded")),
        "{:?}",
        report.notes
    );
}

#[test]
fn renders_ranked_text() {
    let web = with(good_site(), "https://a.test/", html("<html></html>"));
    let text = render(&audit(&web, &target()));
    assert!(text.starts_with("addison audit of https://a.test\n\ngaps, most important first:\n  1. high     addison analytics: no analytics tag"), "{text}");
    assert!(text.contains("\n                      /\n"), "{text}");
    assert!(
        text.contains("  blocked  GPTBot             AI training  OpenAI training\n"),
        "{text}"
    );
    assert!(text.ends_with("wording and page checks are beedle-review's: run it on\n  https://a.test/\n  https://a.test/ask\n"), "{text}");
}

#[test]
fn the_home_page_without_a_tag_is_high() {
    let web = with(
        good_site(),
        "https://a.test/",
        html(&GOOD_HEAD.replace("G-AB12CD34EF", "")),
    );
    let report = audit(&web, &target());
    assert_eq!(
        messages(&report),
        vec![
            r#"high addison analytics: no analytics tag for G-AB12CD34EF; visits here aren't counted ["/"]"#
        ]
    );
}

#[test]
fn short_links_forward_to_tagged_addresses() {
    let mut t = target();
    let ig = "https://a.test/?utm_source=instagram&utm_medium=social";
    t.short_links = vec![
        ("/go/ig".into(), ig.into()),
        (
            "/go/card".into(),
            "https://a.test/?utm_source=card&utm_medium=qr".into(),
        ),
        ("/go/plain".into(), "https://a.test/ask".into()),
        (
            "/go/new".into(),
            "https://a.test/?utm_source=new&utm_medium=qr".into(),
        ),
    ];
    let mut site = good_site();
    site.push(("https://a.test/go/ig", reply(302, &[("location", ig)], "")));
    site.push((
        "https://a.test/go/card",
        reply(302, &[("location", "/?utm_source=old&utm_medium=qr")], ""),
    ));
    site.push((
        "https://a.test/go/plain",
        reply(302, &[("location", "/ask")], ""),
    ));
    site.push(("https://a.test/go/new", reply(404, &[], "")));
    let report = audit(&Canned(site), &t);
    assert_eq!(
        messages(&report),
        vec![
            r#"high addison short links: short links that don't forward; printed codes and bio links pointing here fail ["/go/new (404)"]"#,
            r#"medium addison short links: short links that forward somewhere other than the list says; deploy the list ["/go/card → https://a.test/?utm_source=old&utm_medium=qr"]"#,
            r#"medium addison short links: short links whose address has no utm_source and utm_medium, so their visits aren't credited ["/go/plain"]"#,
        ]
    );
}
