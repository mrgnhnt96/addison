//! `addison ai-check`, every month: keeps the answers AI assistants gave to
//! the same questions a customer would ask, so the report can show whether
//! the site starts to appear.
//!
//! The asking happens in Chrome (the skill's job). This module only stores
//! and counts what was asked, in the website repo next to the site file:
//!
//! - `docs/marketing/ai-check/questions.json`: the names the business goes by
//!   and the questions, the same every month so months compare.
//! - `docs/marketing/ai-check/YYYY-MM.json`: one month's answers.
//!
//! Nothing here reaches the web.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::report::{Day, Section};
use crate::site_file;

/// The folder, relative to the website repo's root.
pub const DIR: &str = "docs/marketing/ai-check";
const QUESTIONS: &str = "questions.json";

/// The most questions one check asks; the skill asks ten.
const MAX_QUESTIONS: usize = 20;

/// How many businesses and pages a month's summary lists.
const TOP: usize = 10;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub command: Sub,
}

#[derive(clap::Subcommand)]
pub enum Sub {
    /// Say which question and assistant pairs this month still needs. Writes nothing
    Status {
        /// The website repo's root
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// The month to check, YYYY-MM. Defaults to this month
        #[arg(long)]
        month: Option<String>,
    },
    /// Save one assistant's answer to one question in that month's file
    Log(LogArgs),
    /// Print each month's counts as JSON, newest first: how many answers named the site or
    /// cited one of its pages, by assistant, and the businesses and pages named most
    Summary {
        /// The website repo's root
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// How many months to include
        #[arg(long, default_value_t = 6)]
        months: usize,
    },
}

#[derive(clap::Args)]
pub struct LogArgs {
    /// The website repo's root
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// The assistant that answered
    #[arg(long, value_enum)]
    pub assistant: Assistant,
    /// The question's number in questions.json, from 1
    #[arg(long)]
    pub question: usize,
    /// A business the answer names, as written. Repeat for each; none when it named no one
    #[arg(long)]
    pub named: Vec<String>,
    /// The full address of a page the answer cites or links. Repeat for each
    #[arg(long)]
    pub cited: Vec<String>,
    /// Anything worth keeping, such as "answered without searching the web"
    #[arg(long)]
    pub note: Option<String>,
    /// The day it was asked, YYYY-MM-DD; picks the month's file. Defaults to today
    #[arg(long, value_name = "DATE")]
    pub date: Option<String>,
    /// Replace the answer already saved for this assistant and question this month
    #[arg(long)]
    pub replace: bool,
}

pub fn run(args: Args) -> u8 {
    let result = match args.command {
        Sub::Status { dir, month } => status(&dir, month.as_deref()).map(|text| print!("{text}")),
        Sub::Log(args) => log(&args).map(|text| println!("{text}")),
        Sub::Summary { dir, months } => summary(&dir, months).map(|s| {
            println!(
                "{}",
                serde_json::to_string_pretty(&s).expect("the summary is JSON")
            );
        }),
    };
    match result {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("addison: {}", site_file::redact(&why));
            1
        }
    }
}

// ---------- The files ----------

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Assistant {
    Chatgpt,
    Claude,
    Perplexity,
    Gemini,
}

impl Assistant {
    pub const ALL: [Assistant; 4] = [
        Assistant::Chatgpt,
        Assistant::Claude,
        Assistant::Perplexity,
        Assistant::Gemini,
    ];
}

impl fmt::Display for Assistant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Assistant::Chatgpt => "chatgpt",
            Assistant::Claude => "claude",
            Assistant::Perplexity => "perplexity",
            Assistant::Gemini => "gemini",
        })
    }
}

/// `questions.json`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Questions {
    /// The names the business goes by. An answer that names any of them names the site.
    pub names: Vec<String>,
    pub questions: Vec<String>,
}

/// One month's file.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Month {
    pub month: String,
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub assistant: Assistant,
    /// The question as asked, so a month still reads right after the list changes.
    pub question: String,
    pub asked: String,
    pub named: Vec<String>,
    pub cited: Vec<String>,
    pub site_named: bool,
    pub site_cited: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn folder(dir: &Path) -> PathBuf {
    dir.join(DIR)
}

fn rel(name: &str) -> String {
    format!("{DIR}/{name}")
}

/// The questions file, checked. `Ok(None)` when there isn't one yet.
pub fn read_questions(dir: &Path) -> Result<Option<Questions>, String> {
    let path = folder(dir).join(QUESTIONS);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("couldn't read {}: {e}", path.display())),
    };
    let q: Questions =
        serde_json::from_str(&text).map_err(|e| format!("{} isn't valid: {e}", rel(QUESTIONS)))?;
    let bad = |why: &str| Err(format!("{}: {why}", rel(QUESTIONS)));
    if q.names.is_empty() || q.names.iter().any(|n| key(n).len() < 3) {
        return bad("`names` needs the business's name, each at least three letters or digits");
    }
    if q.questions.is_empty() || q.questions.len() > MAX_QUESTIONS {
        return bad(&format!("`questions` needs 1 to {MAX_QUESTIONS} questions"));
    }
    if q.questions.iter().any(|t| t.trim().is_empty()) {
        return bad("a question is empty");
    }
    let mut seen = std::collections::BTreeSet::new();
    if let Some(dup) = q.questions.iter().find(|t| !seen.insert(key(t))) {
        return bad(&format!("{dup:?} is there twice"));
    }
    Ok(Some(q))
}

fn need_questions(dir: &Path) -> Result<Questions, String> {
    read_questions(dir)?.ok_or_else(|| {
        format!(
            "no {} yet; write it first (reference/ai-check.md in the addison skill)",
            rel(QUESTIONS)
        )
    })
}

/// `YYYY-MM`, checked.
fn parse_month(text: &str) -> Result<String, String> {
    let day = Day::parse(&format!("{}-01", text.trim()))
        .map_err(|_| format!("{text:?} isn't a month such as 2026-12"))?;
    Ok(day.month())
}

fn read_month(dir: &Path, month: &str) -> Result<Month, String> {
    let name = format!("{month}.json");
    let path = folder(dir).join(&name);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Month {
                month: month.to_string(),
                answers: Vec::new(),
            });
        }
        Err(e) => return Err(format!("couldn't read {}: {e}", path.display())),
    };
    let file: Month =
        serde_json::from_str(&text).map_err(|e| format!("{} isn't valid: {e}", rel(&name)))?;
    if file.month != month {
        return Err(format!("{} says it's for {:?}", rel(&name), file.month));
    }
    Ok(file)
}

fn write_month(dir: &Path, file: &Month) -> Result<(), String> {
    let folder = folder(dir);
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("couldn't make {}: {e}", folder.display()))?;
    let path = folder.join(format!("{}.json", file.month));
    let text = serde_json::to_string_pretty(file).expect("a month is JSON") + "\n";
    std::fs::write(&path, text).map_err(|e| format!("couldn't write {}: {e}", path.display()))
}

/// The months with a file, newest first.
fn months(dir: &Path) -> Result<Vec<String>, String> {
    let folder = folder(dir);
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("couldn't read {}: {e}", folder.display())),
    };
    let mut months: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|name| {
            let month = name.strip_suffix(".json")?;
            (parse_month(month).ok()? == month).then(|| month.to_string())
        })
        .collect();
    months.sort_by(|a, b| b.cmp(a));
    Ok(months)
}

// ---------- Matching ----------

/// Letters and digits only, lowercase, without a leading "the".
fn key(text: &str) -> String {
    let flat: String = text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    match flat.strip_prefix("the") {
        Some(rest) if text.trim().to_lowercase().starts_with("the ") => rest.to_string(),
        _ => flat,
    }
}

/// True when a business the answer named is one of the site's names, such as
/// "The Alleyway Photo Booth" for "The Alleyway".
fn names_site(named: &[String], names: &[String]) -> bool {
    let names: Vec<String> = names.iter().map(|n| key(n)).collect();
    named
        .iter()
        .map(|n| key(n))
        .any(|n| names.iter().any(|name| n.contains(name.as_str())))
}

/// True when a cited page is on the site, or on another host of its domain.
fn cites_site(cited: &[String], host: &str) -> bool {
    let domain = host.strip_prefix("www.").unwrap_or(host);
    cited.iter().any(|page| {
        url::Url::parse(page)
            .ok()
            .and_then(|u| u.host_str().map(str::to_lowercase))
            .is_some_and(|h| h == domain || h.ends_with(&format!(".{domain}")))
    })
}

// ---------- status ----------

pub fn status(dir: &Path, month: Option<&str>) -> Result<String, String> {
    let questions = need_questions(dir)?;
    let month = match month {
        Some(text) => parse_month(text)?,
        None => Day::today().month(),
    };
    let file = read_month(dir, &month)?;
    let total = questions.questions.len() * Assistant::ALL.len();
    let mut logged = 0;
    let mut lines = Vec::new();
    for assistant in Assistant::ALL {
        let missing: Vec<String> = questions
            .questions
            .iter()
            .enumerate()
            .filter(|(_, q)| {
                !file
                    .answers
                    .iter()
                    .any(|a| a.assistant == assistant && key(&a.question) == key(q))
            })
            .map(|(i, _)| (i + 1).to_string())
            .collect();
        logged += questions.questions.len() - missing.len();
        lines.push(if missing.is_empty() {
            format!("  {assistant:<11} done")
        } else {
            format!("  {assistant:<11} missing question {}", missing.join(", "))
        });
    }
    Ok(format!(
        "{month}: {logged} of {total} answers logged\n{}\n",
        lines.join("\n")
    ))
}

// ---------- log ----------

pub fn log(args: &LogArgs) -> Result<String, String> {
    let file = crate::job::load(&args.dir)?;
    let host = site_file::site_host(&file.site)?;
    let questions = need_questions(&args.dir)?;
    let count = questions.questions.len();
    let Some(question) = args
        .question
        .checked_sub(1)
        .and_then(|i| questions.questions.get(i))
    else {
        return Err(format!(
            "--question {} isn't in {}; it has 1 to {count}",
            args.question,
            rel(QUESTIONS)
        ));
    };
    let asked = match &args.date {
        Some(text) => Day::parse(text).map_err(|why| format!("--date {why}"))?,
        None => Day::today(),
    };
    let named = clean(&args.named);
    let cited = clean(&args.cited);
    for page in &cited {
        match url::Url::parse(page) {
            Ok(u) if matches!(u.scheme(), "http" | "https") => {}
            _ => return Err(format!("--cited {page:?} isn't a page's full address")),
        }
    }
    let note = args
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(String::from);

    let answer = Answer {
        assistant: args.assistant,
        question: question.clone(),
        asked: asked.to_string(),
        site_named: names_site(&named, &questions.names),
        site_cited: cites_site(&cited, &host),
        named,
        cited,
        note,
    };

    let month = asked.month();
    let mut file = read_month(&args.dir, &month)?;
    let same = |a: &Answer| a.assistant == answer.assistant && key(&a.question) == key(question);
    match file.answers.iter().position(same) {
        Some(_) if !args.replace => {
            return Err(format!(
                "{month} already has {}'s answer to question {}; add --replace to change it",
                args.assistant, args.question
            ));
        }
        Some(i) => file.answers[i] = answer.clone(),
        None => file.answers.push(answer.clone()),
    }
    file.answers.sort_by_key(|a| {
        let at = questions
            .questions
            .iter()
            .position(|q| key(q) == key(&a.question))
            .unwrap_or(usize::MAX);
        (a.assistant, at)
    });
    write_month(&args.dir, &file)?;

    let shows = match (answer.site_named, answer.site_cited) {
        (true, true) => "names the site and cites it",
        (true, false) => "names the site",
        (false, true) => "cites the site",
        (false, false) => "doesn't name or cite the site",
    };
    Ok(format!(
        "saved {}'s answer to question {} in {}: {} business(es) named, {} page(s) cited; it {shows}",
        args.assistant,
        args.question,
        rel(&format!("{month}.json")),
        answer.named.len(),
        answer.cited.len(),
    ))
}

/// Trimmed, without empties or repeats, in the order given.
fn clean(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items.iter().map(|i| i.trim()).filter(|i| !i.is_empty()) {
        if !out.iter().any(|o| o == item) {
            out.push(item.to_string());
        }
    }
    out
}

// ---------- summary ----------

#[derive(Debug, Serialize)]
pub struct Summary {
    pub names: Vec<String>,
    /// Newest first.
    pub months: Vec<MonthSummary>,
}

#[derive(Debug, Serialize)]
pub struct MonthSummary {
    pub month: String,
    /// Answers logged, against the questions times the assistants.
    pub answers: usize,
    pub expected: usize,
    pub site_named: usize,
    pub site_cited: usize,
    pub by_assistant: Vec<AssistantSummary>,
    /// The businesses named most, with how many answers named each.
    pub top_named: Vec<Count>,
    /// The pages cited most.
    pub top_cited: Vec<Count>,
}

#[derive(Debug, Serialize)]
pub struct AssistantSummary {
    pub assistant: Assistant,
    pub answers: usize,
    pub site_named: usize,
    pub site_cited: usize,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Count {
    pub name: String,
    pub answers: usize,
}

pub fn summary(dir: &Path, count: usize) -> Result<Summary, String> {
    let questions = need_questions(dir)?;
    let expected = questions.questions.len() * Assistant::ALL.len();
    let months = months(dir)?
        .into_iter()
        .take(count)
        .map(|m| read_month(dir, &m).map(|file| summarise(&file, expected)))
        .collect::<Result<_, _>>()?;
    Ok(Summary {
        names: questions.names,
        months,
    })
}

fn summarise(file: &Month, expected: usize) -> MonthSummary {
    let by_assistant = Assistant::ALL
        .into_iter()
        .map(|assistant| {
            let answers: Vec<&Answer> = file
                .answers
                .iter()
                .filter(|a| a.assistant == assistant)
                .collect();
            AssistantSummary {
                assistant,
                answers: answers.len(),
                site_named: answers.iter().filter(|a| a.site_named).count(),
                site_cited: answers.iter().filter(|a| a.site_cited).count(),
            }
        })
        .collect();
    MonthSummary {
        month: file.month.clone(),
        answers: file.answers.len(),
        expected,
        site_named: file.answers.iter().filter(|a| a.site_named).count(),
        site_cited: file.answers.iter().filter(|a| a.site_cited).count(),
        by_assistant,
        top_named: top(file.answers.iter().map(|a| &a.named), key),
        top_cited: top(file.answers.iter().map(|a| &a.cited), |p| {
            p.trim_end_matches('/').to_lowercase()
        }),
    }
}

/// Counts each item once per answer, grouping spellings by `group`; the most
/// common first, keeping the first spelling seen.
fn top<'a>(lists: impl Iterator<Item = &'a Vec<String>>, group: fn(&str) -> String) -> Vec<Count> {
    let mut counts: BTreeMap<String, (usize, usize, String)> = BTreeMap::new();
    let mut order = 0;
    for list in lists {
        let mut seen = std::collections::BTreeSet::new();
        for item in list {
            let k = group(item);
            if !seen.insert(k.clone()) {
                continue;
            }
            let entry = counts.entry(k).or_insert_with(|| {
                order += 1;
                (0, order, item.clone())
            });
            entry.0 += 1;
        }
    }
    let mut rows: Vec<(usize, usize, String)> = counts.into_values().collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    rows.into_iter()
        .take(TOP)
        .map(|(answers, _, name)| Count { name, answers })
        .collect()
}

/// The report's `ai_check` part: the last two months, skipped until the
/// questions are written.
pub fn report_section(dir: &Path) -> Section<Summary> {
    match read_questions(dir) {
        Ok(None) => Section::Skipped {
            why: format!("no {} yet; the monthly AI check hasn't run", rel(QUESTIONS)),
        },
        Err(why) => Section::Failed { why },
        Ok(Some(_)) => match summary(dir, 2) {
            Ok(s) => Section::Ok(s),
            Err(why) => Section::Failed { why },
        },
    }
}

#[cfg(test)]
mod tests;
