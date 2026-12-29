//! The server's address, as typed and as kept. Plain Rust, so that it is tested without a phone:
//! `rustc --edition 2024 --test src/site.rs`

/// Where the server is: `https://name` or `https://name:port`, with nothing behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Site(String);

impl Site {
    /// Understands what people type: with or without `https://`, capitals, spaces around it, and a
    /// whole address copied from a browser. Anything else is answered with a text to show.
    pub fn read(typed: &str) -> Result<Self, &'static str> {
        const BAD: &str = "That does not look like a web address.";
        let typed = typed.trim();
        let (scheme, rest) = typed.split_once("://").unwrap_or(("https", typed));
        if scheme.eq_ignore_ascii_case("http") {
            return Err("The address has to begin with https://");
        }
        if !scheme.eq_ignore_ascii_case("https") {
            return Err(BAD);
        }
        let server = rest.split(['/', '?', '#']).next().unwrap_or_default().to_lowercase();
        let (name, port) = match server.split_once(':') {
            Some((name, port)) => (name, port.parse::<u16>().map_err(|_| BAD)?),
            None => (server.as_str(), 443),
        };
        let part = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-');
        if !name.split('.').all(part) {
            return Err(BAD);
        }
        Ok(Self(if port == 443 { format!("https://{name}") } else { format!("https://{name}:{port}") }))
    }

    /// Whether this full address is one of the server's own.
    pub fn has(&self, address: &str) -> bool {
        Self::read(address).is_ok_and(|site| site == *self)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::Site;

    #[test]
    fn what_people_type() {
        for (typed, kept) in [
            ("example.com", "https://example.com"),
            ("  Example.COM ", "https://example.com"),
            ("https://example.com/", "https://example.com"),
            ("HTTPS://my-server.example.com/some/page?a=b#c", "https://my-server.example.com"),
            ("example.com:8443", "https://example.com:8443"),
            ("https://example.com:443/", "https://example.com"),
            ("192.168.1.20:8443", "https://192.168.1.20:8443"),
            ("bücher.example", "https://bücher.example"),
        ] {
            assert_eq!(Site::read(typed).unwrap().as_str(), kept, "{typed}");
        }
    }

    #[test]
    fn what_is_refused() {
        assert_eq!(Site::read("http://example.com"), Err("The address has to begin with https://"));
        for typed in [
            "",
            " ",
            "https://",
            "ftp://example.com",
            "my server",
            "a..b",
            ".",
            "a:b",
            "a:70000",
            "me@example.com",
        ] {
            assert_eq!(Site::read(typed), Err("That does not look like a web address."), "{typed}");
        }
    }

    #[test]
    fn whose_address_it_is() {
        let site = Site::read("example.com:8443").unwrap();
        assert!(site.has("https://example.com:8443/a/b?c#d"));
        for other in [
            "https://example.com/",
            "https://www.example.com:8443/",
            "http://example.com:8443/",
            "https://example.com:8443@elsewhere.com/",
            "blob:https://example.com:8443/1",
            "about:blank",
            "mailto:me@example.com",
        ] {
            assert!(!site.has(other), "{other}");
        }
    }
}
