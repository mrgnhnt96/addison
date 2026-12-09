use super::*;
use crate::http::Script;

const SITEMAP: &str = include_str!("../../tests/fixtures/site/sitemap.xml");
const SITEMAP_INDEX: &str = include_str!("../../tests/fixtures/site/sitemap-index.xml");
const SITEMAP_EMPTY: &str = include_str!("../../tests/fixtures/site/sitemap-empty.xml");
const KEY_FILE: &str = include_str!("../../tests/fixtures/site/indexnow-key.txt");
const INDEXNOW_FORBIDDEN: &str = include_str!("../../tests/fixtures/indexnow/forbidden.json");
const ADC: &str = include_str!("../../tests/fixtures/google/adc-impersonated.json");
const TOKEN: &str = include_str!("../../tests/fixtures/google/oauth-token.json");
const BORROWED: &str = include_str!("../../tests/fixtures/google/generate-access-token.json");
const SUBMIT_DENIED: &str = include_str!("../../tests/fixtures/google/sitemap-submit-denied.json");

const KEY: &str = "0123abcd-test-indexnow-key-4567";
const GET_SITEMAP: &str = "GET https://thealleyway.info/sitemap.xml";
const GET_KEY: &str = "GET https://thealleyway.info/0123abcd-test-indexnow-key-4567.txt";
const POST_INDEXNOW: &str = "POST https://api.indexnow.org/indexnow";
const OAUTH: &str = "POST https://oauth2.googleapis.com/token";
const IMPERSONATE: &str = "POST https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/addison@alleyway-site.iam.gserviceaccount.com:generateAccessToken";
const SUBMIT: &str = "PUT https://www.googleapis.com/webmasters/v3/sites/sc-domain%3Athealleyway.info/sitemaps/https%3A%2F%2Fthealleyway.info%2Fsitemap.xml";

fn site(front: &str) -> SiteFile {
    let text =
        format!("---\naddison: 1\nsite: https://thealleyway.info\nkind: product\n{front}---\n");
    let (file, findings) = site_file::check(&text, Path::new("."));
    let errors: Vec<_> = findings
        .iter()
        .filter(|f| f.level == site_file::Level::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    file.unwrap()
}

fn both() -> SiteFile {
    site(
        "search_console: sc-domain:thealleyway.info\nrobot_account: addison@alleyway-site.iam.gserviceaccount.com\nsecrets:\n  google: GOOGLE_ADC\n  indexnow: INDEXNOW_KEY\n",
    )
}

fn indexnow_only() -> SiteFile {
    site("secrets:\n  indexnow: INDEXNOW_KEY\n")
}

fn args() -> Args {
    Args {
        dir: PathBuf::from("."),
        urls: vec![],
        all: false,
        skip_google: false,
        skip_indexnow: false,
        dry_run: false,
    }
}

fn env(name: &str) -> Option<String> {
    match name {
        "INDEXNOW_KEY" => Some(KEY.into()),
        "GOOGLE_ADC" => Some(ADC.into()),
        _ => None,
    }
}

fn no_env(_: &str) -> Option<String> {
    None
}

/// A website repo with the state file's folder.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("docs/marketing")).unwrap();
    dir
}

fn state_of(dir: &Path) -> State {
    serde_json::from_str(&std::fs::read_to_string(dir.join(STATE)).unwrap()).unwrap()
}

#[test]
fn first_run_submits_the_sitemap_and_sends_every_address() {
    let dir = repo();
    let http = Script::new(vec![
        (OAUTH, 200, TOKEN),
        (IMPERSONATE, 200, BORROWED),
        (SUBMIT, 200, ""),
        (GET_SITEMAP, 200, SITEMAP),
        (GET_KEY, 200, KEY_FILE),
        (POST_INDEXNOW, 200, ""),
    ]);
    let out = ping(&http, &env, &both(), dir.path(), &args());
    assert!(!out.failed, "{:#?}", out.lines);
    http.finished();

    let sent = http.sent.borrow();
    assert_eq!(
        sent[2].body.as_deref(),
        Some(""),
        "the PUT has an empty body"
    );
    assert!(
        sent[2]
            .headers
            .contains(&("authorization", "Bearer ya29.robot-test-token".into()))
    );
    drop(sent);

    let notice = http.body(5);
    assert_eq!(notice["host"], "thealleyway.info");
    assert_eq!(notice["key"], KEY);
    assert_eq!(
        notice["keyLocation"],
        "https://thealleyway.info/0123abcd-test-indexnow-key-4567.txt"
    );
    assert_eq!(notice["urlList"].as_array().unwrap().len(), 4);

    let state = state_of(dir.path());
    assert_eq!(state.sent["https://thealleyway.info/privacy"], "2026-12-08");
    assert!(
        out.lines
            .iter()
            .any(|l| l.starts_with("Search Console: submitted"))
    );
    assert!(out.lines.iter().any(|l| l.contains("sent 4 address(es)")));
}

#[test]
fn a_second_run_sends_only_what_changed_and_what_is_gone() {
    let dir = repo();
    let before = r#"{"sent": {
        "https://thealleyway.info/": "2026-12-03",
        "https://thealleyway.info/privacy": "2026-12-01",
        "https://thealleyway.info/terms": "2026-12-03",
        "https://thealleyway.info/old": "2026-11-01"
    }}"#;
    std::fs::write(dir.path().join(STATE), before).unwrap();
    let http = Script::new(vec![
        (GET_SITEMAP, 200, SITEMAP),
        (GET_KEY, 200, KEY_FILE),
        (POST_INDEXNOW, 202, ""),
    ]);
    let out = ping(&http, &env, &indexnow_only(), dir.path(), &args());
    assert!(!out.failed, "{:#?}", out.lines);

    let urls = http.body(2)["urlList"].clone();
    assert_eq!(
        urls,
        json!([
            "https://thealleyway.info/privacy",
            "https://thealleyway.info/ask",
            "https://thealleyway.info/old",
        ])
    );
    let state = state_of(dir.path());
    assert_eq!(state.sent.len(), 4);
    assert!(!state.sent.contains_key("https://thealleyway.info/old"));
    assert_eq!(state.sent["https://thealleyway.info/privacy"], "2026-12-08");
    assert!(
        out.lines
            .iter()
            .any(|l| l.contains("still checking the key"))
    );
    assert!(out.lines.iter().any(|l| l.contains("(gone)")));
}

#[test]
fn nothing_changed_sends_nothing() {
    let dir = repo();
    let http = Script::new(vec![(GET_SITEMAP, 200, SITEMAP)]);
    let mut state = State::default();
    let Sitemap::Urls(entries) = parse_sitemap(SITEMAP) else {
        panic!()
    };
    record(&mut state, &entries, &changes(&entries, &State::default()));
    write_state(&dir.path().join(STATE), &state).unwrap();

    let out = ping(&http, &env, &indexnow_only(), dir.path(), &args());
    assert!(!out.failed, "{:#?}", out.lines);
    http.finished();
    assert!(out.lines.iter().any(|l| l.contains("nothing new")));
}

#[test]
fn a_dry_run_sends_nothing_writes_nothing_and_needs_no_secrets() {
    let dir = repo();
    let http = Script::new(vec![(GET_SITEMAP, 200, SITEMAP)]);
    let dry = Args {
        dry_run: true,
        ..args()
    };
    let out = ping(&http, &no_env, &both(), dir.path(), &dry);
    assert!(!out.failed, "{:#?}", out.lines);
    http.finished();
    assert!(!dir.path().join(STATE).exists());
    assert!(out.lines.iter().any(|l| l.contains("would submit")));
    assert!(out.lines.iter().any(|l| l.contains("would send 4")));
}

#[test]
fn a_refused_notice_keeps_the_state_as_it_was() {
    let dir = repo();
    let http = Script::new(vec![
        (GET_SITEMAP, 200, SITEMAP),
        (GET_KEY, 200, KEY_FILE),
        (POST_INDEXNOW, 403, INDEXNOW_FORBIDDEN),
    ]);
    let out = ping(&http, &env, &indexnow_only(), dir.path(), &args());
    assert!(out.failed);
    assert!(!dir.path().join(STATE).exists());
    assert!(
        out.lines
            .iter()
            .any(|l| l.contains("key isn't valid for this site (403)")),
        "{:#?}",
        out.lines
    );
}

#[test]
fn a_missing_key_file_stops_before_the_notice() {
    let dir = repo();
    let http = Script::new(vec![(GET_SITEMAP, 200, SITEMAP), (GET_KEY, 404, "")]);
    let out = ping(&http, &env, &indexnow_only(), dir.path(), &args());
    assert!(out.failed);
    http.finished();
    assert!(out.lines.iter().any(|l| l.contains("answers 404")));
}

#[test]
fn a_key_file_with_another_key_stops_before_the_notice() {
    let dir = repo();
    let http = Script::new(vec![
        (GET_SITEMAP, 200, SITEMAP),
        (GET_KEY, 200, "someotherkey123"),
    ]);
    let out = ping(&http, &env, &indexnow_only(), dir.path(), &args());
    assert!(out.failed);
    assert!(
        out.lines
            .iter()
            .any(|l| l.contains("doesn't hold the same key"))
    );
}

#[test]
fn an_empty_sitemap_is_refused() {
    let dir = repo();
    let http = Script::new(vec![(GET_SITEMAP, 200, SITEMAP_EMPTY)]);
    let out = ping(&http, &env, &indexnow_only(), dir.path(), &args());
    assert!(out.failed);
    assert!(out.lines.iter().any(|l| l.contains("lists no addresses")));
}

#[test]
fn a_sitemap_index_is_followed_one_level() {
    let dir = repo();
    let http = Script::new(vec![
        (GET_SITEMAP, 200, SITEMAP_INDEX),
        (
            "GET https://thealleyway.info/sitemap-pages.xml",
            200,
            SITEMAP,
        ),
    ]);
    let dry = Args {
        dry_run: true,
        ..args()
    };
    let out = ping(&http, &no_env, &indexnow_only(), dir.path(), &dry);
    assert!(!out.failed, "{:#?}", out.lines);
    http.finished();
    assert!(out.lines.iter().any(|l| l.contains("would send 4")));
}

#[test]
fn asked_addresses_must_be_on_the_site() {
    let dir = repo();
    let http = Script::new(vec![(GET_SITEMAP, 200, SITEMAP)]);
    let asked = Args {
        urls: vec!["https://example.com/".into()],
        ..args()
    };
    let out = ping(&http, &env, &indexnow_only(), dir.path(), &asked);
    assert!(out.failed);
    assert!(out.lines.iter().any(|l| l.contains("isn't on")));
}

#[test]
fn search_console_403_says_to_add_the_robot_as_a_full_user() {
    let dir = repo();
    let http = Script::new(vec![
        (OAUTH, 200, TOKEN),
        (IMPERSONATE, 200, BORROWED),
        (SUBMIT, 403, SUBMIT_DENIED),
    ]);
    let google_only = Args {
        skip_indexnow: true,
        ..args()
    };
    let out = ping(&http, &env, &both(), dir.path(), &google_only);
    assert!(out.failed);
    assert!(
        out.lines.iter().any(|l| l.contains("as a Full user")),
        "{:#?}",
        out.lines
    );
}

#[test]
fn without_a_google_login_search_console_is_skipped_not_failed() {
    let dir = repo();
    let http = Script::new(vec![]);
    let google_only = Args {
        skip_indexnow: true,
        ..args()
    };
    let out = ping(&http, &env, &indexnow_only(), dir.path(), &google_only);
    assert!(!out.failed);
    assert!(
        out.lines
            .iter()
            .any(|l| l.starts_with("Search Console: skipped"))
    );
}

#[test]
fn a_missing_secret_names_every_secret_the_run_needs() {
    let dir = repo();
    let http = Script::new(vec![]);
    let out = ping(&http, &no_env, &both(), dir.path(), &args());
    assert!(out.failed);
    http.finished();
    assert!(
        out.lines
            .iter()
            .any(|l| l.contains("midna secret exec GOOGLE_ADC,INDEXNOW_KEY -- addison ping")),
        "{:#?}",
        out.lines
    );
}

#[test]
fn parses_a_sitemap() {
    let Sitemap::Urls(entries) = parse_sitemap(SITEMAP) else {
        panic!("not a urlset")
    };
    assert_eq!(entries.len(), 4);
    assert_eq!(
        entries[1],
        Entry {
            url: "https://thealleyway.info/privacy".into(),
            lastmod: Some("2026-12-08".into()),
        }
    );
    let escaped = "<urlset><url><loc>https://a.example/?x=1&amp;y=2</loc></url></urlset>";
    let Sitemap::Urls(entries) = parse_sitemap(escaped) else {
        panic!()
    };
    assert_eq!(entries[0].url, "https://a.example/?x=1&y=2");
    assert_eq!(entries[0].lastmod, None);
}

#[test]
fn keys_are_checked() {
    assert!(check_key(KEY).is_ok());
    assert!(check_key("short").is_err());
    assert!(check_key("has spaces in it").is_err());
}
