//! Where to connect and as whom.

use std::fmt;

use url::Url;

use crate::error::{Error, Result};

/// An Atlassian Cloud site and the account used to call it.
///
/// Authentication is HTTP Basic with the account e-mail and an API token,
/// which is what Atlassian Cloud supports for scripts on every plan, the free
/// one included. The token is never printed: `Debug` redacts it, and this
/// crate never logs request headers.
#[derive(Clone)]
pub struct AtlassianSite {
    base_url: Url,
    email: String,
    api_token: String,
    custom: bool,
}

impl AtlassianSite {
    /// A Cloud site, `https://<name>.atlassian.net`. Anything else is
    /// rejected: another scheme, host, port, credentials in the URL, or a
    /// path, query or fragment. A trailing slash is fine.
    pub fn new(
        base_url: &str,
        email: impl Into<String>,
        api_token: impl Into<String>,
    ) -> Result<Self> {
        let url = parse(base_url)?;
        let host = url.host_str().unwrap_or_default();
        let name = host.strip_suffix(".atlassian.net").unwrap_or_default();
        let valid = url.scheme() == "https"
            && is_dns_label(name)
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && matches!(url.path(), "" | "/")
            && url.query().is_none()
            && url.fragment().is_none();
        if !valid {
            return Err(Error::InvalidInput(
                "the site URL must look like https://your-site.atlassian.net".into(),
            ));
        }
        Self::build(url, email.into(), api_token.into(), false)
    }

    /// Any `http` or `https` base URL, with no host check. For tests against
    /// a mock server and for proxies in front of a site; production code
    /// should use [`AtlassianSite::new`].
    pub fn with_custom_base_url(
        base_url: &str,
        email: impl Into<String>,
        api_token: impl Into<String>,
    ) -> Result<Self> {
        let url = parse(base_url)?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(Error::InvalidInput(
                "the base URL must be an http or https URL".into(),
            ));
        }
        Self::build(url, email.into(), api_token.into(), true)
    }

    /// Same as [`AtlassianSite::with_custom_base_url`]; reads better in tests.
    pub fn for_testing(
        base_url: &str,
        email: impl Into<String>,
        api_token: impl Into<String>,
    ) -> Result<Self> {
        Self::with_custom_base_url(base_url, email, api_token)
    }

    fn build(mut base_url: Url, email: String, api_token: String, custom: bool) -> Result<Self> {
        let email = email.trim().to_owned();
        let api_token = api_token.trim().to_owned();
        if email.is_empty() || !email.contains('@') {
            return Err(Error::InvalidInput(
                "the account e-mail is missing or malformed".into(),
            ));
        }
        if api_token.is_empty() {
            return Err(Error::InvalidInput("the API token is empty".into()));
        }
        base_url.set_query(None);
        base_url.set_fragment(None);
        Ok(Self {
            base_url,
            email,
            api_token,
            custom,
        })
    }

    /// The base URL, e.g. `https://acme.atlassian.net/`.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// The account e-mail used for Basic auth.
    pub fn email(&self) -> &str {
        &self.email
    }

    /// Whether the site was built with a custom base URL (no host check).
    pub fn is_custom(&self) -> bool {
        self.custom
    }

    pub(crate) fn api_token(&self) -> &str {
        &self.api_token
    }

    /// Builds `<base>/<segments...>`, percent-encoding each segment, so an
    /// issue key or page id can never change the path. Empty, `.` and `..`
    /// segments are refused, since URL normalisation would resolve them.
    pub(crate) fn url(&self, segments: &[&str]) -> Result<Url> {
        if let Some(bad) = segments
            .iter()
            .find(|s| matches!(s.trim(), "" | "." | ".."))
        {
            return Err(Error::InvalidInput(format!(
                "`{bad}` is not a valid key or id"
            )));
        }
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|()| Error::InvalidInput("the base URL cannot have a path".into()))?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }
}

impl fmt::Debug for AtlassianSite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AtlassianSite")
            .field("base_url", &self.base_url.as_str())
            .field("email", &self.email)
            .field("api_token", &"[REDACTED]")
            .field("custom", &self.custom)
            .finish()
    }
}

fn parse(base_url: &str) -> Result<Url> {
    Url::parse(base_url.trim())
        .map_err(|e| Error::InvalidInput(format!("the site URL is not a valid URL: {e}")))
}

fn is_dns_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_cloud_sites() {
        for url in [
            "https://acme.atlassian.net",
            "https://acme.atlassian.net/",
            "  https://qa-hub-demo.atlassian.net  ",
            "https://ACME.atlassian.net",
        ] {
            assert!(
                AtlassianSite::new(url, "qa@example.com", "t").is_ok(),
                "{url}"
            );
        }
    }

    #[test]
    fn rejects_anything_else() {
        for url in [
            "http://acme.atlassian.net",
            "https://atlassian.net",
            "https://acme.atlassian.net.evil.com",
            "https://evil.com/?acme.atlassian.net",
            "https://a.b.atlassian.net",
            "https://acme.atlassian.net:8443",
            "https://user:pass@acme.atlassian.net",
            "https://acme.atlassian.net/wiki",
            "https://acme.atlassian.net/?x=1",
            "acme.atlassian.net",
            "https://-acme.atlassian.net",
        ] {
            assert!(
                matches!(
                    AtlassianSite::new(url, "qa@example.com", "t"),
                    Err(Error::InvalidInput(_))
                ),
                "{url}"
            );
        }
    }

    #[test]
    fn requires_credentials() {
        assert!(AtlassianSite::new("https://acme.atlassian.net", "", "t").is_err());
        assert!(AtlassianSite::new("https://acme.atlassian.net", "not-an-email", "t").is_err());
        assert!(AtlassianSite::new("https://acme.atlassian.net", "qa@example.com", " ").is_err());
    }

    #[test]
    fn custom_base_allows_local_servers_only_over_http_s() {
        assert!(AtlassianSite::for_testing("http://127.0.0.1:9999", "qa@example.com", "t").is_ok());
        assert!(
            AtlassianSite::with_custom_base_url("ftp://127.0.0.1", "qa@example.com", "t").is_err()
        );
    }

    #[test]
    fn debug_redacts_the_token() {
        let site = AtlassianSite::new(
            "https://acme.atlassian.net",
            "qa@example.com",
            "s3cr3t-token",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let printed = format!("{site:?}");
        assert!(!printed.contains("s3cr3t-token"), "{printed}");
        assert!(printed.contains("[REDACTED]"));
        assert!(printed.contains("qa@example.com"));
    }

    #[test]
    fn builds_encoded_urls() {
        let site = AtlassianSite::for_testing("http://127.0.0.1:1/proxy/", "qa@example.com", "t")
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            site.url(&["rest", "api", "3", "issue", "QA-1/../x"])
                .unwrap_or_else(|e| panic!("{e}"))
                .as_str(),
            "http://127.0.0.1:1/proxy/rest/api/3/issue/QA-1%2F..%2Fx"
        );
        for bad in ["..", ".", "", " "] {
            assert!(matches!(
                site.url(&["rest", "api", "3", "issue", bad, "myself"]),
                Err(Error::InvalidInput(_))
            ));
        }
    }
}
