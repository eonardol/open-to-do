use std::time::Duration;

#[cfg(not(windows))]
use std::sync::Once;

use anyhow::{Context, Result};
use serde::Deserialize;

pub const RELEASES_URL: &str = "https://github.com/eonardol/open-to-do/releases";
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/eonardol/open-to-do/releases/latest";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(6);
const USER_AGENT: &str = concat!("OpenToDo/", env!("CARGO_PKG_VERSION"));

#[cfg(not(windows))]
static CRYPTO_PROVIDER: Once = Once::new();

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate {
        current: String,
    },
    Available {
        current: String,
        latest: String,
        url: String,
    },
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
}

#[derive(Deserialize)]
struct ReleaseResponse {
    tag_name: String,
    #[serde(default)]
    html_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn check_for_update() -> Result<Option<UpdateInfo>> {
    install_crypto_provider();

    let config = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .user_agent(USER_AGENT);
    #[cfg(windows)]
    let config = config.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    let agent: ureq::Agent = config.build().into();
    let mut response = agent
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .context("richiesta aggiornamenti non riuscita")?;
    let body = response
        .body_mut()
        .read_to_string()
        .context("risposta aggiornamenti non valida")?;
    let release: ReleaseResponse =
        serde_json::from_str(&body).context("risposta aggiornamenti non decodificabile")?;
    let version = release.tag_name.trim_start_matches(['v', 'V']).to_owned();
    if is_newer(&version, current_version()) {
        Ok(Some(UpdateInfo {
            version,
            url: release
                .html_url
                .filter(|url| !url.is_empty())
                .unwrap_or_else(|| RELEASES_URL.to_owned()),
        }))
    } else {
        Ok(None)
    }
}

#[cfg(not(windows))]
#[allow(deprecated)]
fn install_crypto_provider() {
    CRYPTO_PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[cfg(windows)]
fn install_crypto_provider() {}

fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let core = value
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(is_newer("v1.3.0", "1.2.0"));
        assert!(!is_newer("1.2.0", "1.2.0"));
        assert!(!is_newer("1.1.9", "1.2.0"));
        assert!(!is_newer("not-a-version", "1.2.0"));
    }
}
