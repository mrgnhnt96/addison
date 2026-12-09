use std::path::Path;

use super::*;
use crate::http::Script;

const ZONES: &str = include_str!("../../tests/fixtures/cloudflare/zones.json");
const ZONES_EMPTY: &str = include_str!("../../tests/fixtures/cloudflare/zones-empty.json");
const TXT_NONE: &str = include_str!("../../tests/fixtures/cloudflare/txt-none.json");
const TXT_VERIFIED: &str = include_str!("../../tests/fixtures/cloudflare/txt-verified.json");
const TXT_CREATED: &str = include_str!("../../tests/fixtures/cloudflare/txt-created.json");
const TXT_IDENTICAL: &str = include_str!("../../tests/fixtures/cloudflare/txt-identical.json");
const AUTH_ERROR: &str = include_str!("../../tests/fixtures/cloudflare/auth-error.json");

const TOKEN: &str = "abcdefghijklmnopqrstuvwxyz0123456789_-ABCD";

const LOOKUP: &str = "GET https://api.cloudflare.com/client/v4/zones?name=thealleyway.info";
const LIST: &str = "GET https://api.cloudflare.com/client/v4/zones/0f1e2d3c4b5a69788796a5b4c3d2e1f0/dns_records?type=TXT&name=thealleyway.info&per_page=100";
const CREATE: &str =
    "POST https://api.cloudflare.com/client/v4/zones/0f1e2d3c4b5a69788796a5b4c3d2e1f0/dns_records";

fn site(front: &str) -> SiteFile {
    let text =
        format!("---\naddison: 1\nsite: https://thealleyway.info\nkind: product\n{front}---\n");
    let (file, findings) = site_file::check(&text, Path::new("."));
    assert!(findings.is_empty(), "{findings:?}");
    file.unwrap()
}

fn alleyway() -> SiteFile {
    site(
        "search_console: sc-domain:thealleyway.info\nsecrets:\n  cloudflare: CLOUDFLARE_API_TOKEN\n",
    )
}

fn with_token(name: &str) -> Option<String> {
    (name == "CLOUDFLARE_API_TOKEN").then(|| "cf-test-token".to_owned())
}

#[test]
fn adds_the_record_when_it_is_missing() {
    let http = Script::new(vec![
        (LOOKUP, 200, ZONES),
        (LIST, 200, TXT_NONE),
        (CREATE, 200, TXT_CREATED),
    ]);
    let out = add_record(&http, &with_token, &alleyway(), TOKEN, false).unwrap();

    assert!(http.finished());
    assert_eq!(
        out[1],
        "added the Google site-verification TXT record on thealleyway.info (record 9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d)"
    );
    let body = http.body(2);
    assert_eq!(body["type"], "TXT");
    assert_eq!(body["name"], "thealleyway.info");
    assert_eq!(body["content"], format!("google-site-verification={TOKEN}"));
    assert_eq!(body["ttl"], 1);
    for request in http.sent.borrow().iter() {
        assert!(
            request
                .headers
                .contains(&("authorization", "Bearer cf-test-token".into()))
        );
    }
}

#[test]
fn leaves_a_record_that_is_already_there() {
    let http = Script::new(vec![(LOOKUP, 200, ZONES), (LIST, 200, TXT_VERIFIED)]);
    let token = format!("google-site-verification={TOKEN}");
    let out = add_record(&http, &with_token, &alleyway(), &token, false).unwrap();

    assert!(http.finished(), "no record is added");
    assert_eq!(
        out.last().unwrap(),
        "the Google site-verification record is already on thealleyway.info; nothing to change"
    );
}

#[test]
fn a_dry_run_changes_nothing() {
    let http = Script::new(vec![(LOOKUP, 200, ZONES), (LIST, 200, TXT_NONE)]);
    let out = add_record(&http, &with_token, &alleyway(), TOKEN, true).unwrap();

    assert!(http.finished());
    assert!(out.last().unwrap().starts_with("would add"), "{out:?}");
}

#[test]
fn an_identical_record_added_meanwhile_counts_as_there() {
    let http = Script::new(vec![
        (LOOKUP, 200, ZONES),
        (LIST, 200, TXT_NONE),
        (CREATE, 400, TXT_IDENTICAL),
    ]);
    let out = add_record(&http, &with_token, &alleyway(), TOKEN, false).unwrap();
    assert!(out[1].contains("already on thealleyway.info"), "{out:?}");
}

#[test]
fn a_refused_token_says_what_it_needs() {
    let http = Script::new(vec![(LOOKUP, 403, AUTH_ERROR)]);
    let err = add_record(&http, &with_token, &alleyway(), TOKEN, false).unwrap_err();
    assert!(err.starts_with("Cloudflare refused the token"), "{err}");
    assert!(err.contains("DNS Edit"), "{err}");
}

#[test]
fn looks_up_the_parent_zone_for_a_subdomain() {
    let file = site("secrets:\n  cloudflare: CLOUDFLARE_API_TOKEN\n");
    let file = SiteFile {
        site: "https://www.thealleyway.info".into(),
        ..file
    };
    let list = "GET https://api.cloudflare.com/client/v4/zones/0f1e2d3c4b5a69788796a5b4c3d2e1f0/dns_records?type=TXT&name=www.thealleyway.info&per_page=100";
    let http = Script::new(vec![
        (
            "GET https://api.cloudflare.com/client/v4/zones?name=www.thealleyway.info",
            200,
            ZONES_EMPTY,
        ),
        (LOOKUP, 200, ZONES),
        (list, 200, TXT_NONE),
    ]);
    let out = add_record(&http, &with_token, &file, TOKEN, true).unwrap();
    assert_eq!(out[0], "found the Cloudflare zone thealleyway.info");
    assert!(http.finished());
}

#[test]
fn no_zone_is_an_error() {
    let http = Script::new(vec![(LOOKUP, 200, ZONES_EMPTY)]);
    let err = add_record(&http, &with_token, &alleyway(), TOKEN, false).unwrap_err();
    assert!(
        err.contains("can't see a zone for thealleyway.info"),
        "{err}"
    );
}

#[test]
fn without_the_secret_it_says_how_to_run_it() {
    let http = Script::new(vec![]);
    let err = add_record(&http, &|_| None, &alleyway(), TOKEN, false).unwrap_err();
    assert!(
        err.contains("midna secret exec CLOUDFLARE_API_TOKEN -- addison dns"),
        "{err}"
    );
}

#[test]
fn the_token_must_be_named_in_the_site_file() {
    let http = Script::new(vec![]);
    let file = site("");
    let err = add_record(&http, &with_token, &file, TOKEN, false).unwrap_err();
    assert!(err.contains("names no Cloudflare token"), "{err}");
}

#[test]
fn verification_values() {
    let full = format!("google-site-verification={TOKEN}");
    assert_eq!(verification_value(TOKEN).unwrap(), full);
    assert_eq!(verification_value(&full).unwrap(), full);
    assert_eq!(verification_value(&format!("\"{full}\"")).unwrap(), full);
    assert!(verification_value("google-site-verification=").is_err());
    assert!(verification_value("short").is_err());
    assert!(verification_value("has spaces in it which is not a token").is_err());
}

#[test]
fn record_name_prefers_the_domain_property() {
    assert_eq!(record_name(&alleyway()).unwrap(), "thealleyway.info");
    let prefix = site("search_console: https://thealleyway.info/\n");
    assert_eq!(record_name(&prefix).unwrap(), "thealleyway.info");
}

#[test]
fn zone_candidates_stop_before_the_top_level() {
    assert_eq!(
        zone_candidates("www.thealleyway.info"),
        ["www.thealleyway.info", "thealleyway.info"]
    );
    assert_eq!(zone_candidates("thealleyway.info"), ["thealleyway.info"]);
}
