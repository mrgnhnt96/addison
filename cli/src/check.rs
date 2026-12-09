use std::path::{Path, PathBuf};

use crate::secrets;
use crate::site_file::{self, Finding, Level};

#[derive(clap::Args)]
pub struct Args {
    /// The website repo's root
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// Don't ask midna which secret names exist
    #[arg(long)]
    pub skip_store: bool,
}

pub fn run(args: Args) -> u8 {
    let path = args.dir.join(site_file::PATH);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "addison: no site file at {}; run `addison init` to write one",
                path.display()
            );
            return 1;
        }
        Err(e) => {
            eprintln!("addison: couldn't read {}: {e}", path.display());
            return 1;
        }
    };
    report(&args.dir, &text, args.skip_store)
}

/// Checks the site file's text, prints what it found and returns the exit code.
pub fn report(dir: &Path, text: &str, skip_store: bool) -> u8 {
    let (file, mut findings) = site_file::check(text, dir);
    let mut notes = Vec::new();

    if let Some(file) = &file {
        let named = file.secrets.named();
        if !named.is_empty() && !skip_store {
            match secrets::names(dir) {
                Ok(stored) => {
                    // A bad name is already an error, and may be a value: don't repeat it.
                    let names = named
                        .into_iter()
                        .filter(|(_, n)| site_file::is_secret_name(n));
                    for (purpose, name) in names {
                        if !stored.iter().any(|s| s == name) {
                            findings.push(Finding::pending(
                                format!("secrets.{purpose}"),
                                format!("{name} isn't in the midna secret store yet"),
                            ));
                        }
                    }
                }
                Err(why) => notes.push(format!("secret store not checked: {why}")),
            }
        }
    }

    for f in &findings {
        let level = match f.level {
            Level::Error => "error",
            Level::Pending => "pending",
        };
        println!("  {level:<8} {}: {}", f.at, site_file::redact(&f.message));
    }
    for note in &notes {
        println!("  note     {note}");
    }

    let errors = findings.iter().filter(|f| f.level == Level::Error).count();
    let pending = findings.len() - errors;
    if errors > 0 {
        println!(
            "{} has {errors} error(s) and {pending} pending",
            site_file::PATH
        );
        1
    } else {
        println!("{} is valid, {pending} pending", site_file::PATH);
        0
    }
}
