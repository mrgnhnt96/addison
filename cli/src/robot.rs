//! `addison robot-owner`: makes the site's robot account an owner of the
//! Search Console domain property without the console.
//!
//! Search Console refuses to add a service account created since about May
//! 2026 ("email not found"). So the robot verifies the domain itself: Google's
//! Site Verification API hands it its own TXT value, `addison dns` puts that on
//! the domain, the API checks it, and the robot adds the property to its own
//! Search Console list. Safe to run again.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::json;

use crate::dns;
use crate::google;
use crate::http::{Http, Live, Request};
use crate::job::{self, Env};
use crate::site_file::{SiteFile, redact};

pub const SITE_VERIFICATION: &str = "https://www.googleapis.com/auth/siteverification";
const VERIFY_API: &str = "https://www.googleapis.com/siteVerification/v1";

#[derive(clap::Args)]
pub struct Args {
    /// The website repo's root
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// Say what would change without changing it. Still asks Google for the
    /// robot's TXT value and reads what's already set up
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(args: Args) -> u8 {
    let result = job::load(&args.dir)
        .and_then(|file| make_owner(&Live::new(), &job::process_env, &file, args.dry_run));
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

#[derive(Deserialize, Default)]
struct Sites {
    #[serde(default, rename = "siteEntry")]
    entries: Vec<SiteEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteEntry {
    site_url: String,
    permission_level: String,
}

#[derive(Deserialize)]
struct VerificationToken {
    token: String,
}

/// Does every step that isn't done yet, and returns what to print.
pub fn make_owner(
    http: &dyn Http,
    env: Env,
    file: &SiteFile,
    dry_run: bool,
) -> Result<Vec<String>, String> {
    let property = file
        .search_console
        .as_deref()
        .filter(|p| p.starts_with("sc-domain:"))
        .ok_or(
            "the site file's search_console isn't a domain property (sc-domain:…); the robot can only verify a domain",
        )?;
    let domain = &property["sc-domain:".len()..];
    let robot = file
        .robot_account
        .as_deref()
        .ok_or("the site file names no robot_account")?;
    let google_secret = file
        .secrets
        .google
        .as_deref()
        .ok_or("the site file names no Google login; add `google: GOOGLE_ADC` under secrets")?;
    let cloudflare_secret = file.secrets.cloudflare.as_deref().ok_or(
        "the site file names no Cloudflare token; add `cloudflare: CLOUDFLARE_API_TOKEN` under secrets",
    )?;
    let needed = [google_secret, cloudflare_secret];
    let adc = job::secret(env, google_secret, &needed, "addison robot-owner --dir .")?;
    job::secret(
        env,
        cloudflare_secret,
        &needed,
        "addison robot-owner --dir .",
    )?;

    let token = google::robot_token(http, &adc, &[SITE_VERIFICATION, google::WEBMASTERS])?;

    let sites_url = format!("{}/{}", google::SEARCH_CONSOLE, google::encode(property));
    if owns(http, &token, property)? {
        return Ok(vec![format!(
            "{robot} is already an owner of {property}; nothing to change"
        )]);
    }

    // The robot's own TXT value; every owner of a domain has a different one.
    let answer = http.send(
        &Request::new("POST", format!("{VERIFY_API}/token"))
            .bearer(&token)
            .json(&json!({
                "site": {"type": "INET_DOMAIN", "identifier": domain},
                "verificationMethod": "DNS_TXT",
            })),
    )?;
    if !answer.is_success() {
        return Err(google_error(
            "asking for the robot's TXT value",
            &answer.body,
            answer.status,
            file,
        ));
    }
    let value: VerificationToken = serde_json::from_str(&answer.body)
        .map_err(|_| "Site Verification's answer had no TXT value")?;

    let mut out = vec![format!("{robot}'s TXT value for {domain}: {}", value.token)];
    out.extend(
        dns::add_record(http, env, file, &value.token, dry_run)?
            .into_iter()
            .filter(|line| !line.starts_with("next:")),
    );
    if dry_run {
        out.push(format!(
            "would verify {domain} as {robot} and add {property} to its Search Console (dry run: nothing changed)"
        ));
        return Ok(out);
    }

    let verified = http.send(
        &Request::new(
            "POST",
            format!("{VERIFY_API}/webResource?verificationMethod=DNS_TXT"),
        )
        .bearer(&token)
        .json(&json!({"site": {"type": "INET_DOMAIN", "identifier": domain}})),
    )?;
    if !verified.is_success() {
        if verified.status == 400 && verified.body.contains("could not be found") {
            return Err(format!(
                "Google can't see the robot's TXT record on {domain} yet; a new record can take a few minutes. Run this again then"
            ));
        }
        return Err(google_error(
            "verifying the domain",
            &verified.body,
            verified.status,
            file,
        ));
    }
    out.push(format!("verified {domain}: {robot} is an owner"));

    let added = http.send(&Request::new("PUT", sites_url).bearer(&token).empty_body())?;
    if !added.is_success() {
        return Err(google_error(
            "adding the property to the robot's Search Console",
            &added.body,
            added.status,
            file,
        ));
    }
    out.push(format!(
        "added {property} to {robot}'s Search Console; keep the TXT record, removing it takes the robot's access away"
    ));
    Ok(out)
}

/// The robot's Search Console list already has the property as its owner.
fn owns(http: &dyn Http, token: &str, property: &str) -> Result<bool, String> {
    let answer = http.send(&Request::get(google::SEARCH_CONSOLE).bearer(token))?;
    if !answer.is_success() {
        return Err(format!(
            "Search Console answered {} when asked for the robot's properties",
            answer.status
        ));
    }
    let sites: Sites = serde_json::from_str(&answer.body).unwrap_or_default();
    Ok(sites
        .entries
        .iter()
        .any(|e| e.site_url == property && e.permission_level == "siteOwner"))
}

fn google_error(doing: &str, body: &str, status: u16, file: &SiteFile) -> String {
    if google::is_service_disabled(body) {
        let project = file
            .google_cloud_project
            .as_deref()
            .unwrap_or("the site's Cloud project");
        return format!(
            "the Site Verification API is off in {project}; the owner turns it on (APIs & Services, Library, Site Verification API), then run this again"
        );
    }
    match google::error_message(body) {
        Some(message) => format!("Google answered {status} while {doing}: {message}"),
        None => format!("Google answered {status} while {doing}"),
    }
}

#[cfg(test)]
mod tests;
