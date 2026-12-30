//! Secret redaction helpers to ensure tokens, passwords, and keys never leak
//! into terminal output, diagnostic reports, or logs.

/// Replacement marker substituted for detected secret values.
pub const REDACTED: &str = "[REDACTED]";

const TOKEN_PREFIXES: &[&str] = &["gho_", "ghp_", "ghu_", "ghs_", "ghr_", "github_pat_", "sk-"];

const SENSITIVE_KEYS: &[&str] = &[
    "token",
    "password",
    "passwd",
    "secret",
    "api_key",
    "apikey",
    "authorization",
    "recovery_phrase",
];

/// Scrub known token patterns, bearer headers, and sensitive key/value pairs.
pub fn redact_secrets(input: &str) -> String {
    let mut lines = Vec::new();
    for line in input.lines() {
        lines.push(redact_line(line));
    }
    let mut out = lines.join("\n");
    if input.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn redact_line(line: &str) -> String {
    let lower = line.to_ascii_lowercase();

    // Scrub `Bearer <value>` headers.
    if let Some(idx) = lower.find("bearer ") {
        let prefix = &line[..idx + "bearer ".len()];
        let rest = &line[idx + "bearer ".len()..];
        let token_end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';'))
            .unwrap_or(rest.len());
        let tail = &rest[token_end..];
        return format!("{prefix}{REDACTED}{tail}");
    }

    // Scrub key=value / key: value assignments for sensitive keys (allowing optional spaces around sep).
    for key in SENSITIVE_KEYS {
        let mut search_from = 0;
        while let Some(rel_idx) = lower[search_from..].find(key) {
            let idx = search_from + rel_idx;
            let key_end = idx + key.len();
            search_from = key_end;

            let before_ok = idx == 0
                || !line
                    .as_bytes()
                    .get(idx - 1)
                    .copied()
                    .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
            if !before_ok {
                continue;
            }

            let after_key = &line[key_end..];
            let ws_before_sep = after_key.len() - after_key.trim_start().len();
            let rest_after_ws = &after_key[ws_before_sep..];
            if let Some(sep_char) = rest_after_ws.chars().next() {
                if matches!(sep_char, '=' | ':') {
                    let prefix_len = key_end + ws_before_sep + sep_char.len_utf8();
                    let prefix = &line[..prefix_len];
                    let rest = &line[prefix_len..];
                    let leading_ws_len = rest.len() - rest.trim_start().len();
                    let ws = &rest[..leading_ws_len];
                    let value = &rest[leading_ws_len..];
                    if !value.is_empty() {
                        return format!("{prefix}{ws}{REDACTED}");
                    }
                }
            }
        }
    }

    // Scrub standalone token prefixes anywhere in the line.
    let mut result = line.to_string();
    for prefix in TOKEN_PREFIXES {
        while let Some(pos) = result.find(prefix) {
            let after = &result[pos + prefix.len()..];
            let token_len = after
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']')
                })
                .unwrap_or(after.len());
            if token_len == 0 {
                break;
            }
            let end = pos + prefix.len() + token_len;
            result.replace_range(pos..end, REDACTED);
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_github_tokens() {
        let input = "Token: gho_abc123SECRETvalue\nPAT=ghp_999888777\nFine=github_pat_11ABCDEF\n";
        let output = redact_secrets(input);
        assert!(!output.contains("abc123SECRETvalue"));
        assert!(!output.contains("999888777"));
        assert!(!output.contains("11ABCDEF"));
        assert!(output.contains(REDACTED));
    }

    #[test]
    fn redacts_bearer_and_key_value_secrets() {
        let input = "Authorization: Bearer my-secret-jwt-value\napi_key = \"supersecret\"";
        let output = redact_secrets(input);
        assert!(!output.contains("my-secret-jwt-value"));
        assert!(!output.contains("supersecret"));
    }

    #[test]
    fn leaves_normal_text_untouched() {
        let input = "git version 2.55.0.windows.3\nLogged in to github.com account alice";
        assert_eq!(redact_secrets(input), input);
    }
}
