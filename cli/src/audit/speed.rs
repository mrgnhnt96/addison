//! PageSpeed Insights: a Lighthouse run from Google's servers, plus the real
//! visitors' numbers when Chrome has enough of them. Works without a key, with
//! a small daily quota.

use serde::Serialize;
use serde_json::Value;

pub const API: &str = "https://www.googleapis.com/pagespeedonline/v5/runPagespeed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Strategy {
    Mobile,
    Desktop,
}

impl Strategy {
    pub fn as_str(self) -> &'static str {
        match self {
            Strategy::Mobile => "mobile",
            Strategy::Desktop => "desktop",
        }
    }

    /// How the report names it.
    pub fn label(self) -> &'static str {
        match self {
            Strategy::Mobile => "phone",
            Strategy::Desktop => "desktop",
        }
    }
}

/// The request for one page and strategy; `key` is added only when given.
pub fn request(page: &str, strategy: Strategy, key: Option<&str>) -> String {
    let mut url = url::Url::parse(API).expect("valid");
    url.query_pairs_mut()
        .append_pair("url", page)
        .append_pair("strategy", strategy.as_str())
        .append_pair("category", "performance");
    if let Some(key) = key {
        url.query_pairs_mut().append_pair("key", key);
    }
    url.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Speed {
    pub strategy: Strategy,
    /// Lighthouse's performance score, 0 to 100.
    pub score: u8,
    /// Largest contentful paint in the lab run, in milliseconds.
    pub lcp_ms: Option<f64>,
    pub cls: Option<f64>,
    /// Total blocking time in the lab run, in milliseconds.
    pub tbt_ms: Option<f64>,
    /// Chrome's verdict from real visitors (FAST, AVERAGE or SLOW), when it has
    /// enough of them.
    pub field: Option<String>,
}

/// Reads a PageSpeed answer, or says why there's no score in it.
pub fn parse(strategy: Strategy, status: u16, body: &str) -> Result<Speed, String> {
    let json: Value = serde_json::from_str(body)
        .map_err(|_| format!("PageSpeed answered {status} with something that isn't JSON"))?;
    if let Some(error) = json.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("no message");
        let first = message.lines().next().unwrap_or(message);
        return Err(format!("PageSpeed answered {status}: {first}"));
    }
    let lighthouse = &json["lighthouseResult"];
    let score = lighthouse["categories"]["performance"]["score"]
        .as_f64()
        .ok_or("PageSpeed gave no performance score")?;
    let audit = |id: &str| lighthouse["audits"][id]["numericValue"].as_f64();
    Ok(Speed {
        strategy,
        score: (score * 100.0).round().clamp(0.0, 100.0) as u8,
        lcp_ms: audit("largest-contentful-paint"),
        cls: audit("cumulative-layout-shift"),
        tbt_ms: audit("total-blocking-time"),
        field: json["loadingExperience"]["overall_category"]
            .as_str()
            .filter(|c| *c != "NONE")
            .map(str::to_owned),
    })
}

impl Speed {
    /// One line for the report: `phone 72 (LCP 3.1 s, CLS 0.02, TBT 210 ms; real visitors AVERAGE)`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(v) = self.lcp_ms {
            parts.push(format!("LCP {:.1} s", v / 1000.0));
        }
        if let Some(v) = self.cls {
            parts.push(format!("CLS {v:.2}"));
        }
        if let Some(v) = self.tbt_ms {
            parts.push(format!("TBT {v:.0} ms"));
        }
        let mut line = format!("{} {}", self.strategy.label(), self.score);
        if !parts.is_empty() {
            line += &format!(" ({}", parts.join(", "));
            if let Some(field) = &self.field {
                line += &format!("; real visitors {field}");
            }
            line += ")";
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_request() {
        assert_eq!(
            request("https://a.test/", Strategy::Mobile, None),
            "https://www.googleapis.com/pagespeedonline/v5/runPagespeed?url=https%3A%2F%2Fa.test%2F&strategy=mobile&category=performance"
        );
        assert!(request("https://a.test/", Strategy::Desktop, Some("K")).ends_with("&key=K"));
    }

    #[test]
    fn reads_a_score() {
        let body = r#"{"loadingExperience":{"overall_category":"AVERAGE"},
          "lighthouseResult":{"categories":{"performance":{"score":0.724}},
          "audits":{"largest-contentful-paint":{"numericValue":3112.4},
                    "cumulative-layout-shift":{"numericValue":0.021},
                    "total-blocking-time":{"numericValue":210.2}}}}"#;
        let s = parse(Strategy::Mobile, 200, body).unwrap();
        assert_eq!(s.score, 72);
        assert_eq!(
            s.summary(),
            "phone 72 (LCP 3.1 s, CLS 0.02, TBT 210 ms; real visitors AVERAGE)"
        );
    }

    #[test]
    fn reads_a_quota_error() {
        let body = r#"{"error":{"code":429,"message":"Quota exceeded for quota metric 'Queries'.\nMore"}}"#;
        assert_eq!(
            parse(Strategy::Desktop, 429, body),
            Err("PageSpeed answered 429: Quota exceeded for quota metric 'Queries'.".into())
        );
    }
}
