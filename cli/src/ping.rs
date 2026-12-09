//! `addison ping`, after every release: submits the sitemap to Search Console
//! as the site's robot account, and tells IndexNow (Bing and the engines that
//! share its notices) about addresses that are new, changed or gone.
//!
//! What IndexNow was last told is kept in the website repo, in
//! [`STATE`], so a second run sends nothing until the sitemap changes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::google;
use crate::http::{Http, Live, Request};
use crate::job::{self, Env};
use crate::site_file::{self, SiteFile, redact};

/// What IndexNow was last sent, relative to the website repo's root.
pub const STATE: &str = "docs/marketing/indexnow-sent.json";

pub const INDEXNOW: &str = "https://api.indexnow.org/indexnow";

/// IndexNow takes at most this many addresses in one notice.
const BATCH: usize = 10_000;

const SEARCH_CONSOLE: &str = "https://www.googleapis.com/webmasters/v3/sites";

#[derive(clap::Args)]
pub struct Args {
    /// The website repo's root
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// Send this address to IndexNow whether or not it changed. Repeat for more
    #[arg(long = "url", value_name = "URL")]
    pub urls: Vec<String>,
    /// Send every address in the sitemap to IndexNow, not only new and changed ones
    #[arg(long, conflicts_with = "urls")]
    pub all: bool,
    /// Leave out the Search Console sitemap submission
    #[arg(long)]
    pub skip_google: bool,
    /// Leave out IndexNow
    #[arg(long)]
    pub skip_indexnow: bool,
    /// Say what would be sent without sending it. Needs no secrets
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(args: Args) -> u8 {
    let file = match job::load(&args.dir) {
        Ok(file) => file,
        Err(why) => {
            eprintln!("addison: {}", redact(&why));
            return 1;
        }
    };
    let outcome = ping(&Live::new(), &job::process_env, &file, &args.dir, &args);
    for line in &outcome.lines {
        println!("{}", redact(line));
    }
    u8::from(outcome.failed)
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub lines: Vec<String>,
    pub failed: bool,
}

enum Step {
    Done(Vec<String>),
    Skipped(String),
    Failed(String),
}

pub fn ping(http: &dyn Http, env: Env, file: &SiteFile, dir: &Path, args: &Args) -> Outcome {
    let mut out = Outcome::default();
    let site = match Site::new(file) {
        Ok(site) => site,
        Err(why) => {
            out.lines.push(why);
            out.failed = true;
            return out;
        }
    };

    // The secrets this run needs, so a missing one's hint names them all.
    let google_secret = file.secrets.google.as_deref().filter(|_| !args.skip_google);
    let indexnow_secret = file
        .secrets
        .indexnow
        .as_deref()
        .filter(|_| !args.skip_indexnow);
    let needed: Vec<&str> = [google_secret, indexnow_secret]
        .into_iter()
        .flatten()
        .collect();
    let secret = |name: &str| job::secret(env, name, &needed, "addison ping --dir .");
    // A missing secret stops the run before anything is sent, so a run is
    // never left half done. A dry run sends nothing and needs none.
    if !args.dry_run
        && let Some(Err(why)) = needed.iter().map(|n| secret(n)).find(Result::is_err)
    {
        out.lines.push(why);
        out.failed = true;
        return out;
    }

    let mut report = |label: &str, step: Step| match step {
        Step::Done(lines) => {
            let mut lines = lines.into_iter();
            if let Some(first) = lines.next() {
                out.lines.push(format!("{label}: {first}"));
            }
            out.lines.extend(lines.map(|l| format!("  {l}")));
        }
        Step::Skipped(why) => out.lines.push(format!("{label}: skipped, {why}")),
        Step::Failed(why) => {
            out.lines.push(format!("{label}: failed, {why}"));
            out.failed = true;
        }
    };

    if !args.skip_google {
        let step = match google_secret {
            None => Step::Skipped("the site file names no Google login (secrets.google)".into()),
            Some(name) => submit_sitemap(http, file, &site, args.dry_run, || secret(name)),
        };
        report("Search Console", step);
    }
    if !args.skip_indexnow {
        let step = match indexnow_secret {
            None => Step::Skipped("the site file names no IndexNow key (secrets.indexnow)".into()),
            Some(name) => send_indexnow(http, &site, dir, args, || secret(name)),
        };
        report("IndexNow", step);
    }
    out
}

/// The site's origin, host and sitemap address.
struct Site {
    origin: url::Url,
    host: String,
    sitemap: String,
}

impl Site {
    fn new(file: &SiteFile) -> Result<Self, String> {
        let host = site_file::site_host(&file.site)?;
        let origin = url::Url::parse(&file.site).map_err(|e| e.to_string())?;
        let sitemap = origin
            .join("/sitemap.xml")
            .map_err(|e| e.to_string())?
            .into();
        Ok(Self {
            origin,
            host,
            sitemap,
        })
    }

    fn owns(&self, address: &str) -> bool {
        url::Url::parse(address).is_ok_and(|u| {
            u.scheme() == self.origin.scheme() && u.host_str() == Some(self.host.as_str())
        })
    }
}

// ---------- Search Console ----------

fn submit_sitemap(
    http: &dyn Http,
    file: &SiteFile,
    site: &Site,
    dry_run: bool,
    adc: impl FnOnce() -> Result<String, String>,
) -> Step {
    let Some(property) = file
        .search_console
        .as_deref()
        .filter(|p| p.trim() != site_file::TODO)
    else {
        return Step::Skipped("no Search Console property in the site file yet".into());
    };
    if dry_run {
        return Step::Done(vec![format!(
            "would submit {} to {property} (dry run)",
            site.sitemap
        )]);
    }
    let adc = match adc() {
        Ok(adc) => adc,
        Err(why) => return Step::Failed(why),
    };
    let token = match google::robot_token(http, &adc, google::WEBMASTERS) {
        Ok(token) => token,
        Err(why) => return Step::Failed(why),
    };
    let url = format!(
        "{SEARCH_CONSOLE}/{}/sitemaps/{}",
        encode(property),
        encode(&site.sitemap)
    );
    let response = match http.send(&Request::new("PUT", url).bearer(&token).empty_body()) {
        Ok(response) => response,
        Err(why) => return Step::Failed(why),
    };
    let robot = file.robot_account.as_deref().unwrap_or("the robot account");
    match response.status {
        200..=299 => Step::Done(vec![format!("submitted {} to {property}", site.sitemap)]),
        403 => Step::Failed(format!(
            "{robot} can't submit sitemaps for {property}; the owner adds it in Search Console (Settings, Users and permissions) as a Full user"
        )),
        404 => Step::Failed(format!(
            "Search Console has no property {property} that {robot} can see"
        )),
        status => Step::Failed(format!(
            "Search Console answered {status} to the sitemap submission"
        )),
    }
}

/// Percent-encodes a whole path segment, `:` and `/` included.
fn encode(segment: &str) -> String {
    url::form_urlencoded::byte_serialize(segment.as_bytes()).collect()
}

// ---------- IndexNow ----------

/// What `addison ping` last sent to IndexNow: each address and the sitemap
/// `lastmod` it had then (empty when the sitemap gave none).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub sent: BTreeMap<String, String>,
}

const ABOUT: &str = "Written by addison ping: each address sent to IndexNow, with the sitemap lastmod it had then. The next ping sends only addresses that are new, changed or gone since. Commit it with the site.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub url: String,
    pub lastmod: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    New,
    Changed,
    Gone,
    Asked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub url: String,
    pub why: Why,
}

fn send_indexnow(
    http: &dyn Http,
    site: &Site,
    dir: &Path,
    args: &Args,
    key: impl FnOnce() -> Result<String, String>,
) -> Step {
    match try_send_indexnow(http, site, dir, args, key) {
        Ok(step) => step,
        Err(why) => Step::Failed(why),
    }
}

fn try_send_indexnow(
    http: &dyn Http,
    site: &Site,
    dir: &Path,
    args: &Args,
    key: impl FnOnce() -> Result<String, String>,
) -> Result<Step, String> {
    let (entries, elsewhere) = sitemap_entries(http, site)?;
    if entries.is_empty() {
        return Err(format!(
            "{} lists no addresses on {}; sending nothing",
            site.sitemap, site.host
        ));
    }
    let state_path = dir.join(STATE);
    let mut state = read_state(&state_path)?;

    let changes = if !args.urls.is_empty() {
        if let Some(stranger) = args.urls.iter().find(|u| !site.owns(u)) {
            return Err(format!(
                "{stranger} isn't on {}; IndexNow only takes the site's own addresses",
                site.origin
            ));
        }
        args.urls
            .iter()
            .map(|url| Change {
                url: url.clone(),
                why: Why::Asked,
            })
            .collect()
    } else if args.all {
        entries
            .iter()
            .map(|e| Change {
                url: e.url.clone(),
                why: Why::Asked,
            })
            .collect()
    } else {
        changes(&entries, &state)
    };

    let mut lines = Vec::new();
    if changes.is_empty() {
        lines.push("nothing new, changed or gone since the last ping".into());
        return Ok(Step::Done(lines));
    }
    let listed = changes
        .iter()
        .map(|c| format!("{} ({})", c.url, why_word(c.why)));

    if args.dry_run {
        lines.push(format!(
            "would send {} address(es) (dry run)",
            changes.len()
        ));
        lines.extend(listed);
        return Ok(Step::Done(lines));
    }

    let key = key()?;
    check_key(&key)?;
    let key_location = site
        .origin
        .join(&format!("/{key}.txt"))
        .map_err(|e| e.to_string())?
        .to_string();
    check_key_file(http, &key_location, &key)?;

    let mut accepted_pending = false;
    for batch in changes.chunks(BATCH) {
        let urls: Vec<&str> = batch.iter().map(|c| c.url.as_str()).collect();
        let response = http.send(&Request::new("POST", INDEXNOW).json(&json!({
            "host": site.host,
            "key": key,
            "keyLocation": key_location,
            "urlList": urls,
        })))?;
        match response.status {
            200 => {}
            202 => accepted_pending = true,
            400 => return Err("IndexNow said the notice was malformed (400)".into()),
            403 => {
                return Err(
                    "IndexNow says the key isn't valid for this site (403); check the key file matches INDEXNOW_KEY".into(),
                );
            }
            422 => {
                return Err(
                    "IndexNow says an address isn't on the site or the key doesn't match it (422)"
                        .into(),
                );
            }
            429 => return Err("IndexNow says too many notices; try again later (429)".into()),
            status => return Err(format!("IndexNow answered {status}")),
        }
    }

    record(&mut state, &entries, &changes);
    write_state(&state_path, &state)?;

    lines.push(format!(
        "sent {} address(es){}",
        changes.len(),
        if accepted_pending {
            "; IndexNow accepted them and is still checking the key"
        } else {
            ""
        }
    ));
    lines.extend(listed);
    if elsewhere > 0 {
        lines.push(format!(
            "left out {elsewhere} sitemap address(es) not on {}",
            site.host
        ));
    }
    lines.push(format!("updated {STATE}; commit it with the site"));
    Ok(Step::Done(lines))
}

fn why_word(why: Why) -> &'static str {
    match why {
        Why::New => "new",
        Why::Changed => "changed",
        Why::Gone => "gone",
        Why::Asked => "asked",
    }
}

/// Addresses that are new or changed since `state`, then those it has that
/// the sitemap no longer lists, which IndexNow is told about too.
pub fn changes(entries: &[Entry], state: &State) -> Vec<Change> {
    let mut out: Vec<Change> = entries
        .iter()
        .filter_map(|e| {
            let lastmod = e.lastmod.as_deref().unwrap_or("");
            let why = match state.sent.get(&e.url) {
                None => Why::New,
                Some(sent) if sent != lastmod => Why::Changed,
                Some(_) => return None,
            };
            Some(Change {
                url: e.url.clone(),
                why,
            })
        })
        .collect();
    out.extend(
        state
            .sent
            .keys()
            .filter(|url| !entries.iter().any(|e| &e.url == *url))
            .map(|url| Change {
                url: url.clone(),
                why: Why::Gone,
            }),
    );
    out
}

/// Notes what was just sent: each sent address the sitemap lists, at its
/// lastmod; a gone one is dropped.
pub fn record(state: &mut State, entries: &[Entry], sent: &[Change]) {
    for change in sent {
        if change.why == Why::Gone {
            state.sent.remove(&change.url);
        } else if let Some(entry) = entries.iter().find(|e| e.url == change.url) {
            state
                .sent
                .insert(entry.url.clone(), entry.lastmod.clone().unwrap_or_default());
        }
    }
}

fn read_state(path: &Path) -> Result<State, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("couldn't read {STATE}: {e}; fix or delete it")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(format!("couldn't read {STATE}: {e}")),
    }
}

fn write_state(path: &Path, state: &State) -> Result<(), String> {
    let state = State {
        about: ABOUT.into(),
        sent: state.sent.clone(),
    };
    let mut text = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
    text.push('\n');
    std::fs::write(path, text).map_err(|e| format!("couldn't write {STATE}: {e}"))
}

/// IndexNow keys are 8 to 128 letters, digits and dashes.
fn check_key(key: &str) -> Result<(), String> {
    static KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9-]{8,128}$").unwrap());
    if KEY.is_match(key) {
        Ok(())
    } else {
        Err("the IndexNow key must be 8 to 128 letters, digits and dashes".into())
    }
}

/// The site must serve the key at `/<key>.txt`, or IndexNow ignores the notice.
fn check_key_file(http: &dyn Http, location: &str, key: &str) -> Result<(), String> {
    let response = http.send(&Request::get(location))?;
    if response.status != 200 {
        return Err(format!(
            "the site answers {} for its IndexNow key file; it must serve the key at /<key>.txt before notices are sent",
            response.status
        ));
    }
    if response.body.trim() != key {
        return Err(
            "the site's IndexNow key file doesn't hold the same key as the secret; make them match"
                .into(),
        );
    }
    Ok(())
}

// ---------- Sitemap ----------

/// Every address in the site's sitemap (following one level of sitemap
/// index) that's on the site, and how many were left out for being elsewhere.
fn sitemap_entries(http: &dyn Http, site: &Site) -> Result<(Vec<Entry>, usize), String> {
    let root = fetch(http, &site.sitemap)?;
    let mut entries = Vec::new();
    match parse_sitemap(&root) {
        Sitemap::Urls(urls) => entries.extend(urls),
        Sitemap::Index(children) => {
            for child in children {
                if !site.owns(&child) {
                    continue;
                }
                match parse_sitemap(&fetch(http, &child)?) {
                    Sitemap::Urls(urls) => entries.extend(urls),
                    Sitemap::Index(_) => {
                        return Err(format!(
                            "{child} is a sitemap index inside an index; only one level is followed"
                        ));
                    }
                }
            }
        }
    }
    let listed = entries.len();
    entries.retain(|e| site.owns(&e.url));
    let elsewhere = listed - entries.len();
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert(e.url.clone()));
    Ok((entries, elsewhere))
}

fn fetch(http: &dyn Http, url: &str) -> Result<String, String> {
    let response = http.send(&Request::get(url))?;
    if response.status != 200 {
        return Err(format!("{url} answered {}", response.status));
    }
    Ok(response.body)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Sitemap {
    Urls(Vec<Entry>),
    Index(Vec<String>),
}

pub fn parse_sitemap(xml: &str) -> Sitemap {
    static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<url>(.*?)</url>").unwrap());
    static CHILD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<sitemap>(.*?)</sitemap>").unwrap());
    static LOC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<loc>(.*?)</loc>").unwrap());
    static LASTMOD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<lastmod>(.*?)</lastmod>").unwrap());

    let tag = |re: &Regex, block: &str| re.captures(block).map(|c| unescape(c[1].trim()));
    if xml.contains("<sitemapindex") {
        return Sitemap::Index(
            CHILD
                .captures_iter(xml)
                .filter_map(|c| tag(&LOC, &c[1]))
                .collect(),
        );
    }
    Sitemap::Urls(
        URL.captures_iter(xml)
            .filter_map(|c| {
                Some(Entry {
                    url: tag(&LOC, &c[1])?,
                    lastmod: tag(&LASTMOD, &c[1]),
                })
            })
            .collect(),
    )
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests;
