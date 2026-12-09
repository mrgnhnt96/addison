//! `addison init` and `addison check`, run as the built binary.

use std::path::Path;
use std::process::{Command, Output};

const SITE_FILE: &str = "docs/marketing/promotion.md";

fn addison(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_addison"))
        .args(args)
        .arg("--dir")
        .arg(dir)
        .arg("--skip-store")
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn init_writes_a_valid_site_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = addison(
        dir.path(),
        &[
            "init",
            "--site",
            "https://thealleyway.info",
            "--kind",
            "local-service",
            "--area",
            "Phoenix metro, AZ",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    let text = std::fs::read_to_string(dir.path().join(SITE_FILE)).unwrap();
    assert!(text.contains("site: https://thealleyway.info\n"));
    assert!(text.contains("area: \"Phoenix metro, AZ\"\n"));
    let printed = stdout(&out);
    assert!(
        printed.starts_with("wrote docs/marketing/promotion.md\n"),
        "{printed}"
    );
    assert!(
        printed.contains("pending  analytics.property: TODO"),
        "{printed}"
    );
    assert!(
        printed.ends_with("docs/marketing/promotion.md is valid, 8 pending\n"),
        "{printed}"
    );

    let out = addison(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
}

#[test]
fn init_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SITE_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "---\naddison: 1\nsite: https://picto.dev\nkind: product\n---\nmine\n",
    )
    .unwrap();

    let out = addison(
        dir.path(),
        &[
            "init",
            "--site",
            "https://other.example",
            "--kind",
            "local-service",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(stdout(&out).starts_with("kept the existing"));
    assert!(std::fs::read_to_string(&path).unwrap().ends_with("mine\n"));
}

#[test]
fn init_reports_errors_in_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SITE_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "---\naddison: 1\nsite: http://picto.dev\nkind: product\n---\n",
    )
    .unwrap();

    let out = addison(dir.path(), &["init"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out).contains("error    site: must start with https://"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn init_needs_site_and_kind_for_a_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = addison(dir.path(), &["init", "--site", "https://picto.dev"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!dir.path().join(SITE_FILE).exists());
}

#[test]
fn init_refuses_a_bad_site_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let out = addison(
        dir.path(),
        &[
            "init",
            "--site",
            "https://picto.dev/docs",
            "--kind",
            "product",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(!dir.path().join(SITE_FILE).exists());
}

#[test]
fn check_without_a_site_file_says_to_init() {
    let dir = tempfile::tempdir().unwrap();
    let out = addison(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("addison init"));
}
