use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde_json::Value;

pub const REDACTION_VERSION: i64 = 1;
pub const REDACTED: &str = "<redacted>";

pub fn redact_text(input: &str) -> String {
    let authorization = authorization_pattern().replace_all(input, "Bearer <redacted>");
    let credentials = credential_pattern()
        .replace_all(&authorization, |captures: &Captures<'_>| {
            format!("{}={}", &captures[1], REDACTED)
        });
    cookie_pattern()
        .replace_all(&credentials, |captures: &Captures<'_>| {
            format!("{}{}", &captures[1], REDACTED)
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
        || normalized.contains("secret")
        || normalized.contains("token")
        || normalized.contains("apikey")
        || normalized.contains("cookie")
        || normalized.contains("enrollmentcode")
        || normalized.contains("bootstrap")
}

fn cookie_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?i)\b((?:set-)?cookie\s*:\s*)[^\r\n]+")
            .expect("valid cookie redaction pattern")
    })
}

fn authorization_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]+")
            .expect("valid authorization redaction pattern")
    })
}

fn credential_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?i)\b(token|password|secret|authorization|enrollment[_-]?code|api[_-]?key)\s*[:=]\s*[^\s,;]+",
        )
        .expect("valid credential redaction pattern")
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
        assert!(text.matches(REDACTED).count() >= 3);

        let cookie_text =
            redact_text("Cookie: session=abc123; theme=dark\nSet-Cookie: auth=def456; HttpOnly");
        assert!(!cookie_text.contains("abc123"));
        assert!(!cookie_text.contains("def456"));
        assert!(cookie_text.contains("Cookie: <redacted>"));

        let mut value = json!({
            "token": "secret-token",
            "nested": {"message": "password=hunter2"},
            "safe": true
        });
        redact_json(&mut value);
        assert_eq!(value["token"], REDACTED);
        assert!(
            !value["nested"]["message"]
                .as_str()
                .unwrap()
                .contains("hunter2")
        );
        assert_eq!(value["safe"], true);
    }
}
