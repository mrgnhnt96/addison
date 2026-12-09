//! The site file: `docs/marketing/promotion.md` in the website's repo.
//!
//! YAML front matter between two `---` lines holds what Addison set up (account
//! ids, paths, and the names of the midna secrets it uses); the markdown after
//! it is free notes. The schema is `reference/site-file.md` in the skill.

use std::fmt;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Deserializer};

/// Where the site file lives, relative to the website repo's root.
pub const PATH: &str = "docs/marketing/promotion.md";

/// The schema version this build reads and writes.
pub const VERSION: u32 = 1;

/// A value that isn't known yet. Allowed anywhere a string is, reported as pending.
pub const TODO: &str = "TODO";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteFile {
    pub addison: u32,
    pub site: String,
    pub kind: Kind,
    #[serde(default)]
    pub area: Option<String>,
    #[serde(default, deserialize_with = "opt_id")]
    pub google_cloud_project: Option<String>,
    /// The service account the site's Google login borrows to read analytics
    /// and Search Console; it has no key of its own.
    #[serde(default)]
    pub robot_account: Option<String>,
    #[serde(default)]
    pub analytics: Option<Analytics>,
    #[serde(default)]
    pub search_console: Option<String>,
    #[serde(default)]
    pub bing: Option<Bing>,
    #[serde(default)]
    pub listing: Option<Listing>,
    #[serde(default)]
    pub short_links: Option<String>,
    /// The weekly report's page, refreshed at the same link each week.
    #[serde(default)]
    pub report_page: Option<String>,
    #[serde(default)]
    pub secrets: Secrets,
    #[serde(default)]
    pub waiting_on_owner: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A business that serves an area, with a Google Business Profile
    LocalService,
    /// A product or tool with no local listing
    Product,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::LocalService => "local-service",
            Kind::Product => "product",
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Analytics {
    #[serde(deserialize_with = "id")]
    pub property: String,
    pub measurement_id: String,
    pub conversions: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bing {
    pub imported: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    #[serde(deserialize_with = "id")]
    pub profile: String,
    pub api_access: bool,
}

/// What each secret is for, mapped to its name in the midna secret store.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secrets {
    pub google: Option<String>,
    pub cloudflare: Option<String>,
    pub indexnow: Option<String>,
    pub bing_webmaster: Option<String>,
    pub pagespeed: Option<String>,
    pub business_profile: Option<String>,
}

impl Secrets {
    /// `(purpose, name)` for every secret the file names.
    pub fn named(&self) -> Vec<(&'static str, &str)> {
        [
            ("google", &self.google),
            ("cloudflare", &self.cloudflare),
            ("indexnow", &self.indexnow),
            ("bing_webmaster", &self.bing_webmaster),
            ("pagespeed", &self.pagespeed),
            ("business_profile", &self.business_profile),
        ]
        .into_iter()
        .filter_map(|(purpose, name)| name.as_deref().map(|n| (purpose, n)))
        .collect()
    }
}

/// Account ids are written bare in YAML, so accept a number as well as a string.
/// Business Profile ids can be longer than a u64.
fn id<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    struct IdVisitor;

    impl serde::de::Visitor<'_> for IdVisitor {
        type Value = String;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an id, as digits or text")
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<String, E> {
            Ok(v.to_owned())
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<String, E> {
            Ok(v.to_string())
        }

        fn visit_u128<E: serde::de::Error>(self, v: u128) -> Result<String, E> {
            Ok(v.to_string())
        }
    }

    d.deserialize_any(IdVisitor)
}

fn opt_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    id(d).map(Some)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The file is wrong: a job must not run on it.
    Error,
    /// Not set up yet: fine, and the list of what's left.
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    /// The field, such as `analytics.property`, or `line 12`.
    pub at: String,
    pub message: String,
}

impl Finding {
    pub fn error(at: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            level: Level::Error,
            at: at.into(),
            message: message.into(),
        }
    }

    pub fn pending(at: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            level: Level::Pending,
            at: at.into(),
            message: message.into(),
        }
    }
}

/// Parses and checks the text of a site file. `root` is the website repo, used
/// to look for the files the site file points at.
///
/// Returns the parsed file when the front matter matches the schema (it may
/// still have findings), and every finding either way.
pub fn check(text: &str, root: &Path) -> (Option<SiteFile>, Vec<Finding>) {
    let mut findings = scan_for_secret_values(text);
    let Some(front) = front_matter(text) else {
        findings.push(Finding::error(
            "line 1",
            "the file must start with YAML front matter between two `---` lines",
        ));
        return (None, findings);
    };
    let file: SiteFile = match serde_yaml_ng::from_str(front) {
        Ok(file) => file,
        Err(err) => {
            findings.push(yaml_error(&err));
            return (None, findings);
        }
    };
    findings.extend(validate(&file, root));
    (Some(file), findings)
}

/// The text between the opening `---` line and the next `---` line.
fn front_matter(text: &str) -> Option<&str> {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Some(&rest[..offset]);
        }
        offset += line.len();
    }
    None
}

fn yaml_error(err: &serde_yaml_ng::Error) -> Finding {
    static POSITION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r",? at line \d+ column \d+$").unwrap());
    let message = POSITION.replace(&err.to_string(), "").into_owned();
    match err.location() {
        // The front matter starts on the file's second line.
        Some(loc) => Finding::error(format!("line {}", loc.line() + 1), message),
        None => Finding::error("front matter", message),
    }
}

pub fn is_todo(value: &str) -> bool {
    value.trim() == TODO
}

fn validate(file: &SiteFile, root: &Path) -> Vec<Finding> {
    let mut out = Vec::new();

    if file.addison != VERSION {
        out.push(Finding::error(
            "addison",
            format!(
                "schema version {} is unknown; this addison reads version {VERSION}",
                file.addison
            ),
        ));
    }

    let host = match site_host(&file.site) {
        Ok(host) => Some(host),
        Err(message) => {
            out.push(Finding::error("site", message));
            None
        }
    };

    match (&file.area, file.kind) {
        (None, Kind::LocalService) => out.push(Finding::error(
            "area",
            "a local-service site needs the area it serves",
        )),
        (Some(area), _) if area.trim().is_empty() => {
            out.push(Finding::error("area", "empty; write the area or TODO"))
        }
        (Some(area), _) if is_todo(area) => out.push(Finding::pending("area", "TODO")),
        _ => {}
    }

    if let Some(project) = &file.google_cloud_project {
        static PROJECT: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]{4,28}[a-z0-9]$").unwrap());
        if is_todo(project) {
            out.push(Finding::pending("google_cloud_project", "TODO"));
        } else if !PROJECT.is_match(project) {
            out.push(Finding::error(
                "google_cloud_project",
                "not a Google Cloud project id (6-30 lowercase letters, digits and hyphens)",
            ));
        }
    }

    if let Some(robot) = &file.robot_account {
        check_robot_account(robot, file.google_cloud_project.as_deref(), &mut out);
    }

    if let Some(analytics) = &file.analytics {
        check_analytics(analytics, &mut out);
    }

    if let Some(sc) = &file.search_console {
        if is_todo(sc) {
            out.push(Finding::pending("search_console", "TODO"));
        } else if let Some(host) = &host
            && let Err(message) = check_search_console(sc, host)
        {
            out.push(Finding::error("search_console", message));
        }
    }

    if let Some(bing) = &file.bing
        && !bing.imported
    {
        out.push(Finding::pending(
            "bing.imported",
            "not imported into Bing Webmaster Tools yet",
        ));
    }

    if let Some(listing) = &file.listing {
        if file.kind == Kind::Product {
            out.push(Finding::error(
                "listing",
                "only a local-service site has a business listing",
            ));
        } else if is_todo(&listing.profile) {
            out.push(Finding::pending("listing.profile", "TODO"));
        }
        if !listing.api_access {
            out.push(Finding::pending(
                "listing.api_access",
                "no Business Profile API access yet",
            ));
        }
    }

    if let Some(path) = &file.short_links {
        check_repo_path("short_links", path, root, &mut out);
    }

    if let Some(page) = &file.report_page {
        if is_todo(page) {
            out.push(Finding::pending("report_page", "TODO"));
        } else if url::Url::parse(page).map_or(true, |u| u.scheme() != "https") {
            out.push(Finding::error(
                "report_page",
                "must be the report page's https address",
            ));
        }
    }

    for (purpose, name) in file.secrets.named() {
        if !is_secret_name(name) {
            out.push(Finding::error(
                format!("secrets.{purpose}"),
                "must be a secret's name in UPPER_SNAKE_CASE, never its value",
            ));
        }
    }

    for (i, item) in file.waiting_on_owner.iter().enumerate() {
        if item.trim().is_empty() {
            out.push(Finding::error(format!("waiting_on_owner[{i}]"), "empty"));
        }
    }

    out
}

/// A midna secret name as the site file writes it: UPPER_SNAKE_CASE.
pub fn is_secret_name(name: &str) -> bool {
    static SECRET_NAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9_]{1,63}$").unwrap());
    SECRET_NAME.is_match(name)
}

/// The site's host, if `site` is an https origin such as `https://example.com`.
pub fn site_host(site: &str) -> Result<String, String> {
    if is_todo(site) {
        return Err("the site's address is required, such as https://example.com".into());
    }
    let url = url::Url::parse(site).map_err(|e| format!("not a URL: {e}"))?;
    if url.scheme() != "https" {
        return Err("must start with https://".into());
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err(
            "must be the site's origin only, with no path, such as https://example.com".into(),
        );
    }
    if url.port().is_some() || !url.username().is_empty() {
        return Err("must be the site's origin only, with no port or user".into());
    }
    url.host_str()
        .map(str::to_owned)
        .ok_or_else(|| "has no host".into())
}

/// A service account's email: `<name>@<project>.iam.gserviceaccount.com`. When
/// `google_cloud_project` is known, the account must belong to that project.
fn check_robot_account(robot: &str, project: Option<&str>, out: &mut Vec<Finding>) {
    static ROBOT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[a-z][a-z0-9-]{4,28}[a-z0-9]@([a-z][a-z0-9-]{4,28}[a-z0-9])\.iam\.gserviceaccount\.com$")
            .unwrap()
    });
    if is_todo(robot) {
        out.push(Finding::pending("robot_account", "TODO"));
        return;
    }
    let Some(caps) = ROBOT.captures(robot) else {
        out.push(Finding::error(
            "robot_account",
            "not a service account email (<name>@<project>.iam.gserviceaccount.com)",
        ));
        return;
    };
    if let Some(project) = project.filter(|p| !is_todo(p))
        && &caps[1] != project
    {
        out.push(Finding::error(
            "robot_account",
            format!(
                "belongs to project {}, not google_cloud_project {project}",
                &caps[1]
            ),
        ));
    }
}

fn check_analytics(a: &Analytics, out: &mut Vec<Finding>) {
    static PROPERTY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{6,12}$").unwrap());
    static MEASUREMENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^G-[A-Z0-9]{6,12}$").unwrap());
    static EVENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9_]{0,39}$").unwrap());

    if is_todo(&a.property) {
        out.push(Finding::pending("analytics.property", "TODO"));
    } else if !PROPERTY.is_match(&a.property) {
        out.push(Finding::error(
            "analytics.property",
            "not a GA4 property id (digits only, such as 412345678)",
        ));
    }

    if is_todo(&a.measurement_id) {
        out.push(Finding::pending("analytics.measurement_id", "TODO"));
    } else if !MEASUREMENT.is_match(&a.measurement_id) {
        out.push(Finding::error(
            "analytics.measurement_id",
            "not a GA4 measurement id (G- then capitals and digits, such as G-AB12CD34EF)",
        ));
    }

    if a.conversions.is_empty() {
        out.push(Finding::error(
            "analytics.conversions",
            "name at least one key event, such as generate_lead",
        ));
    }
    for (i, event) in a.conversions.iter().enumerate() {
        let at = format!("analytics.conversions[{i}]");
        if !EVENT.is_match(event) {
            out.push(Finding::error(
                at,
                "not a GA4 event name (a letter, then up to 39 letters, digits or underscores)",
            ));
        } else if ["firebase_", "google_", "ga_"]
            .iter()
            .any(|p| event.starts_with(p))
        {
            out.push(Finding::error(
                at,
                "GA4 reserves names starting firebase_, google_ and ga_",
            ));
        }
    }
}

/// `sc-domain:example.com` for a domain property, or `https://example.com/`
/// for a URL-prefix one. Either must cover the site's host.
fn check_search_console(sc: &str, host: &str) -> Result<(), String> {
    if let Some(domain) = sc.strip_prefix("sc-domain:") {
        if domain.is_empty() || domain.contains('/') {
            return Err("a domain property is sc-domain: and a bare domain".into());
        }
        if host == domain || host.ends_with(&format!(".{domain}")) {
            return Ok(());
        }
        return Err(format!("{sc} doesn't cover the site's host, {host}"));
    }
    let url = url::Url::parse(sc).map_err(|_| {
        "must be sc-domain:<domain> or a URL prefix such as https://example.com/".to_string()
    })?;
    if !sc.ends_with('/') {
        return Err("a URL-prefix property ends with /".into());
    }
    if url.host_str() != Some(host) {
        return Err(format!("{sc} isn't on the site's host, {host}"));
    }
    Ok(())
}

/// A path in the website repo: relative, inside it, and there once the job that makes it has run.
fn check_repo_path(field: &str, path: &str, root: &Path, out: &mut Vec<Finding>) {
    if is_todo(path) {
        out.push(Finding::pending(field, "TODO"));
        return;
    }
    let p = Path::new(path);
    if p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        out.push(Finding::error(
            field,
            "must be a path inside the website repo, relative to its root",
        ));
        return;
    }
    if !root.join(p).is_file() {
        out.push(Finding::pending(
            field,
            format!("{path} isn't in the repo yet"),
        ));
    }
}

/// Values that are secrets whatever they're next to, and what each one is.
static SECRET_PATTERNS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (
            r"\[secret:[A-Za-z0-9_]+\]",
            "a masked midna secret; write the bare name, such as CLOUDFLARE_API_TOKEN",
        ),
        (r"-----BEGIN [A-Z ]*PRIVATE KEY-----", "a private key"),
        (r#""private_key(_id)?"\s*:"#, "a service-account key file"),
        (r"\bAIza[0-9A-Za-z_\-]{35}\b", "a Google API key"),
        (r"\bya29\.[0-9A-Za-z_\-]{20,}", "a Google access token"),
        (r"\b1//0[0-9A-Za-z_\-]{20,}", "a Google refresh token"),
        (r"\bsk-[A-Za-z0-9_\-]{20,}", "an API key"),
        (r"\b[sr]k_(live|test)_[A-Za-z0-9]{16,}", "a Stripe key"),
        (
            r"\b(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})",
            "a GitHub token",
        ),
        (r"\bxox[abposr]-[A-Za-z0-9\-]{10,}", "a Slack token"),
    ]
    .into_iter()
    .map(|(re, what)| (Regex::new(re).unwrap(), what))
    .collect()
});

/// A run long enough to be a token. It counts as one when it mixes capitals,
/// small letters and digits, as most API tokens do.
static LONG_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9_\-]{32,}").unwrap());

fn is_token_like(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_uppercase())
        && s.chars().any(|c| c.is_ascii_lowercase())
        && s.chars().any(|c| c.is_ascii_digit())
}

/// Finds anything in the file that looks like a secret's value rather than its
/// name. The finding gives the line and the kind of value, never the value.
pub fn scan_for_secret_values(text: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let at = format!("line {}", n + 1);
        let what = SECRET_PATTERNS
            .iter()
            .find(|(re, _)| re.is_match(line))
            .map(|(_, what)| *what)
            .or_else(|| {
                LONG_RUN
                    .find_iter(line)
                    .any(|m| is_token_like(m.as_str()))
                    .then_some("a token or key")
            });
        if let Some(what) = what {
            out.push(Finding::error(
                at,
                format!("looks like {what}; the site file holds secret names only"),
            ));
        }
    }
    out
}

/// `text` with anything that looks like a secret's value hidden, so a message
/// that quotes the file (a YAML error, say) never prints one.
pub fn redact(text: &str) -> String {
    let mut out = text.to_owned();
    for (re, _) in SECRET_PATTERNS.iter() {
        out = re.replace_all(&out, "‹hidden›").into_owned();
    }
    LONG_RUN
        .replace_all(&out, |c: &regex::Captures| {
            if is_token_like(&c[0]) {
                "‹hidden›".to_owned()
            } else {
                c[0].to_owned()
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests;
