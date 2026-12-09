use std::path::Path;

use super::*;
use crate::init::template;

fn findings(text: &str) -> Vec<Finding> {
    check(text, Path::new("/nonexistent")).1
}

fn errors(text: &str) -> Vec<Finding> {
    findings(text)
        .into_iter()
        .filter(|f| f.level == Level::Error)
        .collect()
}

fn errors_at(text: &str, at: &str) -> Vec<String> {
    errors(text)
        .into_iter()
        .filter(|f| f.at == at)
        .map(|f| f.message)
        .collect()
}

/// A complete local-service file with every field filled in.
const FULL: &str = "---
addison: 1
site: https://thealleyway.info
kind: local-service
area: Phoenix metro, AZ
google_cloud_project: alleyway-site
robot_account: addison@alleyway-site.iam.gserviceaccount.com
analytics:
  property: 412345678
  measurement_id: G-AB12CD34EF
  conversions: [generate_lead]
search_console: sc-domain:thealleyway.info
bing:
  imported: true
listing:
  profile: \"1234567890\"
  api_access: true
secrets:
  google: GOOGLE_ADC
  cloudflare: CLOUDFLARE_API_TOKEN
waiting_on_owner:
  - Business Profile verified
---

# Notes
";

#[test]
fn full_file_has_no_findings() {
    let (file, findings) = check(FULL, Path::new("/nonexistent"));
    assert_eq!(findings, vec![]);
    let file = file.unwrap();
    assert_eq!(file.kind, Kind::LocalService);
    assert_eq!(file.analytics.unwrap().property, "412345678");
    assert_eq!(
        file.secrets.named(),
        vec![
            ("google", "GOOGLE_ADC"),
            ("cloudflare", "CLOUDFLARE_API_TOKEN")
        ]
    );
}

#[test]
fn local_service_template_is_valid_and_lists_what_is_pending() {
    let text = template(
        "thealleyway.info",
        Kind::LocalService,
        Some("Phoenix metro, AZ"),
    );
    let found = findings(&text);
    assert!(found.iter().all(|f| f.level == Level::Pending), "{found:?}");
    let pending: Vec<_> = found.iter().map(|f| f.at.as_str()).collect();
    assert_eq!(
        pending,
        [
            "google_cloud_project",
            "robot_account",
            "analytics.property",
            "analytics.measurement_id",
            "bing.imported",
            "listing.profile",
            "listing.api_access",
            "short_links",
        ]
    );
}

#[test]
fn product_template_is_valid_without_area_or_listing() {
    let text = template("www.picto.dev", Kind::Product, None);
    assert_eq!(errors(&text), vec![]);
    assert!(text.contains("search_console: sc-domain:picto.dev"));
    assert!(text.contains("conversions: [sign_up]"));
    assert!(!text.contains("listing:"));
    assert!(!text.contains("area:"));
}

#[test]
fn template_area_left_todo_is_pending() {
    let text = template("example.com", Kind::LocalService, None);
    assert!(findings(&text).contains(&Finding::pending("area", "TODO")));
}

#[test]
fn template_quotes_an_area_yaml_would_misread() {
    let text = template("example.com", Kind::LocalService, Some("Mesa: AZ # east"));
    let (file, _) = check(&text, Path::new("/nonexistent"));
    assert_eq!(file.unwrap().area.as_deref(), Some("Mesa: AZ # east"));
}

#[test]
fn needs_front_matter() {
    assert_eq!(errors_at("# just notes\n", "line 1").len(), 1);
    assert_eq!(
        errors_at("---\naddison: 1\n", "line 1").len(),
        1,
        "unclosed front matter"
    );
}

#[test]
fn unknown_field_is_an_error_with_its_line() {
    let text = FULL.replace("bing:\n", "bign:\n");
    let found = errors(&text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].at, "line 13");
    assert!(
        found[0].message.contains("unknown field `bign`"),
        "{}",
        found[0].message
    );
}

#[test]
fn unknown_secret_purpose_is_an_error() {
    let text = FULL.replace("  cloudflare:", "  cloudflair:");
    assert!(
        errors(&text)[0]
            .message
            .contains("unknown field `cloudflair`")
    );
}

#[test]
fn wrong_schema_version() {
    let text = FULL.replace("addison: 1", "addison: 2");
    assert_eq!(errors_at(&text, "addison").len(), 1);
}

#[test]
fn site_must_be_an_https_origin() {
    for bad in [
        "http://thealleyway.info",
        "https://thealleyway.info/home",
        "https://thealleyway.info?x=1",
        "TODO",
        "thealleyway.info",
    ] {
        let text = FULL.replace("site: https://thealleyway.info", &format!("site: {bad}"));
        assert_eq!(errors_at(&text, "site").len(), 1, "{bad}");
    }
    let text = FULL.replace(
        "site: https://thealleyway.info",
        "site: https://thealleyway.info/",
    );
    assert_eq!(
        errors(&text),
        vec![],
        "a trailing slash is still the origin"
    );
}

#[test]
fn local_service_needs_an_area() {
    let text = FULL.replace("area: Phoenix metro, AZ\n", "");
    assert_eq!(errors_at(&text, "area").len(), 1);
}

#[test]
fn product_cannot_have_a_listing() {
    let text = FULL.replace("kind: local-service", "kind: product");
    assert_eq!(errors_at(&text, "listing").len(), 1);
}

#[test]
fn bad_kind_is_an_error() {
    let text = FULL.replace("kind: local-service", "kind: shop");
    assert!(errors(&text)[0].message.contains("unknown variant `shop`"));
}

#[test]
fn analytics_ids_are_checked() {
    let text = FULL.replace("property: 412345678", "property: properties/412345678");
    assert_eq!(errors_at(&text, "analytics.property").len(), 1);
    let text = FULL.replace("G-AB12CD34EF", "UA-1234-1");
    assert_eq!(errors_at(&text, "analytics.measurement_id").len(), 1);
}

#[test]
fn conversions_are_ga4_event_names() {
    let text = FULL.replace("[generate_lead]", "[]");
    assert_eq!(errors_at(&text, "analytics.conversions").len(), 1);
    let text = FULL.replace(
        "[generate_lead]",
        "[generate_lead, booking request, ga_lead]",
    );
    assert_eq!(errors_at(&text, "analytics.conversions[1]").len(), 1);
    assert_eq!(errors_at(&text, "analytics.conversions[2]").len(), 1);
}

#[test]
fn cloud_project_id_is_checked() {
    let text = FULL.replace("alleyway-site", "Alleyway Site");
    assert_eq!(errors_at(&text, "google_cloud_project").len(), 1);
}

#[test]
fn robot_account_must_be_a_service_account_email() {
    for bad in [
        "addison@gmail.com",
        "addison",
        "addison@alleyway-site.example.com",
    ] {
        let text = FULL.replace("addison@alleyway-site.iam.gserviceaccount.com", bad);
        assert_eq!(errors_at(&text, "robot_account").len(), 1, "{bad}");
    }
}

#[test]
fn robot_account_must_belong_to_the_cloud_project() {
    let text = FULL.replace(
        "addison@alleyway-site.iam.gserviceaccount.com",
        "addison@other-project.iam.gserviceaccount.com",
    );
    assert_eq!(
        errors_at(&text, "robot_account"),
        ["belongs to project other-project, not google_cloud_project alleyway-site"]
    );
}

#[test]
fn robot_account_with_the_project_still_todo_is_fine() {
    let text = FULL.replace(
        "google_cloud_project: alleyway-site",
        "google_cloud_project: TODO",
    );
    assert_eq!(errors(&text), vec![]);
}

#[test]
fn search_console_must_cover_the_site() {
    for ok in ["sc-domain:thealleyway.info", "https://thealleyway.info/"] {
        let text = FULL.replace(
            "search_console: sc-domain:thealleyway.info",
            &format!("search_console: {ok}"),
        );
        assert_eq!(errors(&text), vec![], "{ok}");
    }
    for bad in [
        "sc-domain:example.com",
        "https://example.com/",
        "https://thealleyway.info",
        "thealleyway.info",
    ] {
        let text = FULL.replace(
            "search_console: sc-domain:thealleyway.info",
            &format!("search_console: {bad}"),
        );
        assert_eq!(errors_at(&text, "search_console").len(), 1, "{bad}");
    }
    let text = FULL.replace(
        "site: https://thealleyway.info",
        "site: https://www.thealleyway.info",
    );
    assert_eq!(errors(&text), vec![], "a domain property covers www");
}

#[test]
fn short_links_must_stay_in_the_repo() {
    let dir = tempfile::tempdir().unwrap();
    let with = |path: &str| FULL.replace("secrets:", &format!("short_links: {path}\nsecrets:"));
    let check_in = |text: &str| check(text, dir.path()).1;

    let found = check_in(&with("site/go-links.json"));
    assert_eq!(
        found,
        vec![Finding::pending(
            "short_links",
            "site/go-links.json isn't in the repo yet"
        )]
    );

    std::fs::create_dir_all(dir.path().join("site")).unwrap();
    std::fs::write(dir.path().join("site/go-links.json"), "{}").unwrap();
    assert_eq!(check_in(&with("site/go-links.json")), vec![]);

    for bad in ["/etc/hosts", "../other/links.json"] {
        let found = check_in(&with(bad));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].level, Level::Error, "{bad}");
    }
}

#[test]
fn secret_names_must_be_upper_snake() {
    let text = FULL.replace("CLOUDFLARE_API_TOKEN", "cloudflare-token");
    assert_eq!(errors_at(&text, "secrets.cloudflare").len(), 1);
}

// Fake secret-shaped values, split so secret scanners don't flag the source.
const FAKE_MIXED: &str = concat!("Xk3mP9qR7tLw2vB8", "nC4jH6fD1sG5aZ0yU");
const FAKE_GITHUB: &str = concat!("ghp_", "abcdefghijklmnopqrstuvwxyz0123");

#[test]
fn secret_values_are_caught_without_echoing_them() {
    let values = [
        FAKE_MIXED,
        concat!("AIza", "SyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q"),
        concat!("ya29", ".a0AfH6SMBexampleexampleexample"),
        concat!("1//0g", "exampleexampleexampleexample"),
        concat!("sk-", "proj-abcdefghijklmnopqrstuvwx"),
        FAKE_GITHUB,
        "[secret:CLOUDFLARE_API_TOKEN]",
    ];
    for value in values {
        let text = FULL.replace(
            "cloudflare: CLOUDFLARE_API_TOKEN",
            &format!("cloudflare: {value}"),
        );
        let found = errors(&text);
        let line = found
            .iter()
            .find(|f| f.at == "line 20")
            .unwrap_or_else(|| panic!("{value}: {found:?}"));
        assert!(
            !line.message.contains(value),
            "the finding must not repeat the value"
        );
    }
}

#[test]
fn secret_values_in_the_notes_are_caught_too() {
    let text = format!("{FULL}token was -----BEGIN PRIVATE KEY----- oops\n");
    assert_eq!(errors_at(&text, "line 26").len(), 1);
}

#[test]
fn ordinary_values_are_not_mistaken_for_secrets() {
    assert_eq!(scan_for_secret_values(FULL), vec![]);
    let text = "a long-hyphenated-word-that-is-not-any-kind-of-key-at-all\nhttps://thealleyway.info/go/ig?utm_source=instagram&utm_medium=social\n";
    assert_eq!(scan_for_secret_values(text), vec![]);
}

#[test]
fn redact_hides_values_and_keeps_the_rest() {
    let token = FAKE_MIXED;
    assert_eq!(
        redact(&format!(
            "invalid type: string \"{token}\", expected a boolean"
        )),
        "invalid type: string \"‹hidden›\", expected a boolean"
    );
    assert_eq!(redact(&format!("{FAKE_GITHUB} x")), "‹hidden› x");
    let plain = "unknown field `bign`, expected one of `addison`, `site`";
    assert_eq!(redact(plain), plain);
}

#[test]
fn a_value_in_a_typed_field_is_still_caught() {
    let token = FAKE_MIXED;
    let text = FULL.replace("imported: true", &format!("imported: {token}"));
    let found = errors(&text);
    assert_eq!(found[0].at, "line 14");
    assert!(
        found.iter().any(|f| f.message.contains(token)),
        "serde quotes it; check::report redacts it"
    );
}

#[test]
fn long_bare_ids_are_read_as_text() {
    let text = FULL.replace(
        "profile: \"1234567890\"",
        "profile: 98765432109876543210123",
    );
    assert!(errors(&text).is_empty(), "{:?}", errors(&text));
    let (file, _) = check(&text, Path::new("/nonexistent"));
    assert_eq!(
        file.unwrap().listing.unwrap().profile,
        "98765432109876543210123"
    );
}

#[test]
fn the_report_page_is_an_https_address() {
    let with = |page: &str| FULL.replace("secrets:", &format!("report_page: {page}\nsecrets:"));
    assert_eq!(
        errors(&with(
            "https://claude.ai/artifact/0b6f1c52-8d1e-4a7e-9c3d-2f4b6a8c0e1d"
        )),
        vec![]
    );
    assert_eq!(
        findings(&with("TODO")),
        vec![Finding::pending("report_page", "TODO")]
    );
    assert_eq!(
        errors_at(&with("claude.ai/artifact/x"), "report_page"),
        vec!["must be the report page's https address"]
    );
}
