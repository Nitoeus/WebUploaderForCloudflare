use reqwest::Url;

/// The host name as the network knows it: `çiçek.com` becomes `xn--iek-1lah.com`.
/// `None` when the text is not just a host name.
pub fn to_ascii(domain: &str) -> Option<String> {
    let domain = domain.trim();
    if domain.is_empty() || domain.contains(|c: char| c.is_whitespace() || "/\\@:?#%".contains(c)) {
        return None;
    }
    Url::parse(&format!("https://{domain}/")).ok()?.host_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_and_international_domains() {
        assert_eq!(to_ascii("Example.com").as_deref(), Some("example.com"));
        let international = to_ascii("çiçek.com").unwrap();
        assert!(international.starts_with("xn--") && international.ends_with(".com"));
    }

    #[test]
    fn rejects_everything_else() {
        for bad in ["", "a b.com", "x@evil.com", "a.com/path", "a.com:80", "a.com?x", "%41.com"] {
            assert_eq!(to_ascii(bad), None, "{bad}");
        }
    }
}
