//! GitHub REST API client (pure-Rust `rustls-tls`) with secret-safe token handling.

use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, AUTHORIZATION, USER_AGENT};
use reqwest::StatusCode;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};

use progit_core::redact::redact_secrets;
use progit_core::{ProGitError, Result};

/// Default GitHub REST API base URL.
pub const DEFAULT_API_BASE_URL: &str = "https://api.github.com";

/// Minimal repository metadata returned by the GitHub REST API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubRepo {
    /// Repository numeric ID.
    pub id: u64,
    /// Repository short name.
    pub name: String,
    /// Full `owner/name` slug.
    pub full_name: String,
    /// Whether the repository is private.
    pub private: bool,
    /// Default branch name.
    pub default_branch: String,
    /// HTTPS clone URL.
    pub clone_url: String,
    /// SSH clone URL.
    pub ssh_url: String,
}

#[derive(Serialize)]
struct CreateRepoRequest<'a> {
    name: &'a str,
    private: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'a str>,
}

/// Client for minimal GitHub REST API repository operations.
pub struct GithubApiClient {
    http: Client,
    base_url: String,
    token: Option<SecretString>,
}

impl GithubApiClient {
    /// Create a client targeting the official GitHub REST API.
    pub fn new(token: Option<SecretString>) -> Result<Self> {
        Self::with_base_url(DEFAULT_API_BASE_URL, token)
    }

    /// Create a client targeting a custom base URL (useful for tests or GitHub Enterprise).
    pub fn with_base_url(base_url: impl Into<String>, token: Option<SecretString>) -> Result<Self> {
        let http = Client::builder()
            .build()
            .map_err(|err| ProGitError::Process(format!("failed building HTTP client: {err}")))?;
        Ok(Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            token,
        })
    }

    fn apply_headers(
        &self,
        builder: reqwest::blocking::RequestBuilder,
    ) -> reqwest::blocking::RequestBuilder {
        let mut req = builder
            .header(ACCEPT, "application/vnd.github+json")
            .header(
                USER_AGENT,
                format!("progit-pgh/{}", env!("CARGO_PKG_VERSION")),
            )
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(ref secret) = self.token {
            req = req.header(AUTHORIZATION, format!("Bearer {}", secret.expose_secret()));
        }
        req
    }

    /// Fetch repository metadata for `owner/repo`. Returns `Ok(None)` on 404.
    pub fn get_repo(&self, owner: &str, repo: &str) -> Result<Option<GithubRepo>> {
        let url = format!("{}/repos/{owner}/{repo}", self.base_url);
        let resp = self
            .apply_headers(self.http.get(&url))
            .send()
            .map_err(|err| {
                ProGitError::Process(redact_secrets(&format!("GitHub API request failed: {err}")))
            })?;

        match resp.status() {
            StatusCode::NOT_FOUND => Ok(None),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(ProGitError::Process(format!(
                "GitHub API authorization failed (HTTP {})",
                resp.status().as_u16()
            ))),
            status if status.is_success() => resp
                .json::<GithubRepo>()
                .map(Some)
                .map_err(|err| ProGitError::Process(format!("invalid GitHub API JSON: {err}"))),
            status => {
                let body = resp.text().unwrap_or_default();
                Err(ProGitError::Process(redact_secrets(&format!(
                    "GitHub API error (HTTP {}): {}",
                    status.as_u16(),
                    body.chars().take(240).collect::<String>()
                ))))
            }
        }
    }

    /// Create a new GitHub repository for the authenticated user (defaults to private in CLI).
    pub fn create_repo(
        &self,
        name: &str,
        private: bool,
        description: Option<&str>,
    ) -> Result<GithubRepo> {
        let url = format!("{}/user/repos", self.base_url);
        let payload = CreateRepoRequest {
            name,
            private,
            description,
        };
        let resp = self
            .apply_headers(self.http.post(&url).json(&payload))
            .send()
            .map_err(|err| {
                ProGitError::Process(redact_secrets(&format!("GitHub API request failed: {err}")))
            })?;

        let status = resp.status();
        if status.is_success() {
            return resp
                .json::<GithubRepo>()
                .map_err(|err| ProGitError::Process(format!("invalid GitHub API JSON: {err}")));
        }
        let body = resp.text().unwrap_or_default();
        Err(ProGitError::Process(redact_secrets(&format!(
            "GitHub API create_repo failed (HTTP {}): {}",
            status.as_u16(),
            body.chars().take(240).collect::<String>()
        ))))
    }
}

/// Extract `(owner, repo)` from a GitHub HTTPS or SSH remote URL.
pub fn parse_github_repo_slug(remote_url: &str) -> Option<(String, String)> {
    let trimmed = remote_url.trim().trim_end_matches('/');
    let path = if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("http://github.com/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("git@github.com:") {
        rest
    } else {
        trimmed.strip_prefix("ssh://git@github.com/")?
    };

    let clean = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = clean.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn parses_github_remote_urls() {
        assert_eq!(
            parse_github_repo_slug("https://github.com/alice/my-app.git"),
            Some(("alice".to_string(), "my-app".to_string()))
        );
        assert_eq!(
            parse_github_repo_slug("git@github.com:alice/my-app.git"),
            Some(("alice".to_string(), "my-app".to_string()))
        );
        assert_eq!(
            parse_github_repo_slug("ssh://git@github.com/alice/my-app"),
            Some(("alice".to_string(), "my-app".to_string()))
        );
        assert_eq!(
            parse_github_repo_slug("https://gitlab.com/alice/my-app.git"),
            None
        );
    }

    #[test]
    fn api_client_handles_200_404_and_401_without_leaking_token() {
        let listener = match TcpListener::bind("127.0.0.1:0") {
            Ok(l) => l,
            Err(err) => panic!("bind failed: {err}"),
        };
        let addr = match listener.local_addr() {
            Ok(a) => a,
            Err(err) => panic!("local_addr failed: {err}"),
        };

        let server = std::thread::spawn(move || {
            let ok_body = r#"{"id":1,"name":"demo","full_name":"alice/demo","private":true,"default_branch":"main","clone_url":"https://github.com/alice/demo.git","ssh_url":"git@github.com:alice/demo.git"}"#;
            let not_found_body = "{}";
            let unauth_body = r#"{"message":"Bad creds"}"#;
            for (status, body) in [
                ("200 OK", ok_body),
                ("404 Not Found", not_found_body),
                ("401 Unauthorized", unauth_body),
            ] {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 2048];
                    let _ = stream.read(&mut buf);
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        let client = match GithubApiClient::with_base_url(
            format!("http://{addr}"),
            Some(SecretString::from("ghp_SUPERSECRET12345".to_string())),
        ) {
            Ok(c) => c,
            Err(err) => panic!("client failed: {err}"),
        };

        let repo = client.get_repo("alice", "demo").ok().flatten();
        assert_eq!(
            repo.as_ref().map(|r| r.full_name.as_str()),
            Some("alice/demo")
        );
        assert_eq!(repo.as_ref().map(|r| r.private), Some(true));

        let missing = client.get_repo("alice", "nope").ok().flatten();
        assert!(missing.is_none());

        let err = client.get_repo("alice", "secret").err();
        assert!(err.is_some());
        if let Some(e) = err {
            assert!(!e.to_string().contains("SUPERSECRET12345"));
        }

        let _ = server.join();
    }
}
