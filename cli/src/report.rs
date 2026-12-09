//! `addison report`, every week: reads the analytics and Search Console APIs as
//! the site's robot account, with read-only scopes, and prints one JSON report:
//! visits by source and channel, the key events by source, and the Google
//! searches that showed the site, each against the week before.
//!
//! The skill turns the JSON into the weekly report page. Nothing here writes
//! to the website repo.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ai_check;
use crate::google;
use crate::http::{Http, Live, Request};
use crate::job::{self, Env};
use crate::site_file::{self, SiteFile, is_todo, redact};

/// The channel group the console setup adds for printed codes and AI
/// assistants (reference/chrome-setup.md). The report finds it by this name.
pub const CHANNEL_GROUP: &str = "Addison sources";

/// Analytics' own channels, used until the site has [`CHANNEL_GROUP`].
const DEFAULT_CHANNELS: &str = "Default channel group";

const ANALYTICS_DATA: &str = "https://analyticsdata.googleapis.com/v1beta/properties";
const ANALYTICS_ADMIN: &str = "https://analyticsadmin.googleapis.com/v1alpha/properties";

/// Search Console's numbers settle about three days after the day they count.
const SETTLE_DAYS: i64 = 3;

/// The most rows one Search Console or analytics answer gives.
const ROW_LIMIT: u32 = 1000;

#[derive(clap::Args)]
pub struct Args {
    /// The website repo's root
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// The last day of the week to report, YYYY-MM-DD. Defaults to three days ago, once Search
    /// Console's numbers have settled
    #[arg(long, value_name = "DATE")]
    pub end: Option<String>,
}

pub fn run(args: Args) -> u8 {
    let file = match job::load(&args.dir) {
        Ok(file) => file,
        Err(why) => {
            eprintln!("addison: {}", redact(&why));
            return 1;
        }
    };
    let end = match &args.end {
        Some(text) => match Day::parse(text) {
            Ok(day) => day,
            Err(why) => {
                eprintln!("addison: --end {why}");
                return 1;
            }
        },
        None => Day::today().plus(-SETTLE_DAYS),
    };
    match report(&Live::new(), &job::process_env, &file, end) {
        Ok(report) => {
            let ai_check = ai_check::report_section(&args.dir);
            let failed = report.failed() || matches!(ai_check, Section::Failed { .. });
            let out = Printed {
                report: &report,
                ai_check,
            };
            let text = serde_json::to_string_pretty(&out).expect("the report is JSON");
            println!("{}", redact(&text));
            u8::from(failed)
        }
        Err(why) => {
            eprintln!("addison: {}", redact(&why));
            1
        }
    }
}

// ---------- The report ----------

/// What `run` prints: the report, then the monthly AI check read from the
/// website repo.
#[derive(Serialize)]
struct Printed<'a> {
    #[serde(flatten)]
    report: &'a Report,
    ai_check: Section<ai_check::Summary>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub site: String,
    pub this_week: Span,
    pub last_week: Span,
    pub analytics: Section<Analytics>,
    pub search_console: Section<Searches>,
}

impl Report {
    pub fn failed(&self) -> bool {
        matches!(self.analytics, Section::Failed { .. })
            || matches!(self.search_console, Section::Failed { .. })
    }
}

/// Seven days, first and last included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Span {
    pub start: Day,
    pub end: Day,
}

/// One part of the report: its numbers, or why it has none.
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Section<T> {
    Ok(T),
    /// Not set up yet; fine.
    Skipped {
        why: String,
    },
    /// Set up, but the numbers couldn't be read. The run exits 1.
    Failed {
        why: String,
    },
}

/// A number this week and the week before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Pair<T> {
    pub this_week: T,
    pub last_week: T,
}

#[derive(Debug, Serialize)]
pub struct Analytics {
    pub property: String,
    /// The channel group the channels come from: [`CHANNEL_GROUP`] when the
    /// property has it, or Analytics' default.
    pub channel_group: String,
    pub notes: Vec<String>,
    /// Sessions, all sources.
    pub visits: Pair<u64>,
    pub by_channel: Vec<ChannelRow>,
    pub by_source: Vec<SourceRow>,
    /// Each key event the site file names, even one that never happened.
    pub key_events: Vec<KeyEvent>,
}

#[derive(Debug, Serialize)]
pub struct ChannelRow {
    pub channel: String,
    pub count: Pair<u64>,
}

#[derive(Debug, Serialize)]
pub struct SourceRow {
    pub source: String,
    pub medium: String,
    pub channel: String,
    pub count: Pair<u64>,
}

#[derive(Debug, Serialize)]
pub struct KeyEvent {
    pub event: String,
    pub count: Pair<u64>,
    pub by_source: Vec<SourceRow>,
}

#[derive(Debug, Serialize)]
pub struct Searches {
    pub property: String,
    pub clicks: Pair<u64>,
    pub impressions: Pair<u64>,
    /// Average position in Google's results, 1 being the top; null in a week
    /// the site wasn't shown.
    pub position: Pair<Option<f64>>,
    /// Each search that showed the site in either week, most shown first. Google
    /// leaves out rare searches, so these add up to less than the totals.
    pub searches: Vec<Search>,
    /// This week's searches that showed the site but have no page of their own:
    /// Google showed only the home page, and they don't name the site. The
    /// skill adds them to the page brief's search phrases.
    pub without_own_page: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Search {
    pub query: String,
    pub clicks: Pair<u64>,
    pub impressions: Pair<u64>,
    pub position: Pair<Option<f64>>,
    /// The page Google showed most for it this week.
    pub page: Option<String>,
    /// Google showed a page other than the home page for it this week, or it
    /// names the site, so the home page is its own.
    pub own_page: bool,
}

/// Reads both APIs for the week ending `end` and the week before.
///
/// `Err` only when the site file names the Google login but the run doesn't
/// have it, before anything is sent. Everything else is a section's status.
pub fn report(http: &dyn Http, env: Env, file: &SiteFile, end: Day) -> Result<Report, String> {
    let this_week = Span {
        start: end.plus(-6),
        end,
    };
    let last_week = Span {
        start: end.plus(-13),
        end: end.plus(-7),
    };
    let weeks = Weeks {
        this: this_week,
        last: last_week,
    };

    let property = file.analytics.as_ref().filter(|a| !is_todo(&a.property));
    let search_console = file.search_console.as_deref().filter(|p| !is_todo(p));

    // The login is only asked for when there's something to read with it.
    let login = if property.is_some() || search_console.is_some() {
        Some(login(http, env, file)?)
    } else {
        None
    };
    let robot = file.robot_account.as_deref().unwrap_or("the robot account");

    let analytics = match property {
        None => Section::Skipped {
            why: "no analytics property in the site file yet".into(),
        },
        Some(a) => section(login.as_ref(), |token| {
            read_analytics(http, token, &a.property, &a.conversions, &weeks, robot)
        }),
    };
    let search_console = match search_console {
        None => Section::Skipped {
            why: "no Search Console property in the site file yet".into(),
        },
        Some(sc) => section(login.as_ref(), |token| {
            let host = site_file::site_host(&file.site)?;
            read_searches(http, token, sc, &host, &weeks, robot)
        }),
    };

    Ok(Report {
        site: file.site.clone(),
        this_week,
        last_week,
        analytics,
        search_console,
    })
}

enum Login {
    /// The site file names no Google login, so nothing can be read yet.
    Missing,
    Failed(String),
    Token(String),
}

/// The robot's read-only token. `Err` when the site file names the login but
/// this run wasn't given it.
fn login(http: &dyn Http, env: Env, file: &SiteFile) -> Result<Login, String> {
    let Some(name) = file.secrets.google.as_deref() else {
        return Ok(Login::Missing);
    };
    let adc = job::secret(env, name, &[name], "addison report --dir .")?;
    Ok(
        match google::robot_token(
            http,
            &adc,
            &[google::ANALYTICS_READONLY, google::WEBMASTERS_READONLY],
        ) {
            Ok(token) => Login::Token(token),
            Err(why) => Login::Failed(why),
        },
    )
}

/// A section read with the login's token, or why it couldn't be.
fn section<T>(login: Option<&Login>, read: impl FnOnce(&str) -> Result<T, String>) -> Section<T> {
    match login {
        None | Some(Login::Missing) => Section::Skipped {
            why: "the site file names no Google login (secrets.google)".into(),
        },
        Some(Login::Failed(why)) => Section::Failed { why: why.clone() },
        Some(Login::Token(token)) => match read(token) {
            Ok(numbers) => Section::Ok(numbers),
            Err(why) => Section::Failed { why },
        },
    }
}

struct Weeks {
    this: Span,
    last: Span,
}

/// Which week a number belongs to.
#[derive(Clone, Copy)]
enum Week {
    This,
    Last,
}

impl<T> Pair<T> {
    fn get_mut(&mut self, week: Week) -> &mut T {
        match week {
            Week::This => &mut self.this_week,
            Week::Last => &mut self.last_week,
        }
    }
}

// ---------- Analytics ----------

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RunReport {
    #[serde(default)]
    dimension_headers: Vec<Header>,
    #[serde(default)]
    rows: Vec<Row>,
}

#[derive(Deserialize)]
struct Header {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    #[serde(default)]
    dimension_values: Vec<Cell>,
    #[serde(default)]
    metric_values: Vec<Cell>,
}

#[derive(Deserialize)]
struct Cell {
    #[serde(default)]
    value: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ChannelGroups {
    #[serde(default)]
    channel_groups: Vec<ChannelGroup>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChannelGroup {
    name: String,
    #[serde(default)]
    display_name: String,
}

fn read_analytics(
    http: &dyn Http,
    token: &str,
    property: &str,
    events: &[String],
    weeks: &Weeks,
    robot: &str,
) -> Result<Analytics, String> {
    let mut notes = Vec::new();
    let (channel_dimension, channel_group) = match channel_group(http, token, property, robot) {
        Ok(Some(id)) => (
            format!("sessionCustomChannelGroup:{id}"),
            CHANNEL_GROUP.to_owned(),
        ),
        Ok(None) => {
            notes.push(format!(
                "the property has no channel group named {CHANNEL_GROUP}, so printed codes and AI assistants aren't channels of their own; it's in reference/chrome-setup.md"
            ));
            (
                "sessionDefaultChannelGroup".to_owned(),
                DEFAULT_CHANNELS.to_owned(),
            )
        }
        Err(why) => {
            notes.push(format!(
                "couldn't read the property's channel groups ({why}), so the channels are Analytics' default ones"
            ));
            (
                "sessionDefaultChannelGroup".to_owned(),
                DEFAULT_CHANNELS.to_owned(),
            )
        }
    };
    let source = ["sessionSource", "sessionMedium", channel_dimension.as_str()];

    let visits = run_report(
        http,
        token,
        property,
        robot,
        &json!({
            "dateRanges": date_ranges(weeks),
            "dimensions": names(&source),
            "metrics": [{ "name": "sessions" }],
            "limit": ROW_LIMIT,
        }),
    )?;
    let by_source = source_rows(&visits, &source, |_| true)?;

    let mut key_events = Vec::new();
    if !events.is_empty() {
        let mut dimensions = vec!["eventName"];
        dimensions.extend(source);
        let answer = run_report(
            http,
            token,
            property,
            robot,
            &json!({
                "dateRanges": date_ranges(weeks),
                "dimensions": names(&dimensions),
                "metrics": [{ "name": "eventCount" }],
                "dimensionFilter": {
                    "filter": {
                        "fieldName": "eventName",
                        "inListFilter": { "values": events },
                    },
                },
                "limit": ROW_LIMIT,
            }),
        )?;
        for event in events {
            let by_source = source_rows(&answer, &source, |row| {
                cell(&answer, row, "eventName").is_some_and(|name| name == event)
            })?;
            key_events.push(KeyEvent {
                event: event.clone(),
                count: total(&by_source),
                by_source,
            });
        }
    }

    Ok(Analytics {
        property: property.to_owned(),
        channel_group,
        notes,
        visits: total(&by_source),
        by_channel: channels(&by_source),
        by_source,
        key_events,
    })
}

/// The id of the property's [`CHANNEL_GROUP`], if it has one.
fn channel_group(
    http: &dyn Http,
    token: &str,
    property: &str,
    robot: &str,
) -> Result<Option<String>, String> {
    let url = format!("{ANALYTICS_ADMIN}/{property}/channelGroups?pageSize=200");
    let response = http.send(&Request::get(url).bearer(token))?;
    if !response.is_success() {
        return Err(analytics_error(
            response.status,
            &response.body,
            property,
            robot,
            "Admin",
        ));
    }
    let groups: ChannelGroups = serde_json::from_str(&response.body)
        .map_err(|_| "Analytics' list of channel groups wasn't JSON")?;
    Ok(groups
        .channel_groups
        .into_iter()
        .find(|g| g.display_name.trim() == CHANNEL_GROUP)
        .and_then(|g| g.name.rsplit('/').next().map(str::to_owned)))
}

fn run_report(
    http: &dyn Http,
    token: &str,
    property: &str,
    robot: &str,
    body: &Value,
) -> Result<RunReport, String> {
    let url = format!("{ANALYTICS_DATA}/{property}:runReport");
    let response = http.send(&Request::new("POST", url).bearer(token).json(body))?;
    if !response.is_success() {
        return Err(analytics_error(
            response.status,
            &response.body,
            property,
            robot,
            "Data",
        ));
    }
    serde_json::from_str(&response.body).map_err(|_| "Analytics' report wasn't JSON".into())
}

fn analytics_error(status: u16, body: &str, property: &str, robot: &str, api: &str) -> String {
    if google::is_service_disabled(body) {
        return format!(
            "the Google Analytics {api} API is off in the site's Cloud project; turn it on (google_cloud_project)"
        );
    }
    match status {
        403 => format!(
            "{robot} can't read analytics property {property}; the owner adds it as a Viewer (Admin, Property access management)"
        ),
        404 => format!("Analytics has no property {property}"),
        status => match google::error_message(body) {
            Some(message) => format!("Analytics answered {status}: {message}"),
            None => format!("Analytics answered {status}"),
        },
    }
}

fn names(dimensions: &[&str]) -> Value {
    dimensions.iter().map(|d| json!({ "name": d })).collect()
}

fn date_ranges(weeks: &Weeks) -> Value {
    json!([
        { "startDate": weeks.this.start, "endDate": weeks.this.end, "name": "this_week" },
        { "startDate": weeks.last.start, "endDate": weeks.last.end, "name": "last_week" },
    ])
}

/// The value of the dimension `name` in `row`.
fn cell<'a>(report: &RunReport, row: &'a Row, name: &str) -> Option<&'a str> {
    let i = report
        .dimension_headers
        .iter()
        .position(|h| h.name == name)?;
    row.dimension_values.get(i).map(|c| c.value.as_str())
}

/// The answer's rows that `keep` keeps, as one row per source, medium and
/// channel with the first metric this week and last, most first.
fn source_rows(
    report: &RunReport,
    source: &[&str; 3],
    keep: impl Fn(&Row) -> bool,
) -> Result<Vec<SourceRow>, String> {
    let mut counts: BTreeMap<(String, String, String), Pair<u64>> = BTreeMap::new();
    for row in report.rows.iter().filter(|r| keep(r)) {
        let week = match cell(report, row, "dateRange") {
            Some("this_week") => Week::This,
            Some("last_week") => Week::Last,
            _ => return Err("Analytics' report didn't say which week a row is from".into()),
        };
        let [source, medium, channel] = source.map(|d| cell(report, row, d).unwrap_or("(not set)"));
        let count: u64 = row
            .metric_values
            .first()
            .and_then(|c| c.value.parse().ok())
            .ok_or("Analytics' report had a row without a count")?;
        *counts
            .entry((source.to_owned(), medium.to_owned(), channel.to_owned()))
            .or_default()
            .get_mut(week) += count;
    }
    let mut rows: Vec<SourceRow> = counts
        .into_iter()
        .map(|((source, medium, channel), count)| SourceRow {
            source,
            medium,
            channel,
            count,
        })
        .collect();
    rows.sort_by(|a, b| most_first(&a.count, &b.count));
    Ok(rows)
}

fn total(rows: &[SourceRow]) -> Pair<u64> {
    rows.iter().fold(Pair::default(), |sum, row| Pair {
        this_week: sum.this_week + row.count.this_week,
        last_week: sum.last_week + row.count.last_week,
    })
}

fn channels(rows: &[SourceRow]) -> Vec<ChannelRow> {
    let mut counts: BTreeMap<&str, Pair<u64>> = BTreeMap::new();
    for row in rows {
        let sum = counts.entry(&row.channel).or_default();
        sum.this_week += row.count.this_week;
        sum.last_week += row.count.last_week;
    }
    let mut out: Vec<ChannelRow> = counts
        .into_iter()
        .map(|(channel, count)| ChannelRow {
            channel: channel.to_owned(),
            count,
        })
        .collect();
    out.sort_by(|a, b| most_first(&a.count, &b.count));
    out
}

/// This week's biggest first, then last week's. The sort is stable, so ties
/// keep their order by name.
fn most_first(a: &Pair<u64>, b: &Pair<u64>) -> std::cmp::Ordering {
    (b.this_week, b.last_week).cmp(&(a.this_week, a.last_week))
}

// ---------- Search Console ----------

#[derive(Deserialize, Default)]
struct SearchAnswer {
    #[serde(default)]
    rows: Vec<SearchRow>,
}

#[derive(Deserialize)]
struct SearchRow {
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    clicks: f64,
    #[serde(default)]
    impressions: f64,
    #[serde(default)]
    position: f64,
}

/// One week's numbers for a search.
#[derive(Default, Clone, Copy)]
struct Counts {
    clicks: u64,
    impressions: u64,
    position: Option<f64>,
}

impl From<&SearchRow> for Counts {
    fn from(row: &SearchRow) -> Self {
        let impressions = row.impressions.round() as u64;
        Self {
            clicks: row.clicks.round() as u64,
            impressions,
            position: (impressions > 0).then(|| (row.position * 10.0).round() / 10.0),
        }
    }
}

fn read_searches(
    http: &dyn Http,
    token: &str,
    property: &str,
    host: &str,
    weeks: &Weeks,
    robot: &str,
) -> Result<Searches, String> {
    let query = |span: Span, dimensions: &[&str]| {
        search_query(http, token, property, robot, span, dimensions)
    };
    let totals = Pair {
        this_week: query(weeks.this, &[])?,
        last_week: query(weeks.last, &[])?,
    };
    let by_query = Pair {
        this_week: query(weeks.this, &["query"])?,
        last_week: query(weeks.last, &["query"])?,
    };
    let pages = query(weeks.this, &["query", "page"])?;

    let total = |week: &SearchAnswer| week.rows.first().map(Counts::from).unwrap_or_default();
    let (this_total, last_total) = (total(&totals.this_week), total(&totals.last_week));

    let mut counts: BTreeMap<String, Pair<Counts>> = BTreeMap::new();
    for (week, answer) in [
        (Week::This, &by_query.this_week),
        (Week::Last, &by_query.last_week),
    ] {
        for row in &answer.rows {
            if let Some(query) = row.keys.first() {
                *counts.entry(query.clone()).or_default().get_mut(week) = Counts::from(row);
            }
        }
    }

    // Each query's pages this week, most shown first.
    let mut shown: BTreeMap<&str, Vec<(&str, f64)>> = BTreeMap::new();
    for row in &pages.rows {
        if let [query, page] = row.keys.as_slice() {
            shown
                .entry(query)
                .or_default()
                .push((page, row.impressions));
        }
    }
    for pages in shown.values_mut() {
        pages.sort_by(|a, b| b.1.total_cmp(&a.1));
    }

    let brand = brand(host);
    let mut searches: Vec<Search> = counts
        .into_iter()
        .map(|(query, count)| {
            let pages = shown.get(query.as_str());
            let page = pages
                .and_then(|p| p.first())
                .map(|(page, _)| page.to_string());
            let own_page = names_site(&query, &brand)
                || pages.is_some_and(|p| p.iter().any(|(page, _)| !is_home(page)));
            Search {
                clicks: Pair {
                    this_week: count.this_week.clicks,
                    last_week: count.last_week.clicks,
                },
                impressions: Pair {
                    this_week: count.this_week.impressions,
                    last_week: count.last_week.impressions,
                },
                position: Pair {
                    this_week: count.this_week.position,
                    last_week: count.last_week.position,
                },
                page,
                own_page,
                query,
            }
        })
        .collect();
    searches.sort_by(|a, b| {
        most_first(&a.impressions, &b.impressions).then(most_first(&a.clicks, &b.clicks))
    });
    let without_own_page = searches
        .iter()
        .filter(|s| s.impressions.this_week > 0 && !s.own_page)
        .map(|s| s.query.clone())
        .collect();

    Ok(Searches {
        property: property.to_owned(),
        clicks: Pair {
            this_week: this_total.clicks,
            last_week: last_total.clicks,
        },
        impressions: Pair {
            this_week: this_total.impressions,
            last_week: last_total.impressions,
        },
        position: Pair {
            this_week: this_total.position,
            last_week: last_total.position,
        },
        searches,
        without_own_page,
    })
}

fn search_query(
    http: &dyn Http,
    token: &str,
    property: &str,
    robot: &str,
    span: Span,
    dimensions: &[&str],
) -> Result<SearchAnswer, String> {
    let url = format!(
        "{}/{}/searchAnalytics/query",
        google::SEARCH_CONSOLE,
        google::encode(property)
    );
    let response = http.send(&Request::new("POST", url).bearer(token).json(&json!({
        "startDate": span.start,
        "endDate": span.end,
        "dimensions": dimensions,
        "rowLimit": ROW_LIMIT,
    })))?;
    if response.is_success() {
        return serde_json::from_str(&response.body)
            .map_err(|_| "Search Console's answer wasn't JSON".into());
    }
    Err(if google::is_service_disabled(&response.body) {
        "the Search Console API is off in the site's Cloud project; turn it on (google_cloud_project)"
            .into()
    } else {
        match response.status {
            403 => format!(
                "{robot} can't read {property}; the owner adds it in Search Console (Settings, Users and permissions)"
            ),
            404 => format!("Search Console has no property {property} that {robot} can see"),
            status => match google::error_message(&response.body) {
                Some(message) => format!("Search Console answered {status}: {message}"),
                None => format!("Search Console answered {status}"),
            },
        }
    })
}

/// The site's name as people search for it: its host's first label, without
/// `www.`, such as `thealleyway` for `www.thealleyway.info`.
fn brand(host: &str) -> String {
    host.trim_start_matches("www.")
        .split('.')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

/// `query` names the site, spaces and punctuation aside: "the alleyway photo
/// booth" names `thealleyway`.
fn names_site(query: &str, brand: &str) -> bool {
    let squashed: String = query
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    !brand.is_empty() && squashed.contains(brand)
}

/// The site's home page, with or without a query string or fragment.
fn is_home(page: &str) -> bool {
    url::Url::parse(page).is_ok_and(|u| u.path() == "/")
}

// ---------- Days ----------

/// A calendar day, counted from 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day(i64);

impl Day {
    /// Today in UTC.
    pub fn today() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self((secs / 86_400) as i64)
    }

    /// `YYYY-MM-DD`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || format!("{text:?} isn't a date such as 2026-12-06");
        let mut parts = text.trim().splitn(3, '-');
        let mut next = || parts.next().and_then(|p| p.parse::<i64>().ok());
        let (Some(y), Some(m), Some(d)) = (next(), next(), next()) else {
            return Err(bad());
        };
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return Err(bad());
        }
        let day = Self(days_from_civil(y, m, d));
        // 2026-02-30 comes back as another day.
        if day.civil() != (y, m, d) {
            return Err(bad());
        }
        Ok(day)
    }

    pub fn plus(self, days: i64) -> Self {
        Self(self.0 + days)
    }

    /// `YYYY-MM`.
    pub fn month(self) -> String {
        let (y, m, _) = self.civil();
        format!("{y:04}-{m:02}")
    }

    fn civil(self) -> (i64, i64, i64) {
        civil_from_days(self.0)
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.civil();
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

impl Serialize for Day {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

// Howard Hinnant's days_from_civil and civil_from_days.

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

#[cfg(test)]
mod tests;
