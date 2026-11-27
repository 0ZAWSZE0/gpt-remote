use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde_json::Value;

pub const REDACTION_VERSION: i64 = 1;
pub const REDACTED: &str = "<redacted>";

#[derive(Clone, Debug, Default)]
pub struct Redactor {
    secrets: Vec<String>,
}

impl Redactor {
    pub fn new<I, S>(secrets: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut secrets = secrets
            .into_iter()
            .map(Into::into)
            .filter(|secret| !secret.is_empty())
            .collect::<Vec<_>>();
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        Self { secrets }
    }

    pub fn register<I, S>(&mut self, secrets: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut combined = std::mem::take(&mut self.secrets);
        combined.extend(secrets.into_iter().map(Into::into));
        *self = Self::new(combined);
    }

    pub fn redact(&self, input: &str) -> String {
        let mut redacted = redact_text(input);
        for secret in &self.secrets {
            redacted = redacted.replace(secret, REDACTED);
        }
        redacted
    }
}

pub fn redact_text(input: &str) -> String {
    let headers = header_pattern().replace_all(input, |captures: &Captures<'_>| {
        format!("{}: {REDACTED}", &captures[1])
    });
    let bearer = bearer_pattern().replace_all(&headers, |captures: &Captures<'_>| {
        format!("{} {REDACTED}", &captures[1])
    });
    let query = query_pattern().replace_all(&bearer, |captures: &Captures<'_>| {
        format!("{}{REDACTED}", &captures[1])
    });
    key_value_pattern()
        .replace_all(&query, |captures: &Captures<'_>| {
            format!("{}{REDACTED}", &captures[1])
        })
        .into_owned()
}

pub fn redact_json(value: &mut Value) {
    match value {
        Value::Object(object) => {
            for (key, child) in object {
                if sensitive_key(key) {
                    *child = Value::String(REDACTED.to_string());
                } else {
                    redact_json(child);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_json(item);
            }
        }
        Value::String(text) => *text = redact_text(text),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn sensitive_key(key: &str) -> bool {
    let normalized = key
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    normalized.contains("authorization")
        || normalized.contains("password")
        || normalized.contains("passwd")
        || normalized.contains("passphrase")
        || normalized.contains("secret")
        || normalized.contains("token")
        || normalized.contains("apikey")
        || normalized.contains("cookie")
        || normalized == "session"
        || normalized.contains("sessioncookie")
        || normalized.contains("sessiontoken")
        || normalized == "csrf"
        || normalized == "xsrf"
        || normalized.contains("enrollmentcode")
        || normalized.contains("bootstrapcode")
        || normalized.contains("pairingcode")
}

fn header_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?im)^[ \t]*(authorization|proxy-authorization|proxy-authenticate|www-authenticate|cookie|set-cookie)[ \t]*:[^\r\n]*(?:\r?\n[ \t]+[^\r\n]*)*",
        )
        .expect("valid header redaction pattern")
    })
}

fn bearer_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r#"(?i)\b(Bearer|Basic)\s+[^\s"',;]+"#)
            .expect("valid authorization redaction pattern")
    })
}

fn query_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?i)([?&](?:access[_-]?token|refresh[_-]?token|id[_-]?token|session(?:[_-]?token)?|csrf|xsrf|token|password|passwd|passphrase|secret|enrollment[ _-]?code|enroll[ _-]?code|pairing[ _-]?code|bootstrap[ _-]?code)=)[^&#\s]+",
        )
        .expect("valid query redaction pattern")
    })
}

fn key_value_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r#"(?i)(["']?(?:authorization|proxy-authorization|access[_-]?token|refresh[_-]?token|id[_-]?token|session(?:[_-]?token)?|csrf|xsrf|token|password|passwd|passphrase|secret|api[_-]?key|cookie|enrollment[ _-]?code|enroll[ _-]?code|pairing[ _-]?code|bootstrap[ _-]?code)["']?\s*[:=]\s*)(?:"(?:\\.|[^"])*"|'(?:\\.|[^'])*'|[^\s,;}\]]+)"#,
        )
        .expect("valid key-value redaction pattern")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn redacts_credentials_in_text_and_structured_values() {
        let text = redact_text("Authorization: Bearer abc.def token=one password: two");
        assert!(!text.contains("abc.def"));
        assert!(!text.contains("one"));
        assert!(!text.contains("two"));
        assert!(text.matches(REDACTED).count() >= 1);

        let cookie_text =
            redact_text("Cookie: session=abc123; theme=dark\nSet-Cookie: auth=def456; HttpOnly");
        assert!(!cookie_text.contains("abc123"));
        assert!(!cookie_text.contains("def456"));
        assert!(cookie_text.contains("Cookie: <redacted>"));

        let mut value = json!({
            "token": "secret-token",
            "session": "session-cookie",
            "nested": {"message": "password=hunter2"},
            "safe": true
        });
        redact_json(&mut value);
        assert_eq!(value["token"], REDACTED);
        assert_eq!(value["session"], REDACTED);
        assert!(
            !value["nested"]["message"]
                .as_str()
                .unwrap()
                .contains("hunter2")
        );
        assert_eq!(value["safe"], true);
    }

    #[test]
    fn redacts_headers_json_query_cookies_and_enrollment_codes() {
        let text = concat!(
            "Authorization: Basic dXNlcjpwYXNz\n",
            "Authorization: Bearer top-level-secret\n  folded-secret\n",
            "Cookie: session=cookie-secret\n",
            "Set-Cookie: auth=second-cookie\n",
            "url=https://host/path?token=query-secret&enrollment_code=ABCD-1234&session=query-session-secret&csrf=query-csrf-secret\n",
            "{\"password\":\"json-password\",\"access_token\":\"json-token\",\"session\":\"session-cookie-secret\",\"csrf\":\"csrf-secret\"}\n",
            "{\n  \"password\": \"multiline-secret\"\n}\n",
            "Authorization: Bearer bearer-secret\n",
            "WWW-Authenticate: Basic realm=secure\n",
            "Basic abc!def$ghi%jkl\n",
            "enrollment code: ENROLL-SECRET\n",
        );
        let redacted = redact_text(text);
        for secret in [
            "dXNlcjpwYXNz",
            "top-level-secret",
            "folded-secret",
            "cookie-secret",
            "second-cookie",
            "query-secret",
            "ABCD-1234",
            "json-password",
            "json-token",
            "bearer-secret",
            "query-session-secret",
            "query-csrf-secret",
            "session-cookie-secret",
            "csrf-secret",
            "multiline-secret",
            "abc!def$ghi%jkl",
            "ENROLL-SECRET",
        ] {
            assert!(!redacted.contains(secret), "secret leaked: {secret}");
        }
        assert!(redacted.matches(REDACTED).count() >= 7);
    }

    #[test]
    fn redacts_registered_exact_secrets_without_logging_them() {
        let mut redactor = Redactor::new(["exact-token", "another-token"]);
        redactor.register(["later-runtime-secret"]);
        let redacted = redactor.redact("safe exact-token another-token");
        assert_eq!(redacted, "safe <redacted> <redacted>");
        assert_eq!(
            redactor.redact("before later-runtime-secret after"),
            "before <redacted> after"
        );
    }
}
