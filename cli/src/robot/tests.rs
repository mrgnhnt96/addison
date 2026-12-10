use std::path::Path;

use super::*;
use crate::http::Script;
use crate::site_file;

const ADC: &str = include_str!("../../tests/fixtures/google/adc-impersonated.json");
const OAUTH: &str = include_str!("../../tests/fixtures/google/oauth-token.json");
const BORROWED: &str = include_str!("../../tests/fixtures/google/generate-access-token.json");
const SITES_NONE: &str = include_str!("../../tests/fixtures/search-console/sites-none.json");
const SITES_OWNER: &str = include_str!("../../tests/fixtures/search-console/sites-owner.json");
const TOKEN: &str = include_str!("../../tests/fixtures/site-verification/token.json");
const VERIFIED: &str = include_str!("../../tests/fixtures/site-verification/web-resource.json");
const NOT_FOUND: &str = include_str!("../../tests/fixtures/site-verification/token-not-found.json");
const DISABLED: &str = include_str!("../../tests/fixtures/site-verification/disabled.json");
const ZONES: &str = include_str!("../../tests/fixtures/cloudflare/zones.json");
const TXT_NONE: &str = include_str!("../../tests/fixtures/cloudflare/txt-none.json");
const TXT_CREATED: &str = include_str!("../../tests/fixtures/cloudflare/txt-created.json");

const OAUTH_CALL: &str = "POST https://oauth2.googleapis.com/token";
const BORROW: &str = "POST https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/addison@alleyway-site.iam.gserviceaccount.com:generateAccessToken";
const LIST_SITES: &str = "GET https://www.googleapis.com/webmasters/v3/sites";
const GET_TOKEN: &str = "POST https://www.googleapis.com/siteVerification/v1/token";
const INSERT: &str =
    "POST https://www.googleapis.com/siteVerification/v1/webResource?verificationMethod=DNS_TXT";
const ADD_SITE: &str =
    "PUT https://www.googleapis.com/webmasters/v3/sites/sc-domain%3Athealleyway.info";
const LOOKUP: &str = "GET https://api.cloudflare.com/client/v4/zones?name=thealleyway.info";
const LIST_TXT: &str = "GET https://api.cloudflare.com/client/v4/zones/0f1e2d3c4b5a69788796a5b4c3d2e1f0/dns_records?type=TXT&name=thealleyway.info&per_page=100";
const CREATE_TXT: &str =
    "POST https://api.cloudflare.com/client/v4/zones/0f1e2d3c4b5a69788796a5b4c3d2e1f0/dns_records";

fn alleyway() -> SiteFile {
    let text = "---\naddison: 1\nsite: https://thealleyway.info\nkind: product\n\
        google_cloud_project: alleyway-site\n\
        robot_account: addison@alleyway-site.iam.gserviceaccount.com\n\
        search_console: sc-domain:thealleyway.info\n\
        secrets:\n  google: GOOGLE_ADC\n  cloudflare: CLOUDFLARE_API_TOKEN\n---\n";
    let (file, findings) = site_file::check(text, Path::new("."));
    assert!(
        findings.iter().all(|f| f.level != site_file::Level::Error),
        "{findings:?}"
    );
    file.unwrap()
}

fn secrets(name: &str) -> Option<String> {
    match name {
        "GOOGLE_ADC" => Some(ADC.to_owned()),
        "CLOUDFLARE_API_TOKEN" => Some("cf-test-token".to_owned()),
        _ => None,
    }
}

fn borrowing() -> Vec<(&'static str, u16, &'static str)> {
    vec![(OAUTH_CALL, 200, OAUTH), (BORROW, 200, BORROWED)]
}

#[test]
fn verifies_the_domain_and_adds_the_property() {
    let mut steps = borrowing();
    steps.extend([
        (LIST_SITES, 200, SITES_NONE),
        (GET_TOKEN, 200, TOKEN),
        (LOOKUP, 200, ZONES),
        (LIST_TXT, 200, TXT_NONE),
        (CREATE_TXT, 200, TXT_CREATED),
        (INSERT, 200, VERIFIED),
        (ADD_SITE, 204, ""),
    ]);
    let http = Script::new(steps);
    let out = make_owner(&http, &secrets, &alleyway(), false).unwrap();

    assert!(http.finished());
    assert_eq!(
        http.body(1)["scope"],
        json!([SITE_VERIFICATION, google::WEBMASTERS])
    );
    assert_eq!(
        http.body(3),
        json!({"site": {"type": "INET_DOMAIN", "identifier": "thealleyway.info"}, "verificationMethod": "DNS_TXT"})
    );
    assert_eq!(
        http.body(6)["content"],
        "google-site-verification=robotTestToken0123456789abcdefABCDEF_-xy"
    );
    assert!(out.iter().all(|l| !l.starts_with("next:")), "{out:?}");
    assert_eq!(
        out.last().unwrap(),
        "added sc-domain:thealleyway.info to addison@alleyway-site.iam.gserviceaccount.com's Search Console; keep the TXT record, removing it takes the robot's access away"
    );
}

#[test]
fn an_owner_already_changes_nothing() {
    let mut steps = borrowing();
    steps.push((LIST_SITES, 200, SITES_OWNER));
    let http = Script::new(steps);
    let out = make_owner(&http, &secrets, &alleyway(), false).unwrap();

    assert!(http.finished());
    assert_eq!(
        out,
        vec![
            "addison@alleyway-site.iam.gserviceaccount.com is already an owner of sc-domain:thealleyway.info; nothing to change"
        ]
    );
}

#[test]
fn a_dry_run_adds_no_record_and_verifies_nothing() {
    let mut steps = borrowing();
    steps.extend([
        (LIST_SITES, 200, SITES_NONE),
        (GET_TOKEN, 200, TOKEN),
        (LOOKUP, 200, ZONES),
        (LIST_TXT, 200, TXT_NONE),
    ]);
    let http = Script::new(steps);
    let out = make_owner(&http, &secrets, &alleyway(), true).unwrap();

    assert!(http.finished());
    assert!(
        out.last().unwrap().contains("dry run: nothing changed"),
        "{out:?}"
    );
}

#[test]
fn a_record_google_cant_see_yet_says_to_run_again() {
    let mut steps = borrowing();
    steps.extend([
        (LIST_SITES, 200, SITES_NONE),
        (GET_TOKEN, 200, TOKEN),
        (LOOKUP, 200, ZONES),
        (LIST_TXT, 200, TXT_NONE),
        (CREATE_TXT, 200, TXT_CREATED),
        (INSERT, 400, NOT_FOUND),
    ]);
    let http = Script::new(steps);
    let err = make_owner(&http, &secrets, &alleyway(), false).unwrap_err();
    assert!(err.contains("Run this again"), "{err}");
}

#[test]
fn the_api_turned_off_names_the_project() {
    let mut steps = borrowing();
    steps.extend([(LIST_SITES, 200, SITES_NONE), (GET_TOKEN, 403, DISABLED)]);
    let http = Script::new(steps);
    let err = make_owner(&http, &secrets, &alleyway(), false).unwrap_err();
    assert!(
        err.contains("Site Verification API is off in alleyway-site"),
        "{err}"
    );
}

#[test]
fn a_missing_secret_stops_before_any_call() {
    let http = Script::new(vec![]);
    let only_google = |name: &str| (name == "GOOGLE_ADC").then(|| ADC.to_owned());
    let err = make_owner(&http, &only_google, &alleyway(), false).unwrap_err();
    assert!(
        err.contains("midna secret exec GOOGLE_ADC,CLOUDFLARE_API_TOKEN -- addison robot-owner"),
        "{err}"
    );
    assert!(http.sent.borrow().is_empty());
}
