//! `addison ai-check`, and the report's `ai_check` part, run as the built
//! binary. Nothing here reaches the web.

use std::path::Path;
use std::process::{Command, Output};

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let marketing = dir.path().join("docs/marketing");
    std::fs::create_dir_all(marketing.join("ai-check")).unwrap();
    std::fs::write(
        marketing.join("promotion.md"),
        "---\naddison: 1\nsite: https://thealleyway.info\nkind: product\n---\n",
    )
    .unwrap();
    std::fs::write(
        marketing.join("ai-check/questions.json"),
        r#"{"names": ["The Alleyway"], "questions": ["Who rents photo booths in Phoenix?"]}"#,
    )
    .unwrap();
    dir
}

fn addison(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_addison"))
        .args(args)
        .arg("--dir")
        .arg(dir)
        .env_remove("GOOGLE_ADC")
        .output()
        .unwrap()
}

fn ok(out: &Output) -> String {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn log_then_status_summary_and_report() {
    let dir = repo();
    let said = ok(&addison(
        dir.path(),
        &[
            "ai-check",
            "log",
            "--assistant",
            "claude",
            "--question",
            "1",
            "--named",
            "Snap Booth AZ",
            "--named",
            "The Alleyway",
            "--cited",
            "https://www.thealleyway.info/",
            "--date",
            "2026-12-09",
        ],
    ));
    assert!(said.contains("names the site and cites it"), "{said}");
    assert!(
        dir.path()
            .join("docs/marketing/ai-check/2026-12.json")
            .exists()
    );

    let status = ok(&addison(
        dir.path(),
        &["ai-check", "status", "--month", "2026-12"],
    ));
    assert!(
        status.starts_with("2026-12: 1 of 4 answers logged"),
        "{status}"
    );

    let summary: serde_json::Value =
        serde_json::from_str(&ok(&addison(dir.path(), &["ai-check", "summary"]))).unwrap();
    assert_eq!(summary["months"][0]["month"], "2026-12");
    assert_eq!(summary["months"][0]["site_named"], 1);

    let report: serde_json::Value = serde_json::from_str(&ok(&addison(
        dir.path(),
        &["report", "--end", "2026-12-06"],
    )))
    .unwrap();
    assert_eq!(report["ai_check"]["status"], "ok");
    assert_eq!(report["ai_check"]["months"][0]["site_cited"], 1);
    assert_eq!(report["analytics"]["status"], "skipped");
}

#[test]
fn a_bad_flag_value_is_refused_and_nothing_is_written() {
    let dir = repo();
    let out = addison(
        dir.path(),
        &[
            "ai-check",
            "log",
            "--assistant",
            "copilot",
            "--question",
            "1",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    let out = addison(
        dir.path(),
        &[
            "ai-check",
            "log",
            "--assistant",
            "gemini",
            "--question",
            "2",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("1 to 1"));
    assert!(
        !dir.path()
            .join("docs/marketing/ai-check/2026-12.json")
            .exists()
    );
}
