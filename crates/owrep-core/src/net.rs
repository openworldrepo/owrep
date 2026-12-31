use std::sync::LazyLock;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig};
use ureq::Agent;

use crate::{set_aside, Error, Result};

const LIMIT: u64 = 200 * 1024 * 1024;

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(600)))
        .user_agent(concat!("owrep/", env!("CARGO_PKG_VERSION")))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

/// Downloads a file that can be had elsewhere too, so there is no waiting for a server that does not answer.
pub(crate) fn download_soon(url: &str) -> Result<Vec<u8>> {
    let request = AGENT.get(url).config().timeout_connect(Some(Duration::from_secs(8))).build();
    let read = || request.call()?.body_mut().with_config().limit(LIMIT).read_to_vec();
    read().map_err(|e| failed(url, &e))
}

fn failed(url: &str, e: &ureq::Error) -> Error {
    if temporary(e) {
        set_aside(url);
    }
    Error::Network(format!("could not download {url}: {e}"))
}

/// Downloads a file. A busy server or a dropped connection gets two more tries.
pub fn download(url: &str) -> Result<Vec<u8>> {
    let mut waits = [1, 4].into_iter();
    loop {
        match attempt(url) {
            Ok(data) => return Ok(data),
            Err(e) => match waits.next().filter(|_| temporary(&e)) {
                Some(seconds) => std::thread::sleep(Duration::from_secs(seconds)),
                None => return Err(failed(url, &e)),
            },
        }
    }
}

fn temporary(e: &ureq::Error) -> bool {
    !matches!(e, ureq::Error::StatusCode(code) if *code != 429 && *code < 500)
}

fn attempt(url: &str) -> std::result::Result<Vec<u8>, ureq::Error> {
    AGENT.get(url).call()?.body_mut().with_config().limit(LIMIT).read_to_vec()
}
