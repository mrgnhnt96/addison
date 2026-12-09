//! The web calls the jobs make, behind a trait so tests answer them from
//! recorded responses and never reach the network.

use std::time::Duration;

/// A request a job makes. Its headers and body may hold a secret, so it's
/// never printed.
#[derive(Clone)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<String>,
}

impl Request {
    pub fn new(method: &'static str, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: None,
        }
    }

    pub fn get(url: impl Into<String>) -> Self {
        Self::new("GET", url)
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub fn bearer(self, token: &str) -> Self {
        self.header("authorization", format!("Bearer {token}"))
    }

    pub fn json(mut self, value: &serde_json::Value) -> Self {
        self.body = Some(value.to_string());
        self.header("content-type", "application/json; charset=utf-8")
    }

    pub fn form(mut self, pairs: &[(&str, &str)]) -> Self {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
        self.body = Some(body);
        self.header("content-type", "application/x-www-form-urlencoded")
    }

    /// An empty body that still says `content-length: 0`, which Google wants on a PUT.
    pub fn empty_body(mut self) -> Self {
        self.body = Some(String::new());
        self
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

pub trait Http {
    /// Sends the request. Any status is a response; only a failure to get one
    /// (no connection, a timeout) is an error.
    fn send(&self, request: &Request) -> Result<Response, String>;
}

/// The real web.
pub struct Live(ureq::Agent);

impl Live {
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(concat!("addison/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self(agent)
    }
}

impl Http for Live {
    fn send(&self, request: &Request) -> Result<Response, String> {
        let mut builder = ureq::http::Request::builder()
            .method(request.method)
            .uri(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(*name, value);
        }
        let sent = match &request.body {
            Some(body) => builder
                .body(body.as_str())
                .map_err(|e| e.to_string())
                .and_then(|r| self.0.run(r).map_err(|e| e.to_string())),
            None => builder
                .body(())
                .map_err(|e| e.to_string())
                .and_then(|r| self.0.run(r).map_err(|e| e.to_string())),
        };
        let mut response =
            sent.map_err(|e| format!("{} {}: {e}", request.method, host(&request.url)))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(10 * 1024 * 1024)
            .lossy_utf8(true)
            .read_to_string()
            .map_err(|e| e.to_string())?;
        Ok(Response { status, body })
    }
}

/// Only the host goes in an error, in case a query string carries a key.
fn host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_else(|| "the server".into())
}

/// Answers each request with the next recorded response, in order, and keeps
/// what was sent so a test can check it. A request out of order fails the test.
#[cfg(test)]
pub struct Script {
    steps: std::cell::RefCell<std::collections::VecDeque<(String, Result<Response, String>)>>,
    pub sent: std::cell::RefCell<Vec<Request>>,
}

#[cfg(test)]
impl Script {
    /// `steps` are `("METHOD url", status, body)`.
    pub fn new(steps: Vec<(&str, u16, &str)>) -> Self {
        Self::with(
            steps
                .into_iter()
                .map(|(call, status, body)| {
                    (
                        call,
                        Ok(Response {
                            status,
                            body: body.to_owned(),
                        }),
                    )
                })
                .collect(),
        )
    }

    pub fn with(steps: Vec<(&str, Result<Response, String>)>) -> Self {
        Self {
            steps: std::cell::RefCell::new(
                steps
                    .into_iter()
                    .map(|(call, reply)| (call.to_owned(), reply))
                    .collect(),
            ),
            sent: Default::default(),
        }
    }

    /// Every recorded response was asked for.
    pub fn finished(&self) -> bool {
        self.steps.borrow().is_empty()
    }

    pub fn body(&self, i: usize) -> serde_json::Value {
        serde_json::from_str(self.sent.borrow()[i].body.as_deref().unwrap()).unwrap()
    }
}

#[cfg(test)]
impl Http for Script {
    fn send(&self, request: &Request) -> Result<Response, String> {
        let call = format!("{} {}", request.method, request.url);
        let (expected, reply) = self
            .steps
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected request: {call}"));
        assert_eq!(call, expected, "requests out of order");
        self.sent.borrow_mut().push(request.clone());
        reply
    }
}
