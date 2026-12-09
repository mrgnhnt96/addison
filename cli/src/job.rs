//! What every job that calls a service does first: read the site file, refuse
//! one with errors, and find the secrets `midna secret exec` handed it.

use std::path::Path;

use crate::site_file::{self, Level, SiteFile};

/// The site file, parsed. A job never runs on a file with errors.
pub fn load(dir: &Path) -> Result<SiteFile, String> {
    let path = dir.join(site_file::PATH);
    let text = std::fs::read_to_string(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!(
            "no site file at {}; run `addison init` to write one",
            path.display()
        ),
        _ => format!("couldn't read {}: {e}", path.display()),
    })?;
    let (file, findings) = site_file::check(&text, dir);
    let errors = findings.iter().filter(|f| f.level == Level::Error).count();
    match file {
        Some(file) if errors == 0 => Ok(file),
        _ => Err(format!(
            "{} has {} error(s); run `addison check` and fix them first",
            site_file::PATH,
            errors.max(1)
        )),
    }
}

/// Reads environment variables. Tests pass their own.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

pub fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// The value `midna secret exec NAME -- …` put in `$NAME`. When it's missing,
/// says how to run `command` under `midna secret exec` with every name in
/// `all` (the secrets the whole command needs). The value is never printed.
pub fn secret(env: Env, name: &str, all: &[&str], command: &str) -> Result<String, String> {
    env(name).ok_or_else(|| {
        format!(
            "${name} isn't set. In the website repo's terminal, run: midna secret exec {} -- {command}",
            all.join(",")
        )
    })
}
