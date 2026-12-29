//! The real transport. It asks GitHub over HTTPS with the certificates of
//! Windows, and sends nothing about the computer or its user.

use std::io::{self, Read, Write};
use std::time::Duration;

use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::{FetchError, Transport};

/// The release list, the release files, and where GitHub sends a download.
const HOSTS: [&str; 4] = [
    "api.github.com",
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];
const AGENT_NAME: &str = "alienware-tools-update";
const REDIRECTS: usize = 3;
const CONNECT: Duration = Duration::from_secs(20);
/// For one whole request, a large download on a slow line included.
const WHOLE: Duration = Duration::from_secs(15 * 60);

pub struct GitHub(Agent);

impl GitHub {
    pub fn new() -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .user_agent(AGENT_NAME)
            // Followed here, so that every address is checked.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            // Not from the environment, which any program of the user can set.
            .proxy(None)
            .timeout_connect(Some(CONNECT))
            .timeout_global(Some(WHOLE))
            .build();
        Self(config.into())
    }
}

impl Default for GitHub {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for GitHub {
    fn get(&self, url: &str, to: &mut dyn Write) -> Result<(), FetchError> {
        let mut url = url.to_owned();
        for _ in 0..=REDIRECTS {
            check_address(&url)?;
            let response = self.0.get(&url).call().map_err(network)?;
            let status = response.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                url = response
                    .headers()
                    .get("location")
                    .and_then(|to| to.to_str().ok())
                    .ok_or(FetchError::Status(status))?
                    .to_owned();
                continue;
            }
            if status != 200 {
                return Err(FetchError::Status(status));
            }
            return transfer(&mut response.into_body().into_reader(), to);
        }
        Err(FetchError::Address)
    }
}

fn network(error: impl ToString) -> FetchError {
    FetchError::Network(error.to_string())
}

/// A connection that drops is told apart from a file that cannot be written.
fn transfer(from: &mut dyn Read, to: &mut dyn Write) -> Result<(), FetchError> {
    let mut block = vec![0; 64 * 1024];
    loop {
        match from.read(&mut block) {
            Ok(0) => return Ok(()),
            Ok(read) => to.write_all(&block[..read]).map_err(FetchError::Store)?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(network(error)),
        }
    }
}

/// HTTPS, and exactly one of the known hosts: no port, user or look-alike.
fn check_address(url: &str) -> Result<(), FetchError> {
    let host = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .ok_or(FetchError::Address)?;
    if HOSTS.contains(&host) {
        Ok(())
    } else {
        Err(FetchError::Address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_addresses_of_github_are_asked() {
        assert!(check_address("https://api.github.com/repos/x").is_ok());
        assert!(check_address("https://release-assets.githubusercontent.com/a?b=1").is_ok());
        for url in [
            "http://github.com/x",
            "https://github.com.example.com/x",
            "https://github.com@example.com/x",
            "https://github.com:8443/x",
            "https://example.com/?https://github.com/",
            "/relative",
        ] {
            assert!(check_address(url).is_err(), "{url}");
        }
    }
}
