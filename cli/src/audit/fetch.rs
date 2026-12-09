//! How the audit reaches the web: live, or from responses recorded earlier.
//!
//! Redirects are never followed by the client; the audit follows them itself so
//! it can report each hop. Tests replay a directory written by `--record`, so
//! they make no live calls.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// What the audit identifies itself as. No contact details: it's run by many
/// owners on their own sites.
pub const USER_AGENT: &str = "Mozilla/5.0 (compatible; addison-audit/0.1)";

/// The most hops followed before giving up on a redirect chain.
pub const MAX_HOPS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    /// Header names in lower case.
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    pub fn is_redirect(&self) -> bool {
        matches!(self.status, 301 | 302 | 303 | 307 | 308)
    }
}

pub trait Fetch {
    /// One GET, without following redirects. `Err` is a failure to get any
    /// answer at all: no DNS, refused, timed out.
    fn get(&self, url: &str) -> Result<Reply, String>;
}

/// One step of a redirect chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hop {
    pub url: String,
    pub status: u16,
}

/// Where a chain of redirects from one address ended.
#[derive(Debug)]
pub struct Followed {
    /// Every address answered, in order, the last being the final one.
    pub hops: Vec<Hop>,
    pub last: Result<Reply, String>,
}

impl Followed {
    pub fn final_url(&self) -> &str {
        &self.hops.last().expect("at least one hop").url
    }

    /// The reply at the end of the chain, if it ended in something other than
    /// a redirect.
    pub fn reply(&self) -> Option<&Reply> {
        self.last.as_ref().ok().filter(|r| !r.is_redirect())
    }
}

/// GETs `url` and follows up to [`MAX_HOPS`] redirects.
pub fn follow(fetch: &dyn Fetch, url: &str) -> Followed {
    let mut hops = Vec::new();
    let mut current = url.to_owned();
    loop {
        let reply = fetch.get(&current);
        let next = match &reply {
            Ok(r) => {
                hops.push(Hop {
                    url: current.clone(),
                    status: r.status,
                });
                if r.is_redirect() && hops.len() <= MAX_HOPS {
                    r.header("location").and_then(|loc| resolve(&current, loc))
                } else {
                    None
                }
            }
            Err(_) => {
                hops.push(Hop {
                    url: current.clone(),
                    status: 0,
                });
                None
            }
        };
        match next {
            Some(next) => current = next,
            None => return Followed { hops, last: reply },
        }
    }
}

fn resolve(base: &str, location: &str) -> Option<String> {
    url::Url::parse(base)
        .ok()?
        .join(location)
        .ok()
        .map(|u| u.to_string())
}

/// The real web.
pub struct Live {
    pages: ureq::Agent,
    slow: ureq::Agent,
}

impl Live {
    pub fn new() -> Self {
        Self {
            pages: agent(Duration::from_secs(30)),
            slow: agent(Duration::from_secs(120)),
        }
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

impl Fetch for Live {
    fn get(&self, url: &str) -> Result<Reply, String> {
        // PageSpeed runs Lighthouse before it answers.
        let agent = if url.starts_with(super::speed::API) {
            &self.slow
        } else {
            &self.pages
        };
        let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
        let headers = response
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_lowercase(), v.to_str().ok()?.to_owned())))
            .collect();
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(10 * 1024 * 1024)
            .lossy_utf8(true)
            .read_to_string()
            .map_err(|e| e.to_string())?;
        Ok(Reply {
            status,
            headers,
            body,
        })
    }
}

/// A recorded response, as `responses.json` in a recording directory lists it.
#[derive(Debug, Serialize, Deserialize)]
struct Recorded {
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(default)]
    status: u16,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    headers: BTreeMap<String, String>,
    /// The body's file, next to `responses.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<String>,
}

const INDEX: &str = "responses.json";

/// Answers from a recording directory. An address that wasn't recorded fails
/// like an unreachable host, so a test can't reach the web by mistake.
pub struct Replay {
    dir: PathBuf,
    recorded: Vec<Recorded>,
}

impl Replay {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let path = dir.join(INDEX);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("couldn't read {}: {e}", path.display()))?;
        let recorded = serde_json::from_str(&text)
            .map_err(|e| format!("couldn't read {}: {e}", path.display()))?;
        Ok(Self {
            dir: dir.to_owned(),
            recorded,
        })
    }
}

impl Fetch for Replay {
    fn get(&self, url: &str) -> Result<Reply, String> {
        let r = self
            .recorded
            .iter()
            .find(|r| r.url == url)
            .ok_or_else(|| format!("nothing recorded for {url}"))?;
        if let Some(error) = &r.error {
            return Err(error.clone());
        }
        let body = match &r.body {
            Some(file) => std::fs::read_to_string(self.dir.join(file))
                .map_err(|e| format!("couldn't read recorded body {file}: {e}"))?,
            None => String::new(),
        };
        Ok(Reply {
            status: r.status,
            headers: r.headers.clone(),
            body,
        })
    }
}

/// Passes calls to another fetcher and writes what came back to a directory
/// that [`Replay`] reads. Query keys are dropped from the recorded addresses.
pub struct Recorder<'a> {
    inner: &'a dyn Fetch,
    dir: PathBuf,
    recorded: RefCell<Vec<Recorded>>,
}

impl<'a> Recorder<'a> {
    pub fn new(inner: &'a dyn Fetch, dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
        Ok(Self {
            inner,
            dir: dir.to_owned(),
            recorded: RefCell::default(),
        })
    }

    /// Writes `responses.json`. Bodies are written as they arrive.
    pub fn finish(&self) -> Result<(), String> {
        let path = self.dir.join(INDEX);
        let text = serde_json::to_string_pretty(&*self.recorded.borrow()).expect("serializable");
        std::fs::write(&path, text + "\n")
            .map_err(|e| format!("couldn't write {}: {e}", path.display()))
    }
}

impl Fetch for Recorder<'_> {
    fn get(&self, url: &str) -> Result<Reply, String> {
        let result = self.inner.get(url);
        let mut recorded = self.recorded.borrow_mut();
        let url = without_key(url);
        if recorded.iter().any(|r| r.url == url) {
            return result;
        }
        let entry = match &result {
            Err(error) => Recorded {
                url,
                error: Some(error.clone()),
                status: 0,
                headers: BTreeMap::new(),
                body: None,
            },
            Ok(reply) => {
                let body = (!reply.body.is_empty()).then(|| {
                    let ext = if reply
                        .header("content-type")
                        .is_some_and(|t| t.contains("json"))
                    {
                        "json"
                    } else if reply
                        .header("content-type")
                        .is_some_and(|t| t.contains("xml"))
                    {
                        "xml"
                    } else if reply
                        .header("content-type")
                        .is_some_and(|t| t.contains("html"))
                    {
                        "html"
                    } else {
                        "txt"
                    };
                    format!("{:03}.{ext}", recorded.len() + 1)
                });
                if let Some(file) = &body {
                    let _ = std::fs::write(self.dir.join(file), &reply.body);
                }
                Recorded {
                    url,
                    error: None,
                    status: reply.status,
                    headers: kept_headers(&reply.headers),
                    body,
                }
            }
        };
        recorded.push(entry);
        result
    }
}

/// Only the headers the audit reads, so a recording holds no cookies.
fn kept_headers(headers: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    headers
        .iter()
        .filter(|(k, _)| matches!(k.as_str(), "location" | "content-type" | "x-robots-tag"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// `url` with any `key=` query parameter removed.
pub fn without_key(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        return url.to_owned();
    };
    if parsed.query().is_none() {
        return url.to_owned();
    }
    let kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| k != "key")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    parsed.query_pairs_mut().clear().extend_pairs(kept);
    parsed.to_string()
}

/// A list of address and reply, for unit tests.
#[cfg(test)]
pub struct Canned(pub Vec<(&'static str, Result<Reply, String>)>);

#[cfg(test)]
impl Fetch for Canned {
    fn get(&self, url: &str) -> Result<Reply, String> {
        self.0
            .iter()
            .find(|(u, _)| *u == url)
            .map(|(_, r)| r.clone())
            .unwrap_or_else(|| Err(format!("nothing canned for {url}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redirect(to: &str) -> Result<Reply, String> {
        Ok(Reply {
            status: 301,
            headers: [("location".to_owned(), to.to_owned())].into(),
            body: String::new(),
        })
    }

    fn ok() -> Result<Reply, String> {
        Ok(Reply {
            status: 200,
            headers: BTreeMap::new(),
            body: "hi".into(),
        })
    }

    #[test]
    fn follows_relative_redirects() {
        let web = Canned(vec![
            ("http://a.test/", redirect("https://a.test/")),
            ("https://a.test/", redirect("/home")),
            ("https://a.test/home", ok()),
        ]);
        let f = follow(&web, "http://a.test/");
        assert_eq!(f.final_url(), "https://a.test/home");
        assert_eq!(f.hops.len(), 3);
        assert_eq!(f.reply().unwrap().body, "hi");
    }

    #[test]
    fn stops_a_redirect_loop() {
        let web = Canned(vec![
            ("https://a.test/", redirect("https://a.test/x")),
            ("https://a.test/x", redirect("https://a.test/")),
        ]);
        let f = follow(&web, "https://a.test/");
        assert_eq!(f.hops.len(), MAX_HOPS + 1);
        assert!(f.reply().is_none());
    }

    #[test]
    fn an_unreachable_host_is_one_failed_hop() {
        let web = Canned(vec![]);
        let f = follow(&web, "https://nope.test/");
        assert_eq!(
            f.hops,
            vec![Hop {
                url: "https://nope.test/".into(),
                status: 0
            }]
        );
        assert!(f.last.is_err());
    }

    #[test]
    fn records_then_replays_without_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let web = Canned(vec![
            ("https://a.test/", ok()),
            ("https://api.test/run?url=x&key=SECRET", ok()),
        ]);
        let recorder = Recorder::new(&web, dir.path()).unwrap();
        recorder.get("https://a.test/").unwrap();
        recorder
            .get("https://api.test/run?url=x&key=SECRET")
            .unwrap();
        assert!(recorder.get("https://gone.test/").is_err());
        recorder.finish().unwrap();

        let index = std::fs::read_to_string(dir.path().join(INDEX)).unwrap();
        assert!(!index.contains("SECRET"), "{index}");

        let replay = Replay::open(dir.path()).unwrap();
        assert_eq!(replay.get("https://a.test/").unwrap().body, "hi");
        assert_eq!(
            replay.get("https://api.test/run?url=x").unwrap().status,
            200
        );
        assert!(replay.get("https://gone.test/").is_err());
        assert!(replay.get("https://never.test/").is_err());
    }
}
