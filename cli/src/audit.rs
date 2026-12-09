//! `addison audit`: fetches the live site the way a crawler does and lists
//! what's missing, ranked, each gap marked for Addison, beedle or the owner.
//!
//! It checks what a crawler can see (status, redirects, robots rules, the
//! sitemap, whether each page has a title, description, canonical address,
//! structured data and the analytics tag) and speed. Whether the words and
//! markup are any good is beedle-review's job: the report ends by handing it
//! the pages.

pub mod fetch;
pub mod page;
pub mod robots;
pub mod sitemap;
pub mod speed;

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::PathBuf;

use serde::Serialize;

use crate::site_file::{self, Kind};
use fetch::{Fetch, Followed, Hop, Live, Recorder, Replay};
use page::Page;
use robots::{Robots, Role};
use sitemap::Sitemap;
use speed::{Speed, Strategy};

#[derive(clap::Args)]
pub struct Args {
    /// The website repo's root; its site file gives the site, kind and analytics id
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// Audit this origin instead of the site file's, such as https://example.com
    #[arg(long)]
    pub site: Option<String>,
    /// What the site is for, when there's no site file
    #[arg(long, value_enum)]
    pub kind: Option<Kind>,
    /// The most pages to fetch from the sitemap
    #[arg(long, default_value_t = 30)]
    pub max_pages: usize,
    /// Leave out PageSpeed (it takes up to a minute per run)
    #[arg(long)]
    pub skip_speed: bool,
    /// Print the report as JSON
    #[arg(long)]
    pub json: bool,
    /// Answer every request from a directory written by --record, instead of the web
    #[arg(long, hide = true, conflicts_with = "record")]
    pub replay: Option<PathBuf>,
    /// Save every response to a directory, for tests to replay
    #[arg(long, hide = true)]
    pub record: Option<PathBuf>,
}

/// What the audit runs against.
#[derive(Debug, Clone)]
pub struct Target {
    /// The site's origin with no trailing slash: `https://example.com`.
    pub site: String,
    pub host: String,
    pub kind: Option<Kind>,
    /// The GA4 measurement id the site file records, when it's known.
    pub measurement_id: Option<String>,
    pub pagespeed_key: Option<String>,
    pub max_pages: usize,
    pub speed: bool,
    /// The site file's short links: path on the site, and the tagged address it forwards to.
    pub short_links: Vec<(String, String)>,
    /// Problems found before any fetch, such as an unreadable short-link list.
    pub notes: Vec<String>,
}

impl Target {
    fn home(&self) -> String {
        format!("{}/", self.site)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.site)
    }

    /// `/path` for an address on the site, the full address otherwise.
    fn short(&self, url: &str) -> String {
        match url.strip_prefix(&self.site) {
            Some(path) if path.starts_with('/') => path.to_owned(),
            _ => url.to_owned(),
        }
    }

    fn on_site(&self, url: &str) -> bool {
        url == self.site
            || url
                .strip_prefix(&self.site)
                .is_some_and(|p| p.starts_with('/'))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Keeps the site, or its main page, out of search.
    Critical,
    /// Hides pages or visits: something isn't indexed or isn't measured.
    High,
    Medium,
    Low,
}

/// Who acts on a gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[allow(clippy::enum_variant_names)]
pub enum Owner {
    /// The analytics tag, redirects, DNS and the accounts around the site.
    Addison,
    /// The pages, their markup, robots.txt and the sitemap.
    Beedle,
    /// A decision or an account only the owner can make.
    Owner,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Critical => "critical",
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
        })
    }
}

impl fmt::Display for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Owner::Addison => "addison",
            Owner::Beedle => "beedle",
            Owner::Owner => "owner",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub severity: Severity,
    pub owner: Owner,
    /// What was checked: `site`, `redirects`, `robots.txt`, `sitemap`, `pages`, `analytics`, `speed`.
    pub area: &'static str,
    pub message: String,
    /// The pages it applies to, as paths on the site.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct BotAccess {
    pub bot: &'static str,
    pub who: &'static str,
    pub role: Role,
    pub allowed: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub site: String,
    /// Most important first.
    pub gaps: Vec<Gap>,
    /// Whether robots.txt lets each crawler fetch the home page.
    pub bots: Vec<BotAccess>,
    pub redirects: Vec<Vec<Hop>>,
    pub sitemaps: Vec<String>,
    /// Every HTML page whose head was read.
    pub pages: Vec<String>,
    pub speed: Vec<Speed>,
    /// Facts worth knowing that aren't gaps, and checks that couldn't run.
    pub notes: Vec<String>,
}

impl Report {
    fn gap(
        &mut self,
        severity: Severity,
        owner: Owner,
        area: &'static str,
        message: impl Into<String>,
    ) {
        self.gaps.push(Gap {
            severity,
            owner,
            area,
            message: message.into(),
            pages: Vec::new(),
        });
    }

    fn gap_on(
        &mut self,
        severity: Severity,
        owner: Owner,
        area: &'static str,
        message: impl Into<String>,
        pages: Vec<String>,
    ) {
        if !pages.is_empty() {
            self.gaps.push(Gap {
                severity,
                owner,
                area,
                message: message.into(),
                pages,
            });
        }
    }
}

pub fn run(args: Args) -> u8 {
    let target = match target(&args) {
        Ok(t) => t,
        Err(why) => {
            eprintln!("addison: {}", site_file::redact(&why));
            return 1;
        }
    };

    let live;
    let replay;
    let fetch: &dyn Fetch = match &args.replay {
        Some(dir) => match Replay::open(dir) {
            Ok(r) => {
                replay = r;
                &replay
            }
            Err(why) => {
                eprintln!("addison: {why}");
                return 1;
            }
        },
        None => {
            live = Live::new();
            &live
        }
    };
    let recorder = match &args.record {
        Some(dir) => match Recorder::new(fetch, dir) {
            Ok(r) => Some(r),
            Err(why) => {
                eprintln!("addison: {why}");
                return 1;
            }
        },
        None => None,
    };

    let report = audit(
        recorder.as_ref().map_or(fetch, |r| r as &dyn Fetch),
        &target,
    );

    if let Some(recorder) = &recorder
        && let Err(why) = recorder.finish()
    {
        eprintln!("addison: {why}");
        return 1;
    }
    if args.json {
        let text = serde_json::to_string_pretty(&report).expect("serializable");
        println!("{}", site_file::redact(&text));
    } else {
        print!("{}", site_file::redact(&render(&report)));
    }
    0
}

/// The site to audit, from the flags and the site file.
fn target(args: &Args) -> Result<Target, String> {
    let path = args.dir.join(site_file::PATH);
    let file = match std::fs::read_to_string(&path) {
        Ok(text) => match site_file::check(&text, &args.dir) {
            (Some(file), _) => Some(file),
            (None, _) => {
                return Err(format!(
                    "{} has errors; run `addison check` and fix them first",
                    site_file::PATH
                ));
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("couldn't read {}: {e}", path.display())),
    };

    let site = match (&args.site, &file) {
        (Some(site), _) => site.clone(),
        (None, Some(file)) => file.site.clone(),
        (None, None) => {
            return Err(format!(
                "no site file at {}; pass --site https://<domain>, or run `addison init`",
                path.display()
            ));
        }
    };
    let host = site_file::site_host(&site).map_err(|why| format!("site {site}: {why}"))?;

    let measurement_id = file
        .as_ref()
        .and_then(|f| f.analytics.as_ref())
        .map(|a| a.measurement_id.clone())
        .filter(|id| !site_file::is_todo(id));
    // A key is only there when the audit runs under `midna secret exec`.
    let pagespeed_key = file
        .as_ref()
        .and_then(|f| f.secrets.pagespeed.as_deref())
        .filter(|_| args.replay.is_none())
        .and_then(|name| std::env::var(name).ok())
        .filter(|k| !k.is_empty());

    let mut notes = Vec::new();
    let short_links = match file.as_ref().and_then(|f| f.short_links.as_deref()) {
        Some(rel) if !site_file::is_todo(rel) => read_short_links(&args.dir.join(rel))
            .unwrap_or_else(|why| {
                notes.push(format!("short links not checked: {why}"));
                Vec::new()
            }),
        _ => Vec::new(),
    };

    Ok(Target {
        site: format!("https://{host}"),
        host,
        kind: args.kind.or(file.as_ref().map(|f| f.kind)),
        measurement_id,
        pagespeed_key,
        max_pages: args.max_pages,
        speed: !args.skip_speed,
        short_links,
        notes,
    })
}

/// The short-link list: a JSON object of path (`/go/ig`) to tagged address.
fn read_short_links(path: &std::path::Path) -> Result<Vec<(String, String)>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("couldn't read {}: {e}", path.display())),
    };
    let map: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&text).map_err(|e| {
            format!(
                "{} isn't a JSON object of path to address: {e}",
                path.display()
            )
        })?;
    Ok(map.into_iter().collect())
}

/// Runs every check against `target` and ranks what's missing.
pub fn audit(fetch: &dyn Fetch, target: &Target) -> Report {
    let mut report = Report {
        site: target.site.clone(),
        gaps: Vec::new(),
        bots: Vec::new(),
        redirects: Vec::new(),
        sitemaps: Vec::new(),
        pages: Vec::new(),
        speed: Vec::new(),
        notes: target.notes.clone(),
    };

    let home = fetch::follow(fetch, &target.home());
    if let Err(why) = &home.last {
        report.gap(
            Severity::Critical,
            Owner::Owner,
            "site",
            format!("{} doesn't answer: {why}", target.home()),
        );
        return report;
    }

    check_redirects(fetch, target, &mut report);
    let robots = check_robots(fetch, target, &mut report);
    let listed = check_sitemaps(fetch, target, &robots, &mut report);
    check_pages(fetch, target, &home, &listed, &robots, &mut report);
    check_short_links(fetch, target, &mut report);
    if target.speed {
        check_speed(fetch, target, &mut report);
    }

    report.gaps.sort_by_key(|g| g.severity);
    report
}

/// The other ways people type the address should all land on the site's origin.
fn check_redirects(fetch: &dyn Fetch, target: &Target, report: &mut Report) {
    let other = match target.host.strip_prefix("www.") {
        Some(apex) => apex.to_owned(),
        None => format!("www.{}", target.host),
    };
    let home = target.home();
    let variants = [
        (format!("http://{}/", target.host), true),
        (format!("http://{other}/"), false),
        (format!("https://{other}/"), false),
    ];
    for (url, is_plain_http) in variants {
        let chain = fetch::follow(fetch, &url);
        let end = chain.final_url().to_owned();
        let ok_end = end == home && chain.reply().is_some();
        if let Err(why) = &chain.last
            && chain.hops.len() == 1
        {
            if is_plain_http {
                report.gap(
                    Severity::High,
                    Owner::Addison,
                    "redirects",
                    format!(
                        "{url} doesn't answer ({why}); links and typed addresses without https fail"
                    ),
                );
            } else {
                report.gap(
                    Severity::Low,
                    Owner::Addison,
                    "redirects",
                    format!("{url} doesn't answer ({why}); people who type it get an error instead of the site"),
                );
            }
            report.redirects.push(chain.hops);
            continue;
        }
        if !ok_end {
            let (severity, why) = if is_plain_http {
                (
                    Severity::High,
                    "visitors and crawlers can stay on plain http",
                )
            } else {
                (
                    Severity::Medium,
                    "the same pages can be indexed under two addresses",
                )
            };
            report.gap(
                severity,
                Owner::Addison,
                "redirects",
                format!(
                    "{url} ends at {end} ({}), not {home}: {why}",
                    status_of(&chain)
                ),
            );
        } else {
            let redirects = chain.hops.len() - 1;
            if redirects > 1 {
                report.gap(
                    Severity::Low,
                    Owner::Addison,
                    "redirects",
                    format!("{url} takes {redirects} redirects to reach {home}; one is enough"),
                );
            }
            let temporary: Vec<_> = chain
                .hops
                .iter()
                .filter(|h| matches!(h.status, 302 | 303 | 307))
                .collect();
            if let Some(hop) = temporary.first() {
                report.gap(
                    Severity::Low,
                    Owner::Addison,
                    "redirects",
                    format!(
                        "{} redirects with {} (temporary); use 301 or 308 so search engines move to {home}",
                        hop.url, hop.status
                    ),
                );
            }
        }
        report.redirects.push(chain.hops);
    }
}

fn status_of(chain: &Followed) -> String {
    match &chain.last {
        Ok(r) => r.status.to_string(),
        Err(why) => why.clone(),
    }
}

fn check_robots(fetch: &dyn Fetch, target: &Target, report: &mut Report) -> Robots {
    let url = target.url("/robots.txt");
    let chain = fetch::follow(fetch, &url);
    let robots = match &chain.last {
        Err(why) => {
            report.gap(
                Severity::High,
                Owner::Addison,
                "robots.txt",
                format!("{url} doesn't answer ({why}); crawlers may hold off the whole site"),
            );
            Robots::default()
        }
        Ok(r) if r.status >= 500 => {
            report.gap(
                Severity::Critical,
                Owner::Addison,
                "robots.txt",
                format!(
                    "{url} answers {}; Google treats that as the whole site being off limits",
                    r.status
                ),
            );
            Robots::default()
        }
        Ok(r) if r.status >= 400 || r.is_redirect() => {
            report.gap(
                Severity::Low,
                Owner::Beedle,
                "robots.txt",
                format!("{url} answers {}: every crawler is let in, but nothing points them to the sitemap", r.status),
            );
            Robots::default()
        }
        Ok(r) if looks_like_html(&r.body) => {
            report.gap(
                Severity::Medium,
                Owner::Beedle,
                "robots.txt",
                format!("{url} serves an HTML page, not robots rules"),
            );
            Robots::default()
        }
        Ok(r) => {
            let robots = Robots::parse(&r.body);
            if robots.sitemaps.is_empty() {
                report.gap(
                    Severity::Low,
                    Owner::Beedle,
                    "robots.txt",
                    "robots.txt has no Sitemap: line",
                );
            }
            let elsewhere: Vec<_> = robots
                .sitemaps
                .iter()
                .filter(|s| !target.on_site(s))
                .cloned()
                .collect();
            report.gap_on(
                Severity::Medium,
                Owner::Beedle,
                "robots.txt",
                format!("robots.txt names sitemaps that aren't on {}", target.site),
                elsewhere,
            );
            robots
        }
    };

    for bot in robots::BOTS {
        report.bots.push(BotAccess {
            bot: bot.token,
            who: bot.who,
            role: bot.role,
            allowed: robots.allows(bot.token, "/"),
        });
    }
    let bots = &report.bots;
    let blocked = |role: Role| -> Vec<String> {
        bots.iter()
            .filter(|b| b.role == role && !b.allowed)
            .map(|b| b.bot.to_owned())
            .collect()
    };
    let search = blocked(Role::Search);
    let ai = blocked(Role::AiSearch);
    let training = blocked(Role::AiTraining);
    if !search.is_empty() {
        report.gap(
            Severity::Critical,
            Owner::Beedle,
            "robots.txt",
            format!("robots.txt blocks {} from the home page", search.join(", ")),
        );
    }
    if !ai.is_empty() {
        report.gap(
            Severity::High,
            Owner::Owner,
            "robots.txt",
            format!(
                "robots.txt blocks {}, so those assistants can't find or cite the site; if that isn't the owner's choice, beedle lets them in",
                ai.join(", ")
            ),
        );
    }
    if !training.is_empty() {
        report.notes.push(format!(
            "robots.txt blocks AI training crawlers ({}); that doesn't keep the site out of answers",
            training.join(", ")
        ));
    }
    robots
}

fn looks_like_html(body: &str) -> bool {
    let start: String = body
        .trim_start()
        .chars()
        .take(200)
        .collect::<String>()
        .to_lowercase();
    start.starts_with("<!doctype html") || start.starts_with("<html")
}

/// The most sitemap files read, an index's children included.
const MAX_SITEMAPS: usize = 10;

/// Reads the sitemaps robots.txt names, or `/sitemap.xml`, and returns the
/// pages they list.
fn check_sitemaps(
    fetch: &dyn Fetch,
    target: &Target,
    robots: &Robots,
    report: &mut Report,
) -> Vec<String> {
    let mut queue: Vec<String> = robots
        .sitemaps
        .iter()
        .filter(|s| target.on_site(s))
        .cloned()
        .collect();
    if queue.is_empty() {
        queue.push(target.url("/sitemap.xml"));
    }
    let mut pages = Vec::new();
    let mut read = 0;
    while let Some(url) = (!queue.is_empty()).then(|| queue.remove(0)) {
        if read == MAX_SITEMAPS {
            report
                .notes
                .push(format!("read only the first {MAX_SITEMAPS} sitemaps"));
            break;
        }
        read += 1;
        let chain = fetch::follow(fetch, &url);
        let Some(reply) = chain.reply().filter(|r| r.status == 200) else {
            report.gap(
                Severity::High,
                Owner::Beedle,
                "sitemap",
                format!(
                    "{url} answers {}, so crawlers get no list of pages",
                    status_of(&chain)
                ),
            );
            continue;
        };
        match Sitemap::parse(&reply.body) {
            Err(why) => report.gap(
                Severity::High,
                Owner::Beedle,
                "sitemap",
                format!("{url} isn't a sitemap: it {why}"),
            ),
            Ok(Sitemap::Index(children)) => {
                report.sitemaps.push(url.clone());
                queue.extend(children);
            }
            Ok(Sitemap::Pages(locs)) => {
                report.sitemaps.push(url.clone());
                if locs.is_empty() {
                    report.gap(
                        Severity::High,
                        Owner::Beedle,
                        "sitemap",
                        format!("{url} lists no pages"),
                    );
                }
                pages.extend(locs);
            }
        }
    }

    let (on, off): (Vec<String>, Vec<String>) = pages.into_iter().partition(|p| target.on_site(p));
    report.gap_on(
        Severity::Medium,
        Owner::Beedle,
        "sitemap",
        format!(
            "the sitemap lists addresses that aren't on {}; crawlers skip them",
            target.site
        ),
        off,
    );
    if !report.sitemaps.is_empty() && !on.iter().any(|p| *p == target.home()) {
        report.gap(
            Severity::Low,
            Owner::Beedle,
            "sitemap",
            "the sitemap doesn't list the home page",
        );
    }
    let mut unique = Vec::new();
    for page in on {
        if !unique.contains(&page) {
            unique.push(page);
        }
    }
    unique
}

/// Pages that fail one check, gathered so each check makes one gap.
#[derive(Default)]
struct PageGaps {
    noindex: Vec<String>,
    blocked: Vec<String>,
    redirecting: Vec<String>,
    broken: Vec<String>,
    unreachable: Vec<String>,
    no_title: Vec<String>,
    no_description: Vec<String>,
    no_canonical: Vec<String>,
    other_canonical: Vec<String>,
    bad_json_ld: Vec<String>,
    no_tag: Vec<String>,
    wrong_tag: Vec<String>,
    tag_manager_only: Vec<String>,
}

fn check_pages(
    fetch: &dyn Fetch,
    target: &Target,
    home: &Followed,
    listed: &[String],
    robots: &Robots,
    report: &mut Report,
) {
    let mut gaps = PageGaps::default();
    let mut parsed: Vec<Page> = Vec::new();
    let mut found_ids: Vec<String> = Vec::new();

    // The home page, after its redirects.
    let home_url = target.home();
    let home_end = home.final_url().to_owned();
    if !target.on_site(&home_end) {
        report.gap(
            Severity::Critical,
            Owner::Addison,
            "site",
            format!("{home_url} redirects to {home_end}, off the site"),
        );
    }
    match home.reply() {
        Some(r) if r.status == 200 => {
            if let Some(page) = read_page(target, &home_end, r, robots, &mut gaps) {
                found_ids.extend(page.ga4.iter().cloned());
                parsed.push(page);
                report.pages.push(home_end.clone());
            }
        }
        _ => report.gap(
            Severity::Critical,
            Owner::Addison,
            "site",
            format!("{home_url} answers {}", status_of(home)),
        ),
    }

    let others: Vec<&String> = listed
        .iter()
        .filter(|p| **p != home_url && **p != home_end)
        .collect();
    let limit = target.max_pages.saturating_sub(1);
    if others.len() > limit {
        report.notes.push(format!(
            "read {limit} of the sitemap's {} other pages; raise --max-pages to read more",
            others.len()
        ));
    }
    for url in others.into_iter().take(limit) {
        let path = target.short(url);
        match fetch.get(url) {
            Err(_) => gaps.unreachable.push(path),
            Ok(r) if r.is_redirect() => gaps.redirecting.push(path),
            Ok(r) if r.status != 200 => gaps.broken.push(format!("{path} ({})", r.status)),
            Ok(r) => {
                if let Some(page) = read_page(target, url, &r, robots, &mut gaps) {
                    for id in &page.ga4 {
                        if !found_ids.contains(id) {
                            found_ids.push(id.clone());
                        }
                    }
                    parsed.push(page);
                    report.pages.push(url.clone());
                }
            }
        }
    }

    let home_path = target.short(&home_end);
    let noindex_severity = if gaps.noindex.contains(&home_path) {
        Severity::Critical
    } else {
        Severity::High
    };
    use Owner::{Addison, Beedle};
    use Severity::{High, Low, Medium};
    report.gap_on(
        noindex_severity,
        Beedle,
        "pages",
        "kept out of search by noindex",
        gaps.noindex,
    );
    report.gap_on(
        High,
        Beedle,
        "pages",
        "listed in the sitemap but robots.txt blocks Googlebot",
        gaps.blocked,
    );
    report.gap_on(
        High,
        Beedle,
        "sitemap",
        "the sitemap lists pages that don't load",
        gaps.broken,
    );
    report.gap_on(
        Medium,
        Addison,
        "pages",
        "listed in the sitemap but didn't answer",
        gaps.unreachable,
    );
    report.gap_on(
        Medium,
        Beedle,
        "sitemap",
        "the sitemap lists addresses that redirect; list where they end instead",
        gaps.redirecting,
    );
    report.gap_on(Medium, Beedle, "pages", "no <title>", gaps.no_title);
    report.gap_on(
        Medium,
        Beedle,
        "pages",
        "no meta description",
        gaps.no_description,
    );
    report.gap_on(
        Medium,
        Beedle,
        "pages",
        "canonical address points to another page",
        gaps.other_canonical,
    );
    report.gap_on(
        Low,
        Beedle,
        "pages",
        "no canonical address",
        gaps.no_canonical,
    );
    report.gap_on(
        Medium,
        Beedle,
        "pages",
        "structured data (JSON-LD) that isn't valid JSON",
        gaps.bad_json_ld,
    );

    // A page left untagged on purpose (a legal page) matters less than the
    // home page or the whole site going uncounted.
    let tag_severity =
        if gaps.no_tag.contains(&home_path) || gaps.no_tag.len() == report.pages.len() {
            High
        } else {
            Low
        };
    let untagged = if tag_severity == High {
        "visits here aren't counted"
    } else {
        "visits that start here aren't counted; fine if they're left out on purpose"
    };
    match &target.measurement_id {
        Some(id) => {
            report.gap_on(
                tag_severity,
                Addison,
                "analytics",
                format!("no analytics tag for {id}; {untagged}"),
                gaps.no_tag,
            );
            report.gap_on(
                High,
                Addison,
                "analytics",
                format!("the analytics tag isn't the site file's {id}"),
                gaps.wrong_tag,
            );
        }
        None => {
            report.gap_on(
                tag_severity,
                Addison,
                "analytics",
                format!("no analytics tag; {untagged}"),
                gaps.no_tag,
            );
            if let Some(id) = found_ids.first() {
                report.gap(
                    Low,
                    Addison,
                    "analytics",
                    format!("pages load {id}, but the site file has no analytics.measurement_id to check it against"),
                );
            }
        }
    }
    if !gaps.tag_manager_only.is_empty() {
        report.notes.push(format!(
            "these pages load Google Tag Manager but no GA4 tag in their HTML; check the container sends to GA4: {}",
            gaps.tag_manager_only.join(", ")
        ));
    }

    if !parsed.is_empty() {
        if target.kind == Some(Kind::LocalService) && !parsed.iter().any(Page::has_local_business) {
            report.gap(
                Medium,
                Beedle,
                "pages",
                "no page has LocalBusiness structured data, which search and maps match the listing against",
            );
        } else if parsed
            .iter()
            .all(|p| p.types.is_empty() && p.bad_json_ld.is_empty())
        {
            report.gap(
                Low,
                Beedle,
                "pages",
                "no page has structured data (JSON-LD)",
            );
        }
    }
}

/// Checks one page that answered 200, filing its gaps. `None` when it isn't HTML.
fn read_page(
    target: &Target,
    url: &str,
    reply: &fetch::Reply,
    robots: &Robots,
    gaps: &mut PageGaps,
) -> Option<Page> {
    let is_html = reply
        .header("content-type")
        .is_none_or(|t| t.contains("html"));
    if !is_html {
        return None;
    }
    let path = target.short(url);
    let page = Page::parse(&reply.body);

    if page.noindex || reply.header("x-robots-tag").is_some_and(page::has_noindex) {
        gaps.noindex.push(path.clone());
    }
    let robots_path = url::Url::parse(url).map_or("/".to_owned(), |u| match u.query() {
        Some(q) => format!("{}?{q}", u.path()),
        None => u.path().to_owned(),
    });
    if !robots.allows("Googlebot", &robots_path) {
        gaps.blocked.push(path.clone());
    }
    if page.title.is_none() {
        gaps.no_title.push(path.clone());
    }
    if page.description.is_none() {
        gaps.no_description.push(path.clone());
    }
    match &page.canonical {
        None => gaps.no_canonical.push(path.clone()),
        Some(canonical) => {
            let resolved = url::Url::parse(url)
                .and_then(|base| base.join(canonical))
                .map(|u| u.to_string())
                .unwrap_or_else(|_| canonical.clone());
            if resolved != url {
                gaps.other_canonical
                    .push(format!("{path} → {}", target.short(&resolved)));
            }
        }
    }
    if !page.bad_json_ld.is_empty() {
        gaps.bad_json_ld.push(path.clone());
    }
    match (&target.measurement_id, page.ga4.is_empty()) {
        (_, true) if !page.gtm.is_empty() => gaps.tag_manager_only.push(path),
        (_, true) => gaps.no_tag.push(path),
        (Some(id), false) if !page.ga4.contains(id) => gaps
            .wrong_tag
            .push(format!("{path} ({})", page.ga4.join(", "))),
        _ => {}
    }
    Some(page)
}

/// Each short link must forward to the address the list gives, and that
/// address must carry the tags that name its source.
fn check_short_links(fetch: &dyn Fetch, target: &Target, report: &mut Report) {
    let mut dead = Vec::new();
    let mut elsewhere = Vec::new();
    let mut untagged = Vec::new();
    for (path, listed) in &target.short_links {
        let tagged = url::Url::parse(listed).is_ok_and(|u| {
            let keys: Vec<_> = u.query_pairs().map(|(k, _)| k.into_owned()).collect();
            keys.iter().any(|k| k == "utm_source") && keys.iter().any(|k| k == "utm_medium")
        });
        if !tagged {
            untagged.push(path.clone());
        }
        match fetch.get(&target.url(path)) {
            Ok(r) if r.is_redirect() => {
                let to = r.header("location").unwrap_or("");
                let resolved = url::Url::parse(&target.url(path))
                    .and_then(|base| base.join(to))
                    .map(|u| u.to_string())
                    .unwrap_or_else(|_| to.to_owned());
                if resolved != *listed {
                    elsewhere.push(format!("{path} → {resolved}"));
                }
            }
            Ok(r) => dead.push(format!("{path} ({})", r.status)),
            Err(_) => dead.push(format!("{path} (no answer)")),
        }
    }
    use Owner::Addison;
    use Severity::{High, Medium};
    report.gap_on(
        High,
        Addison,
        "short links",
        "short links that don't forward; printed codes and bio links pointing here fail",
        dead,
    );
    report.gap_on(
        Medium,
        Addison,
        "short links",
        "short links that forward somewhere other than the list says; deploy the list",
        elsewhere,
    );
    report.gap_on(Medium, Addison, "short links", "short links whose address has no utm_source and utm_medium, so their visits aren't credited", untagged);
}

fn check_speed(fetch: &dyn Fetch, target: &Target, report: &mut Report) {
    let page = target.home();
    for strategy in [Strategy::Mobile, Strategy::Desktop] {
        let url = speed::request(&page, strategy, target.pagespeed_key.as_deref());
        let result = fetch
            .get(&url)
            .and_then(|r| speed::parse(strategy, r.status, &r.body));
        match result {
            Err(why) => {
                let why = match &target.pagespeed_key {
                    Some(key) => why.replace(key.as_str(), "‹hidden›"),
                    None => why,
                };
                report.notes.push(format!(
                    "{} speed not checked: {}. Rerun later, or name a pagespeed key in the site file and run under midna secret exec",
                    strategy.label(),
                    why.trim_end_matches('.')
                ))
            }
            Ok(s) => {
                let severity = match (strategy, s.score) {
                    (Strategy::Mobile, 0..50) => Some(Severity::High),
                    (Strategy::Mobile, 50..90) | (Strategy::Desktop, 0..50) => {
                        Some(Severity::Medium)
                    }
                    (Strategy::Desktop, 50..90) => Some(Severity::Low),
                    _ => None,
                };
                if let Some(severity) = severity {
                    report.gap(
                        severity,
                        Owner::Beedle,
                        "speed",
                        format!(
                            "{} speed scores {} of 100 on {page}: {}",
                            strategy.label(),
                            s.score,
                            s.summary()
                        ),
                    );
                }
                report.speed.push(s);
            }
        }
    }
}

/// The report as text.
pub fn render(report: &Report) -> String {
    let mut out = format!("addison audit of {}\n", report.site);
    if report.gaps.is_empty() {
        out += "\nno gaps found\n";
    } else {
        out += "\ngaps, most important first:\n";
        for (i, gap) in report.gaps.iter().enumerate() {
            out += &format!(
                "{:>3}. {:<8} {:<7} {}: {}\n",
                i + 1,
                gap.severity.to_string(),
                gap.owner.to_string(),
                gap.area,
                gap.message
            );
            if !gap.pages.is_empty() {
                out += &format!("{:22}{}\n", "", gap.pages.join(", "));
            }
        }
    }

    if !report.bots.is_empty() {
        out += "\ncrawlers robots.txt lets in:\n";
        for b in &report.bots {
            let role = match b.role {
                Role::Search => "search",
                Role::AiSearch => "AI answers",
                Role::AiTraining => "AI training",
            };
            out += &format!(
                "  {:<8} {:<18} {:<12} {}\n",
                if b.allowed { "allowed" } else { "blocked" },
                b.bot,
                role,
                b.who
            );
        }
    }
    if !report.speed.is_empty() {
        let lines: Vec<String> = report.speed.iter().map(Speed::summary).collect();
        out += &format!("\nspeed: {}\n", lines.join("; "));
    }
    if !report.notes.is_empty() {
        out += "\nnotes:\n";
        for note in &report.notes {
            out += &format!("  - {note}\n");
        }
    }
    out += &format!(
        "\nread {} page(s), {} sitemap(s), robots.txt and {} redirect chain(s)\n",
        report.pages.len(),
        report.sitemaps.len(),
        report.redirects.len()
    );
    if !report.pages.is_empty() {
        out += "wording and page checks are beedle-review's: run it on\n";
        for page in &report.pages {
            out += &format!("  {page}\n");
        }
    }
    out
}
