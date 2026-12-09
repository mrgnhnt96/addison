//! A Google access token for the site's robot account, from the website's
//! `GOOGLE_ADC` login, which borrows the robot and has no key of its own.
//!
//! Two calls: the owner's refresh token buys a short-lived token, and that
//! asks IAM Credentials for a token of the robot's with the scope a job needs.

use serde::Deserialize;
use serde_json::json;

use crate::http::{Http, Request};

pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// Read and write access to Search Console, for submitting a sitemap.
pub const WEBMASTERS: &str = "https://www.googleapis.com/auth/webmasters";

/// Reading Search Console's numbers, for the weekly report.
pub const WEBMASTERS_READONLY: &str = "https://www.googleapis.com/auth/webmasters.readonly";

/// Reading analytics reports and settings, for the weekly report.
pub const ANALYTICS_READONLY: &str = "https://www.googleapis.com/auth/analytics.readonly";

/// Search Console's sites, each followed by its percent-encoded property.
pub const SEARCH_CONSOLE: &str = "https://www.googleapis.com/webmasters/v3/sites";

/// Percent-encodes a whole path segment, `:` and `/` included.
pub fn encode(segment: &str) -> String {
    url::form_urlencoded::byte_serialize(segment.as_bytes()).collect()
}

/// Google's message from an error answer, or nothing when it has none.
pub fn error_message(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value["error"]["message"]
        .as_str()
        .map(str::to_owned)
        .filter(|m| !m.is_empty())
}

/// Google says the API isn't turned on in the Cloud project.
pub fn is_service_disabled(body: &str) -> bool {
    body.contains("SERVICE_DISABLED") || body.contains("has not been used in project")
}

/// An application-default credentials file made with
/// `gcloud auth application-default login --impersonate-service-account=…`.
#[derive(Deserialize)]
struct Adc {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    service_account_impersonation_url: Option<String>,
    #[serde(default)]
    source_credentials: Option<Source>,
    #[serde(default)]
    delegates: Vec<String>,
}

#[derive(Deserialize)]
struct Source {
    client_id: String,
    client_secret: String,
    refresh_token: String,
}

#[derive(Deserialize)]
struct Refreshed {
    access_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Borrowed {
    access_token: String,
}

#[derive(Deserialize, Default)]
struct OAuthError {
    #[serde(default)]
    error: String,
}

/// A token of the robot's carrying `scopes`. `adc` is the login's JSON, as
/// `midna secret exec GOOGLE_ADC` sets `$GOOGLE_ADC`, or a path to it.
pub fn robot_token(http: &dyn Http, adc: &str, scopes: &[&str]) -> Result<String, String> {
    let text = if adc.trim_start().starts_with('{') {
        adc.to_owned()
    } else {
        std::fs::read_to_string(adc.trim())
            .map_err(|_| "the Google login is neither its JSON nor a file that can be read")?
    };
    let adc: Adc = serde_json::from_str(&text)
        .map_err(|_| "the Google login isn't an application-default credentials file")?;
    let (Some(url), Some(source)) = (
        adc.service_account_impersonation_url
            .filter(|_| adc.kind == "impersonated_service_account"),
        adc.source_credentials,
    ) else {
        return Err(format!(
            "the Google login is a {} login; Addison needs one that borrows the robot account (see the site file reference)",
            adc.kind
        ));
    };

    let refreshed = http.send(&Request::new("POST", TOKEN_URL).form(&[
        ("grant_type", "refresh_token"),
        ("client_id", &source.client_id),
        ("client_secret", &source.client_secret),
        ("refresh_token", &source.refresh_token),
    ]))?;
    if !refreshed.is_success() {
        let why: OAuthError = serde_json::from_str(&refreshed.body).unwrap_or_default();
        return Err(if why.error == "invalid_grant" {
            "the owner's Google login has expired or was revoked; the owner signs in again and saves it as the website's GOOGLE_ADC".into()
        } else {
            format!("Google refused the owner's login ({})", refreshed.status)
        });
    }
    let owner: Refreshed = serde_json::from_str(&refreshed.body)
        .map_err(|_| "Google's token answer had no access token")?;

    let borrowed = http.send(
        &Request::new("POST", url.as_str())
            .bearer(&owner.access_token)
            .json(&json!({
                "scope": scopes,
                "delegates": adc.delegates,
                "lifetime": "600s",
            })),
    )?;
    if !borrowed.is_success() {
        let robot = robot_email(&url).unwrap_or("the robot account");
        return Err(match borrowed.status {
            403 => format!(
                "the owner's login can't borrow {robot}; the owner needs the Service Account Token Creator role on it, and the IAM Credentials API must be on"
            ),
            404 => format!("{robot} doesn't exist in the Cloud project"),
            status => format!("Google refused to lend {robot}'s token ({status})"),
        });
    }
    let robot: Borrowed = serde_json::from_str(&borrowed.body)
        .map_err(|_| "IAM Credentials' answer had no access token")?;
    Ok(robot.access_token)
}

/// `…/serviceAccounts/<email>:generateAccessToken` → `<email>`.
fn robot_email(url: &str) -> Option<&str> {
    url.rsplit_once("/serviceAccounts/")?
        .1
        .split_once(':')
        .map(|(email, _)| email)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Script;

    const ADC: &str = include_str!("../tests/fixtures/google/adc-impersonated.json");
    const TOKEN: &str = include_str!("../tests/fixtures/google/oauth-token.json");
    const INVALID_GRANT: &str = include_str!("../tests/fixtures/google/oauth-invalid-grant.json");
    const BORROWED: &str = include_str!("../tests/fixtures/google/generate-access-token.json");
    const DENIED: &str = include_str!("../tests/fixtures/google/generate-access-token-denied.json");
    const IMPERSONATE: &str = "POST https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/addison@alleyway-site.iam.gserviceaccount.com:generateAccessToken";

    #[test]
    fn borrows_the_robot_with_the_scope_asked_for() {
        let http = Script::new(vec![
            ("POST https://oauth2.googleapis.com/token", 200, TOKEN),
            (IMPERSONATE, 200, BORROWED),
        ]);
        let token = robot_token(&http, ADC, &[WEBMASTERS_READONLY, ANALYTICS_READONLY]).unwrap();
        assert_eq!(token, "ya29.robot-test-token");

        let sent = http.sent.borrow();
        let form = sent[0].body.as_deref().unwrap();
        assert!(form.contains("grant_type=refresh_token"), "{form}");
        assert!(form.contains("refresh_token=1%2F%2Ftest-refresh"), "{form}");
        assert!(
            sent[1]
                .headers
                .contains(&("authorization", "Bearer ya29.owner-test-token".into()))
        );
        drop(sent);
        let body = http.body(1);
        assert_eq!(
            body["scope"],
            json!([WEBMASTERS_READONLY, ANALYTICS_READONLY])
        );
    }

    #[test]
    fn an_expired_login_says_to_sign_in_again() {
        let http = Script::new(vec![(
            "POST https://oauth2.googleapis.com/token",
            400,
            INVALID_GRANT,
        )]);
        let err = robot_token(&http, ADC, &[WEBMASTERS]).unwrap_err();
        assert!(err.contains("expired or was revoked"), "{err}");
    }

    #[test]
    fn a_missing_role_names_the_robot() {
        let http = Script::new(vec![
            ("POST https://oauth2.googleapis.com/token", 200, TOKEN),
            (IMPERSONATE, 403, DENIED),
        ]);
        let err = robot_token(&http, ADC, &[WEBMASTERS]).unwrap_err();
        assert!(
            err.contains("can't borrow addison@alleyway-site.iam.gserviceaccount.com"),
            "{err}"
        );
        assert!(err.contains("Token Creator"), "{err}");
    }

    #[test]
    fn a_plain_user_login_is_refused_without_a_call() {
        let http = Script::new(vec![]);
        let adc =
            r#"{"type":"authorized_user","client_id":"x","client_secret":"y","refresh_token":"z"}"#;
        let err = robot_token(&http, adc, &[WEBMASTERS]).unwrap_err();
        assert!(err.contains("authorized_user login"), "{err}");
    }
}
