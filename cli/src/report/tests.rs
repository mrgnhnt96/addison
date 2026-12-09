use std::path::Path;

use super::*;
use crate::http::Script;

const ADC: &str = include_str!("../../tests/fixtures/google/adc-impersonated.json");
const TOKEN: &str = include_str!("../../tests/fixtures/google/oauth-token.json");
const BORROWED: &str = include_str!("../../tests/fixtures/google/generate-access-token.json");
const INVALID_GRANT: &str = include_str!("../../tests/fixtures/google/oauth-invalid-grant.json");
const SC_DENIED: &str = include_str!("../../tests/fixtures/google/sitemap-submit-denied.json");

const GROUPS: &str = include_str!("../../tests/fixtures/analytics/channel-groups.json");
const GROUPS_DEFAULT: &str =
    include_str!("../../tests/fixtures/analytics/channel-groups-default.json");
const VISITS: &str = include_str!("../../tests/fixtures/analytics/visits.json");
const KEY_EVENTS: &str = include_str!("../../tests/fixtures/analytics/key-events.json");
const KEY_EVENTS_NONE: &str = include_str!("../../tests/fixtures/analytics/key-events-none.json");
const GA_DENIED: &str = include_str!("../../tests/fixtures/analytics/denied.json");
const GA_DISABLED: &str = include_str!("../../tests/fixtures/analytics/disabled.json");

const TOTALS_THIS: &str = include_str!("../../tests/fixtures/search-console/totals-this-week.json");
const TOTALS_LAST: &str = include_str!("../../tests/fixtures/search-console/totals-last-week.json");
const QUERIES_THIS: &str =
    include_str!("../../tests/fixtures/search-console/queries-this-week.json");
const QUERIES_LAST: &str =
    include_str!("../../tests/fixtures/search-console/queries-last-week.json");
const PAGES_THIS: &str =
    include_str!("../../tests/fixtures/search-console/query-pages-this-week.json");
const SC_EMPTY: &str = include_str!("../../tests/fixtures/search-console/empty.json");

const OAUTH: &str = "POST https://oauth2.googleapis.com/token";
const IMPERSONATE: &str = "POST https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/addison@alleyway-site.iam.gserviceaccount.com:generateAccessToken";
const LIST_GROUPS: &str = "GET https://analyticsadmin.googleapis.com/v1alpha/properties/412345678/channelGroups?pageSize=200";
const RUN_REPORT: &str =
    "POST https://analyticsdata.googleapis.com/v1beta/properties/412345678:runReport";
const SC_QUERY: &str = "POST https://www.googleapis.com/webmasters/v3/sites/sc-domain%3Athealleyway.info/searchAnalytics/query";

fn site(front: &str) -> SiteFile {
    let text = format!(
        "---\naddison: 1\nsite: https://thealleyway.info\nkind: local-service\narea: Phoenix\n{front}---\n"
    );
    let (file, findings) = site_file::check(&text, Path::new("."));
    let errors: Vec<_> = findings
        .iter()
        .filter(|f| f.level == site_file::Level::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    file.unwrap()
}

const ROBOT: &str = "robot_account: addison@alleyway-site.iam.gserviceaccount.com\n";
const ANALYTICS: &str = "analytics:\n  property: 412345678\n  measurement_id: G-AB12CD34EF\n  conversions: [generate_lead]\n";
const SEARCH_CONSOLE: &str = "search_console: sc-domain:thealleyway.info\n";
const GOOGLE: &str = "secrets:\n  google: GOOGLE_ADC\n";

fn full() -> SiteFile {
    site(&format!("{ROBOT}{ANALYTICS}{SEARCH_CONSOLE}{GOOGLE}"))
}

fn env(name: &str) -> Option<String> {
    (name == "GOOGLE_ADC").then(|| ADC.into())
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn end() -> Day {
    Day::parse("2026-12-06").unwrap()
}

/// The login's two calls, then `rest`.
fn calls<'a>(rest: Vec<(&'a str, u16, &'a str)>) -> Vec<(&'a str, u16, &'a str)> {
    let mut steps = vec![(OAUTH, 200, TOKEN), (IMPERSONATE, 200, BORROWED)];
    steps.extend(rest);
    steps
}

fn search_console_calls() -> Vec<(&'static str, u16, &'static str)> {
    vec![
        (SC_QUERY, 200, TOTALS_THIS),
        (SC_QUERY, 200, TOTALS_LAST),
        (SC_QUERY, 200, QUERIES_THIS),
        (SC_QUERY, 200, QUERIES_LAST),
        (SC_QUERY, 200, PAGES_THIS),
    ]
}

fn ok<T: std::fmt::Debug>(section: &Section<T>) -> &T {
    match section {
        Section::Ok(numbers) => numbers,
        other => panic!("expected numbers, got {other:?}"),
    }
}

fn why<T: std::fmt::Debug>(section: &Section<T>) -> (&'static str, &str) {
    match section {
        Section::Skipped { why } => ("skipped", why),
        Section::Failed { why } => ("failed", why),
        other => panic!("expected no numbers, got {other:?}"),
    }
}

fn pair(this_week: u64, last_week: u64) -> Pair<u64> {
    Pair {
        this_week,
        last_week,
    }
}

#[test]
fn reads_both_weeks_of_visits_key_events_and_searches() {
    let mut steps = calls(vec![
        (LIST_GROUPS, 200, GROUPS),
        (RUN_REPORT, 200, VISITS),
        (RUN_REPORT, 200, KEY_EVENTS),
    ]);
    steps.extend(search_console_calls());
    let http = Script::new(steps);

    let report = report(&http, &env, &full(), end()).unwrap();
    assert!(http.finished());
    assert!(!report.failed());
    assert_eq!(report.this_week.start.to_string(), "2026-11-30");
    assert_eq!(report.this_week.end.to_string(), "2026-12-06");
    assert_eq!(report.last_week.start.to_string(), "2026-11-23");
    assert_eq!(report.last_week.end.to_string(), "2026-11-29");

    let a = ok(&report.analytics);
    assert_eq!(a.channel_group, CHANNEL_GROUP);
    assert!(a.notes.is_empty(), "{:?}", a.notes);
    assert_eq!(a.visits, pair(32, 19));
    let channels: Vec<(&str, Pair<u64>)> = a
        .by_channel
        .iter()
        .map(|c| (c.channel.as_str(), c.count))
        .collect();
    assert_eq!(
        channels,
        [
            ("Organic Search", pair(12, 5)),
            ("Direct", pair(9, 7)),
            ("Organic Social", pair(6, 6)),
            ("Printed codes", pair(3, 1)),
            ("AI assistants", pair(2, 0)),
        ]
    );
    let first = &a.by_source[0];
    assert_eq!(
        (first.source.as_str(), first.medium.as_str()),
        ("google", "organic")
    );
    let card = a
        .by_source
        .iter()
        .find(|s| s.source == "business-card")
        .unwrap();
    assert_eq!(card.count, pair(0, 1));

    assert_eq!(a.key_events.len(), 1);
    let leads = &a.key_events[0];
    assert_eq!(leads.event, "generate_lead");
    assert_eq!(leads.count, pair(2, 1));
    let sources: Vec<&str> = leads.by_source.iter().map(|s| s.source.as_str()).collect();
    assert_eq!(sources, ["google", "instagram", "(direct)"]);

    let s = ok(&report.search_console);
    assert_eq!(s.clicks, pair(12, 5));
    assert_eq!(s.impressions, pair(340, 180));
    assert_eq!(s.position.this_week, Some(9.4));
    assert_eq!(s.position.last_week, Some(14.2));
    let queries: Vec<&str> = s.searches.iter().map(|q| q.query.as_str()).collect();
    assert_eq!(
        queries,
        [
            "photo booth rental phoenix",
            "wedding photo booth phoenix",
            "photo booth rental mesa az",
            "the alleyway photo booth",
            "photo booth for a birthday",
        ]
    );
    let phoenix = &s.searches[0];
    assert_eq!(phoenix.clicks, pair(3, 1));
    assert_eq!(phoenix.impressions, pair(120, 70));
    assert_eq!(phoenix.position.this_week, Some(11.3));
    assert_eq!(phoenix.position.last_week, Some(16.1));
    assert_eq!(phoenix.page.as_deref(), Some("https://thealleyway.info/"));
    assert!(!phoenix.own_page);

    let gone = s.searches.last().unwrap();
    assert_eq!(gone.impressions, pair(0, 8));
    assert_eq!(gone.position.this_week, None);
    assert_eq!(gone.page, None);

    // The wedding search also showed /ask, and the brand search names the site.
    assert_eq!(
        s.without_own_page,
        ["photo booth rental phoenix", "photo booth rental mesa az"]
    );
}

#[test]
fn asks_for_read_only_scopes_and_the_weeks_by_name() {
    let mut steps = calls(vec![
        (LIST_GROUPS, 200, GROUPS),
        (RUN_REPORT, 200, VISITS),
        (RUN_REPORT, 200, KEY_EVENTS),
    ]);
    steps.extend(search_console_calls());
    let http = Script::new(steps);
    report(&http, &env, &full(), end()).unwrap();

    assert_eq!(
        http.body(1)["scope"],
        json!([google::ANALYTICS_READONLY, google::WEBMASTERS_READONLY])
    );

    let visits = http.body(3);
    assert_eq!(
        visits["dateRanges"],
        json!([
            { "startDate": "2026-11-30", "endDate": "2026-12-06", "name": "this_week" },
            { "startDate": "2026-11-23", "endDate": "2026-11-29", "name": "last_week" },
        ])
    );
    assert_eq!(
        visits["dimensions"],
        json!([
            { "name": "sessionSource" },
            { "name": "sessionMedium" },
            { "name": "sessionCustomChannelGroup:9182736" },
        ])
    );
    assert_eq!(visits["metrics"], json!([{ "name": "sessions" }]));

    let leads = http.body(4);
    assert_eq!(leads["dimensions"][0], json!({ "name": "eventName" }));
    assert_eq!(
        leads["dimensionFilter"]["filter"]["inListFilter"]["values"],
        json!(["generate_lead"])
    );

    assert_eq!(
        http.body(5),
        json!({ "startDate": "2026-11-30", "endDate": "2026-12-06", "dimensions": [], "rowLimit": 1000 })
    );
    assert_eq!(http.body(6)["startDate"], "2026-11-23");
    assert_eq!(http.body(7)["dimensions"], json!(["query"]));
    assert_eq!(http.body(9)["dimensions"], json!(["query", "page"]));

    let sent = http.sent.borrow();
    assert!(sent[2..].iter().all(|r| {
        r.headers
            .contains(&("authorization", "Bearer ya29.robot-test-token".into()))
    }));
}

#[test]
fn without_the_channel_group_uses_the_default_channels_and_says_so() {
    let http = Script::new(calls(vec![
        (LIST_GROUPS, 200, GROUPS_DEFAULT),
        (RUN_REPORT, 200, VISITS),
        (RUN_REPORT, 200, KEY_EVENTS_NONE),
    ]));
    let file = site(&format!("{ROBOT}{ANALYTICS}{GOOGLE}"));
    let report = report(&http, &env, &file, end()).unwrap();
    assert!(http.finished());

    let a = ok(&report.analytics);
    assert_eq!(a.channel_group, "Default channel group");
    assert!(a.notes[0].contains("no channel group named Addison sources"));
    assert_eq!(
        http.body(3)["dimensions"][2],
        json!({ "name": "sessionDefaultChannelGroup" })
    );
    // A key event that never happened is still listed, at zero.
    assert_eq!(a.key_events[0].count, pair(0, 0));
    assert!(a.key_events[0].by_source.is_empty());

    assert_eq!(
        why(&report.search_console),
        ("skipped", "no Search Console property in the site file yet")
    );
}

#[test]
fn a_robot_without_access_fails_analytics_but_still_reads_searches() {
    let mut steps = calls(vec![
        (LIST_GROUPS, 403, GA_DENIED),
        (RUN_REPORT, 403, GA_DENIED),
    ]);
    steps.extend(search_console_calls());
    let http = Script::new(steps);
    let report = report(&http, &env, &full(), end()).unwrap();
    assert!(http.finished());
    assert!(report.failed());

    let (status, why) = why(&report.analytics);
    assert_eq!(status, "failed");
    assert!(
        why.contains(
            "addison@alleyway-site.iam.gserviceaccount.com can't read analytics property 412345678"
        ),
        "{why}"
    );
    assert!(why.contains("Viewer"), "{why}");
    ok(&report.search_console);
}

#[test]
fn an_api_that_is_off_says_to_turn_it_on() {
    let http = Script::new(calls(vec![
        (LIST_GROUPS, 200, GROUPS),
        (RUN_REPORT, 403, GA_DISABLED),
    ]));
    let file = site(&format!("{ROBOT}{ANALYTICS}{GOOGLE}"));
    let report = report(&http, &env, &file, end()).unwrap();
    let (status, why) = why(&report.analytics);
    assert_eq!(status, "failed");
    assert!(why.contains("Analytics Data API is off"), "{why}");
}

#[test]
fn search_console_without_the_robot_says_to_add_it() {
    let http = Script::new(calls(vec![(SC_QUERY, 403, SC_DENIED)]));
    let file = site(&format!("{ROBOT}{SEARCH_CONSOLE}{GOOGLE}"));
    let report = report(&http, &env, &file, end()).unwrap();
    assert!(http.finished());
    let (status, why) = why(&report.search_console);
    assert_eq!(status, "failed");
    assert!(
        why.contains("can't read sc-domain:thealleyway.info"),
        "{why}"
    );
    assert!(why.contains("Users and permissions"), "{why}");
}

#[test]
fn a_site_with_no_searches_yet_reports_zeros() {
    let http = Script::new(calls(vec![
        (SC_QUERY, 200, SC_EMPTY),
        (SC_QUERY, 200, SC_EMPTY),
        (SC_QUERY, 200, SC_EMPTY),
        (SC_QUERY, 200, SC_EMPTY),
        (SC_QUERY, 200, SC_EMPTY),
    ]));
    let file = site(&format!("{SEARCH_CONSOLE}{GOOGLE}"));
    let report = report(&http, &env, &file, end()).unwrap();
    let s = ok(&report.search_console);
    assert_eq!(s.impressions, pair(0, 0));
    assert_eq!(s.position.this_week, None);
    assert!(s.searches.is_empty() && s.without_own_page.is_empty());
}

#[test]
fn an_expired_login_fails_both_parts() {
    let http = Script::new(vec![(OAUTH, 400, INVALID_GRANT)]);
    let report = report(&http, &env, &full(), end()).unwrap();
    assert!(http.finished());
    for (status, why) in [why(&report.analytics), why(&report.search_console)] {
        assert_eq!(status, "failed");
        assert!(why.contains("expired or was revoked"), "{why}");
    }
}

#[test]
fn a_missing_login_stops_before_anything_is_sent() {
    let http = Script::new(vec![]);
    let err = report(&http, &no_env, &full(), end()).unwrap_err();
    assert!(
        err.contains("midna secret exec GOOGLE_ADC -- addison report --dir ."),
        "{err}"
    );
}

#[test]
fn a_site_file_with_no_google_login_skips_both_without_a_call() {
    let http = Script::new(vec![]);
    let file = site(&format!("{ANALYTICS}{SEARCH_CONSOLE}"));
    let report = report(&http, &no_env, &file, end()).unwrap();
    assert!(!report.failed());
    for section in [why(&report.analytics), why(&report.search_console)] {
        assert_eq!(
            section,
            (
                "skipped",
                "the site file names no Google login (secrets.google)"
            )
        );
    }
}

#[test]
fn nothing_set_up_needs_no_login() {
    let http = Script::new(vec![]);
    let file = site(
        "analytics:\n  property: TODO\n  measurement_id: TODO\n  conversions: [generate_lead]\nsearch_console: TODO\nsecrets:\n  google: GOOGLE_ADC\n",
    );
    let report = report(&http, &no_env, &file, end()).unwrap();
    assert_eq!(
        why(&report.analytics),
        ("skipped", "no analytics property in the site file yet")
    );
}

#[test]
fn the_json_tags_each_part_with_its_status() {
    let http = Script::new(vec![]);
    let file = site(SEARCH_CONSOLE);
    let report = report(&http, &no_env, &file, end()).unwrap();
    let value = serde_json::to_value(&report).unwrap();
    assert_eq!(
        value["this_week"],
        json!({ "start": "2026-11-30", "end": "2026-12-06" })
    );
    assert_eq!(value["analytics"]["status"], "skipped");
    assert_eq!(value["search_console"]["status"], "skipped");
}

#[test]
fn days_count_across_months_years_and_leap_days() {
    let day = Day::parse("2024-03-01").unwrap();
    assert_eq!(day.plus(-1).to_string(), "2024-02-29");
    assert_eq!(
        Day::parse("2027-01-02").unwrap().plus(-6).to_string(),
        "2026-12-27"
    );
    assert_eq!(Day::parse("1970-01-01").unwrap(), Day(0));
    for bad in ["2026-02-30", "2026-13-01", "12/06/2026", "2026-12", ""] {
        assert!(Day::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_search_names_the_site_without_its_spaces() {
    let brand = brand("www.thealleyway.info");
    assert_eq!(brand, "thealleyway");
    assert!(names_site("The Alleyway photo booth", &brand));
    assert!(names_site("thealleyway.info", &brand));
    assert!(!names_site("alley photo booth", &brand));
    assert!(is_home("https://thealleyway.info/"));
    assert!(is_home("https://thealleyway.info/?utm_source=x"));
    assert!(!is_home("https://thealleyway.info/ask"));
}
