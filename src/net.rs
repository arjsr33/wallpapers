//! HTTPS requests use an HTTP CONNECT proxy when configured. Keep a
//! separate direct connection pool for explicit exclusions.
use anyhow::{Result, bail, ensure};
use std::time::Duration;
use url::Url;

#[derive(Clone)]
pub struct Client {
    direct: ureq::Agent,
    proxy: Option<Result<ureq::Agent, ()>>,
    exclusions: String,
}

fn pool() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new()
        .user_agent(crate::bing::USER_AGENT)
        .timeout(Duration::from_secs(25))
        .timeout_connect(Duration::from_secs(8))
        .max_idle_connections(2)
        .max_idle_connections_per_host(1)
        // Check scheme and proxy exclusions again at every hop.
        .redirects(0)
        .try_proxy_from_env(false)
}

fn excludes(list: &str, url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.');
    list.split(',').map(str::trim).any(|entry| {
        if entry == "*" {
            return true;
        }
        let domain = match entry.rsplit_once(':') {
            Some((name, port)) if !entry.ends_with(']') => {
                if port.parse::<u16>().ok() != url.port_or_known_default() {
                    return false;
                }
                name
            }
            _ => entry,
        };
        let domain = domain
            .strip_prefix("*.")
            .unwrap_or(domain)
            .trim_matches('.')
            .to_ascii_lowercase();
        !domain.is_empty()
            && (host == domain
                || (matches!(url.host(), Some(url::Host::Domain(_)))
                    && host
                        .strip_suffix(&domain)
                        .is_some_and(|prefix| prefix.ends_with('.'))))
    })
}

fn configured(value: &str) -> Result<ureq::Agent, ()> {
    let address = if value.contains("://") {
        value.into()
    } else {
        format!("http://{value}")
    };
    let url = Url::parse(&address).map_err(|_| ())?;
    if url.scheme() != "http"
        || !url.has_host()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || address.chars().any(char::is_control)
        || matches!(url.host(), Some(url::Host::Ipv6(_)))
        || url.port() == Some(0)
    {
        return Err(());
    }
    let proxy = ureq::Proxy::new(address).map_err(|_| ())?;
    Ok(pool().proxy(proxy).build())
}

impl Client {
    pub fn new() -> Self {
        let read = |keys: &[&str]| {
            keys.iter().find_map(|key| {
                std::env::var_os(key)
                    .map(|v| v.to_string_lossy().trim().to_owned())
                    .filter(|v| !v.is_empty())
            })
        };
        let setting =
            read(&["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"]).or_else(|| {
                if std::env::var_os("REQUEST_METHOD").is_none() {
                    read(&["http_proxy", "HTTP_PROXY"])
                } else {
                    None
                }
            });
        Self {
            direct: pool().build(),
            proxy: setting.as_deref().map(configured),
            exclusions: read(&["no_proxy", "NO_PROXY"]).unwrap_or_default(),
        }
    }

    pub fn get(&self, url: &Url) -> Result<ureq::Request> {
        ensure!(
            url.scheme() == "https"
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none(),
            "Only HTTPS URLs are supported"
        );
        let agent = match &self.proxy {
            None => &self.direct,
            Some(_) if excludes(&self.exclusions, url) => &self.direct,
            Some(Ok(agent)) => agent,
            Some(Err(_)) => bail!("Invalid proxy configuration. Use an HTTP CONNECT proxy."),
        };
        Ok(agent.get(url.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusions_use_domain_boundaries_and_ports() {
        let u = Url::parse("https://tile.loc.gov/a").unwrap();
        for yes in ["*", "other.org,.LOC.gov", "tile.loc.gov:443", "*.loc.gov"] {
            assert!(excludes(yes, &u));
        }
        for no in ["", "oc.gov", "tile.loc.gov:80", "foo.tile.loc.gov"] {
            assert!(!excludes(no, &u));
        }
        assert!(!excludes("0.1", &Url::parse("https://127.0.0.1").unwrap()));
    }

    #[test]
    fn invalid_proxy_never_falls_through_or_prints_secrets() {
        let client = Client {
            direct: pool().build(),
            proxy: Some(configured("socks5://user:secret@localhost:9")),
            exclusions: "example.org".into(),
        };
        let error = client
            .get(&Url::parse("https://example.net/").unwrap())
            .err()
            .unwrap();
        assert!(!format!("{error:#}").contains("secret"));
        assert!(
            client
                .get(&Url::parse("https://example.org/").unwrap())
                .is_ok()
        );
        assert!(
            client
                .get(&Url::parse("http://example.org/").unwrap())
                .is_err()
        );
    }
}
