//! `addison report`, run as the built binary. These runs stop before any call
//! (no login named, or the login not handed over), so none reaches the web;
//! the reading itself is tested against recorded answers in `src/report/tests.rs`.

use std::path::Path;
use std::process::{Command, Output};

const SITE_FILE: &str = "docs/marketing/promotion.md";

fn repo(front: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SITE_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!("---\naddison: 1\nsite: https://thealleyway.info\nkind: product\n{front}---\n"),
    )
    .unwrap();
    dir
}

fn report(dir: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_addison"))
        .arg("report")
        .arg("--dir")
        .arg(dir)
        .args(extra)
        .env_remove("GOOGLE_ADC")
        .output()
        .unwrap()
}

const SET_UP: &str = "analytics:\n  property: 412345678\n  measurement_id: G-AB12CD34EF\n  conversions: [sign_up]\nsearch_console: sc-domain:thealleyway.info\n";

#[test]
fn prints_json_with_each_part_skipped_until_a_login_is_named() {
    let dir = repo(SET_UP);
    let out = report(dir.path(), &["--end", "2026-12-06"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["site"], "https://thealleyway.info");
    assert_eq!(json["this_week"]["start"], "2026-11-30");
    assert_eq!(json["last_week"]["end"], "2026-11-29");
    assert_eq!(json["analytics"]["status"], "skipped");
    assert_eq!(json["search_console"]["status"], "skipped");
}

#[test]
fn a_named_login_that_was_not_handed_over_says_how_to_run_it() {
    let dir = repo(&format!("{SET_UP}secrets:\n  google: GOOGLE_ADC\n"));
    let out = report(dir.path(), &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("midna secret exec GOOGLE_ADC -- addison report --dir ."),
        "{err}"
    );
}

#[test]
fn a_bad_end_date_is_refused() {
    let dir = repo(SET_UP);
    let out = report(dir.path(), &["--end", "2026-02-30"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--end"));
}
