//! The midna secret store, read for names only.
//!
//! Addison never reads a secret's value. Jobs that need one run their call
//! under `midna secret exec <NAME> -- ...`; here we only ask which names exist.

use std::path::Path;
use std::process::Command;

use serde::Deserialize;

#[derive(Deserialize)]
struct Entry {
    name: String,
}

/// The names in the store as seen from `dir` (midna keeps secrets per
/// project), or why the store couldn't be read.
pub fn names(dir: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("midna")
        .args(["secret", "list", "--json"])
        .current_dir(dir)
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "midna isn't on the PATH".to_string(),
            _ => format!("couldn't run midna: {e}"),
        })?;
    if !output.status.success() {
        return Err(format!("midna secret list exited with {}", output.status));
    }
    let entries: Vec<Entry> = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("couldn't read midna's list: {e}"))?;
    Ok(entries.into_iter().map(|e| e.name).collect())
}
