//! `addison audit`, run as the built binary against recorded answers.
//!
//! `fixtures/audit/thealleyway` is a recording of the live site (pages cut to
//! their head), with hand-made PageSpeed and short-link answers. Anything not
//! in it fails like a host that doesn't answer, so no test reaches the web.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SITE_FILE: &str = "docs/marketing/promotion.md";

fn recording() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audit/thealleyway")
}

fn addison(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_addison"))
        .args(args)
        .arg("--dir")
        .arg(dir)
        .output()
        .unwrap()
}

fn audit(dir: &Path, extra: &[&str]) -> Output {
    let replay = recording();
    let mut args = vec!["audit", "--replay", replay.to_str().unwrap()];
    args.extend_from_slice(extra);
    addison(dir, &args)
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn ranks_the_gaps_of_the_recorded_site() {
    let dir = tempfile::tempdir().unwrap();
    let out = audit(
        dir.path(),
        &[
            "--site",
            "https://thealleyway.info",
            "--kind",
            "local-service",
        ],
    );
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let gaps: Vec<&str> = text
        .lines()
        .skip_while(|l| !l.starts_with("gaps, most important first:"))
        .skip(1)
        .take_while(|l| !l.is_empty())
        .collect();
    assert_eq!(
        gaps,
        vec![
            "  1. high     addison redirects: http://thealleyway.info/ ends at http://thealleyway.info/ (200), not https://thealleyway.info/: visitors and crawlers can stay on plain http",
            "  2. high     addison analytics: no analytics tag; visits here aren't counted",
            "                      /, /privacy, /terms, /ask",
            "  3. medium   addison redirects: http://www.thealleyway.info/ ends at http://thealleyway.info/ (200), not https://thealleyway.info/: the same pages can be indexed under two addresses",
            "  4. medium   beedle  pages: no page has LocalBusiness structured data, which search and maps match the listing against",
            "  5. medium   beedle  speed: phone speed scores 61 of 100 on https://thealleyway.info/: phone 61 (LCP 4.2 s, CLS 0.04, TBT 320 ms; real visitors AVERAGE)",
            "  6. low      beedle  pages: no canonical address",
            "                      /",
        ],
        "{text}"
    );
    assert!(text.contains("  allowed  Googlebot "), "{text}");
    assert!(text.contains("phone 61 (LCP 4.2 s"), "{text}");
    assert!(text.contains("desktop 93 (LCP 1.2 s"), "{text}");
    assert!(
        text.contains("read 4 page(s), 1 sitemap(s), robots.txt and 3 redirect chain(s)"),
        "{text}"
    );
    assert!(
        text.contains("beedle-review's: run it on\n  https://thealleyway.info/\n"),
        "{text}"
    );
}

#[test]
fn json_gives_each_gap_an_owner() {
    let dir = tempfile::tempdir().unwrap();
    let out = audit(
        dir.path(),
        &[
            "--site",
            "https://thealleyway.info",
            "--skip-speed",
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["site"], "https://thealleyway.info");
    let gaps = report["gaps"].as_array().unwrap();
    assert!(!gaps.is_empty());
    for gap in gaps {
        let owner = gap["owner"].as_str().unwrap();
        assert!(["addison", "beedle", "owner"].contains(&owner), "{gap}");
    }
    assert_eq!(report["pages"].as_array().unwrap().len(), 4);
    assert!(report["speed"].as_array().unwrap().is_empty());
}

#[test]
fn reads_the_site_and_short_links_from_the_site_file() {
    let dir = tempfile::tempdir().unwrap();
    let init = Command::new(env!("CARGO_BIN_EXE_addison"))
        .args([
            "init",
            "--site",
            "https://thealleyway.info",
            "--kind",
            "local-service",
        ])
        .args(["--area", "Phoenix metro, AZ", "--skip-store", "--dir"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(init.status.code(), Some(0), "{}", stdout(&init));
    let path = dir.path().join(SITE_FILE);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("short_links: TODO", "short_links: go-links.json"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("go-links.json"),
        r#"{
          "/go/ig": "https://thealleyway.info/?utm_source=instagram&utm_medium=social&utm_campaign=bio",
          "/go/card": "https://thealleyway.info/?utm_source=business-card&utm_medium=qr&utm_campaign=print"
        }"#,
    )
    .unwrap();

    let out = audit(dir.path(), &["--skip-speed"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        text.starts_with("addison audit of https://thealleyway.info\n"),
        "{text}"
    );
    assert!(
        text.contains("high     addison short links: short links that don't forward; printed codes and bio links pointing here fail\n                      /go/card (404)\n"),
        "{text}"
    );
    assert!(!text.contains("/go/ig"), "{text}");
}

#[test]
fn needs_a_site() {
    let dir = tempfile::tempdir().unwrap();
    let out = audit(dir.path(), &[]);
    assert_eq!(out.status.code(), Some(1));
    let all = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
    assert!(all.contains("--site"), "{all}");
}
