//! `addison dns`: Google's site-verification TXT record, added through the
//! Cloudflare API. Safe to run again: a record that's already there is left alone.

use std::path::PathBuf;
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_json::json;

use crate::http::{Http, Live, Request, Response};
use crate::job::{self, Env};
use crate::site_file::{self, SiteFile, redact};

const API: &str = "https://api.cloudflare.com/client/v4";
const PREFIX: &str = "google-site-verification=";

#[derive(clap::Args)]
pub struct Args {
    /// The website repo's root
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// The TXT value Search Console shows when adding the domain property:
    /// google-site-verification=… or just the part after the =
    #[arg(long)]
    pub token: String,
    /// Say what would change without changing it
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(args: Args) -> u8 {
    let result = job::load(&args.dir).and_then(|file| {
        add_record(
            &Live::new(),
            &job::process_env,
            &file,
            &args.token,
            args.dry_run,
        )
    });
    match result {
        Ok(lines) => {
            for line in lines {
                println!("{}", redact(&line));
            }
            0
        }
        Err(why) => {
            eprintln!("addison: {}", redact(&why));
            1
        }
    }
}

/// Adds the record unless it's there, and returns what to print.
pub fn add_record(
    http: &dyn Http,
    env: Env,
    file: &SiteFile,
    token: &str,
    dry_run: bool,
) -> Result<Vec<String>, String> {
    let content = verification_value(token)?;
    let name = record_name(file)?;
    let secret = file.secrets.cloudflare.as_deref().ok_or(
        "the site file names no Cloudflare token; add `cloudflare: CLOUDFLARE_API_TOKEN` under secrets",
    )?;
    let api_token = job::secret(
        env,
        secret,
        &[secret],
        &format!("addison dns --dir . --token {PREFIX}…"),
    )?;
    let cf = Cloudflare {
        http,
        token: &api_token,
    };

    let zone = cf.zone_for(&name)?;
    let mut out = vec![format!("found the Cloudflare zone {}", zone.name)];

    if cf.has_txt(&zone.id, &name, &content)? {
        out.push(format!(
            "the Google site-verification record is already on {name}; nothing to change"
        ));
        return Ok(out);
    }
    if dry_run {
        out.push(format!(
            "would add the Google site-verification TXT record on {name} (dry run: nothing changed)"
        ));
        return Ok(out);
    }
    match cf.create_txt(&zone.id, &name, &content)? {
        Created::New(id) => out.push(format!(
            "added the Google site-verification TXT record on {name} (record {id})"
        )),
        Created::AlreadyThere => out.push(format!(
            "the Google site-verification record is already on {name}; nothing to change"
        )),
    }
    out.push(
        "next: press Verify in Search Console; a new record can take a few minutes to be seen"
            .into(),
    );
    Ok(out)
}

/// `google-site-verification=<token>`, from either that or the bare token.
pub fn verification_value(token: &str) -> Result<String, String> {
    static TOKEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_\-]{20,100}$").unwrap());
    let token = token.trim().trim_matches('"');
    let bare = token.strip_prefix(PREFIX).unwrap_or(token);
    if !TOKEN.is_match(bare) {
        return Err(format!(
            "--token isn't a Google site-verification value; copy the TXT record Search Console shows, {PREFIX}…"
        ));
    }
    Ok(format!("{PREFIX}{bare}"))
}

/// The name the record goes on: the domain of an `sc-domain:` property, or
/// the site's host.
pub fn record_name(file: &SiteFile) -> Result<String, String> {
    match file.search_console.as_deref() {
        Some(sc) if sc.starts_with("sc-domain:") => Ok(sc["sc-domain:".len()..].to_owned()),
        _ => site_file::site_host(&file.site),
    }
}

/// The names the zone could have, longest first: `www.example.com`, then
/// `example.com`. A zone is never a bare top-level domain.
pub fn zone_candidates(name: &str) -> Vec<String> {
    let labels: Vec<&str> = name.trim_end_matches('.').split('.').collect();
    (0..labels.len().saturating_sub(1))
        .map(|i| labels[i..].join("."))
        .collect()
}

struct Cloudflare<'a> {
    http: &'a dyn Http,
    token: &'a str,
}

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    errors: Vec<CfError>,
    result: Option<T>,
}

#[derive(Debug, Deserialize)]
struct CfError {
    code: i64,
    message: String,
}

#[derive(Debug, Deserialize)]
pub struct Zone {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
struct Record {
    id: String,
    content: String,
}

enum Created {
    New(String),
    AlreadyThere,
}

/// Cloudflare's code for "An identical record already exists".
const IDENTICAL_RECORD: i64 = 81058;

impl Cloudflare<'_> {
    fn call<T: for<'de> Deserialize<'de>>(
        &self,
        request: Request,
        doing: &str,
    ) -> Result<(Response, Envelope<T>), String> {
        let response = self.http.send(&request.bearer(self.token))?;
        let envelope: Envelope<T> = serde_json::from_str(&response.body).map_err(|_| {
            format!(
                "Cloudflare answered {} with something other than its JSON while {doing}",
                response.status
            )
        })?;
        Ok((response, envelope))
    }

    fn zone_for(&self, name: &str) -> Result<Zone, String> {
        for candidate in zone_candidates(name) {
            let url = format!("{API}/zones?name={candidate}");
            let (response, envelope) =
                self.call::<Vec<Zone>>(Request::get(url), "looking up the zone")?;
            check(&response, &envelope, "looking up the zone")?;
            if let Some(zone) = envelope.result.and_then(|z| z.into_iter().next()) {
                return Ok(zone);
            }
        }
        Err(format!(
            "the Cloudflare token can't see a zone for {name}; it must be a token for that domain's zone with DNS Edit"
        ))
    }

    fn has_txt(&self, zone: &str, name: &str, content: &str) -> Result<bool, String> {
        let url = format!("{API}/zones/{zone}/dns_records?type=TXT&name={name}&per_page=100");
        let (response, envelope) =
            self.call::<Vec<Record>>(Request::get(url), "reading the TXT records")?;
        check(&response, &envelope, "reading the TXT records")?;
        Ok(envelope
            .result
            .unwrap_or_default()
            .iter()
            .any(|r| unquote(&r.content) == content))
    }

    fn create_txt(&self, zone: &str, name: &str, content: &str) -> Result<Created, String> {
        let request =
            Request::new("POST", format!("{API}/zones/{zone}/dns_records")).json(&json!({
                "type": "TXT",
                "name": name,
                "content": content,
                "ttl": 1,
                "comment": "Google site verification for Search Console, added by addison",
            }));
        let (response, envelope) = self.call::<Record>(request, "adding the record")?;
        if envelope.errors.iter().any(|e| e.code == IDENTICAL_RECORD) {
            return Ok(Created::AlreadyThere);
        }
        check(&response, &envelope, "adding the record")?;
        let record = envelope
            .result
            .ok_or("Cloudflare said the record was added but didn't return it")?;
        Ok(Created::New(record.id))
    }
}

/// Cloudflare may hand TXT content back in quotes.
fn unquote(content: &str) -> &str {
    content
        .strip_prefix('"')
        .and_then(|c| c.strip_suffix('"'))
        .unwrap_or(content)
}

fn check<T>(response: &Response, envelope: &Envelope<T>, doing: &str) -> Result<(), String> {
    if response.is_success() && envelope.success {
        return Ok(());
    }
    if matches!(response.status, 401 | 403) {
        return Err(format!(
            "Cloudflare refused the token while {doing} ({}); it needs Zone Read and DNS Edit on the site's zone",
            response.status
        ));
    }
    let errors: Vec<String> = envelope
        .errors
        .iter()
        .map(|e| format!("{} ({})", e.message, e.code))
        .collect();
    Err(format!(
        "Cloudflare answered {} while {doing}: {}",
        response.status,
        if errors.is_empty() {
            "no reason given".into()
        } else {
            errors.join("; ")
        }
    ))
}

#[cfg(test)]
mod tests;
