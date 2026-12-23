use std::sync::LazyLock;

use regex::Regex;

static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\w.+-]+@[\w-]+\.[\w.-]+").expect("valid pattern"));

/// Hides the given secrets and every e-mail address behind `***`.
pub fn redact(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_owned();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        out = out.replace(secret.as_str(), "***");
    }
    EMAIL.replace_all(&out, "***").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_secrets_and_emails() {
        assert_eq!(redact("x abc123 y a@b.com", &["abc123".into()]), "x *** y ***");
    }

    #[test]
    fn ignores_empty_secrets() {
        assert_eq!(redact("hello", &[String::new()]), "hello");
    }

    #[test]
    fn masks_every_occurrence() {
        assert_eq!(redact("tok tok", &["tok".into()]), "*** ***");
    }
}
