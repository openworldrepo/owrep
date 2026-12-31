//! Downloads the files of an edition into the library folder, where owrep-core finds them.
//!
//! The engine can download by itself, but does not report progress and cannot be stopped.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

use owrep_core::{addresses, set_aside, worth_waiting, Edition, SEPARATOR};
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::Agent;

const AT_ONCE: usize = 8;
/// How long a server may take to answer the call: one of several, and the last one.
const SOON: Duration = Duration::from_secs(8);
const PATIENT: Duration = Duration::from_secs(20);

/// Why a download ended without a file. The page has a sentence for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Offline,
    Cancelled,
    Other,
}

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let roots = if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier };
    Agent::config_builder()
        .timeout_recv_body(Some(Duration::from_secs(900)))
        .user_agent(concat!("owrep-app/", env!("CARGO_PKG_VERSION")))
        .tls_config(TlsConfig::builder().root_certs(roots).build())
        .build()
        .into()
});

pub fn file(home: &Path, edition: &Edition) -> Option<PathBuf> {
    let sum = edition.checksum_sha256.as_ref()?;
    let valid = sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then(|| home.join("files").join(sum))
}

/// Downloads an edition unless it is there. `progress` gets the bytes read so far.
pub fn download(
    home: &Path,
    edition: &Edition,
    stop: &AtomicBool,
    progress: &(dyn Fn(u64) + Sync),
) -> Result<(), Failure> {
    let target = file(home, edition).ok_or(Failure::Other)?;
    if target.exists() {
        return Ok(());
    }
    let done = AtomicU64::new(0);
    let mut failure = Failure::Other;
    let places = addresses(edition);
    for (i, files) in places.iter().enumerate() {
        done.store(0, Ordering::Relaxed);
        // If GitHub does not answer, the text comes from the copy on Hugging Face or from its own archive.
        let last = worth_waiting(&places, i);
        let get = |url: &str| match last {
            true => fetch(url, stop, &done, progress),
            false => attempt(url, SOON, stop, &done, progress),
        };
        match all(files, &get).and_then(|data| keep(&target, edition, &data)) {
            Ok(()) => return Ok(()),
            Err(Failure::Cancelled) => return Err(Failure::Cancelled),
            Err(e) => failure = e,
        }
    }
    Err(failure)
}

/// The files of an edition as one, some of them loaded at the same time.
fn all(
    files: &[String],
    get: &(dyn Fn(&str) -> Result<Vec<u8>, Failure> + Sync),
) -> Result<Vec<u8>, Failure> {
    let mut parts = Vec::with_capacity(files.len());
    for urls in files.chunks(AT_ONCE) {
        let some: Result<Vec<_>, Failure> = std::thread::scope(|scope| {
            let jobs: Vec<_> = urls.iter().map(|url| scope.spawn(move || get(url))).collect();
            jobs.into_iter().map(|job| job.join().unwrap_or(Err(Failure::Other))).collect()
        });
        parts.extend(some?);
    }
    Ok(parts.join(SEPARATOR))
}

fn keep(target: &Path, edition: &Edition, data: &[u8]) -> Result<(), Failure> {
    let sum: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    if edition.checksum_sha256.as_ref() != Some(&sum) {
        return Err(Failure::Other);
    }
    let folder = target.parent().ok_or(Failure::Other)?;
    let part = target.with_extension("part");
    fs::create_dir_all(folder)
        .and_then(|()| fs::write(&part, data))
        .and_then(|()| fs::rename(&part, target))
        .map_err(|_| Failure::Other)
}

fn fetch(
    url: &str,
    stop: &AtomicBool,
    done: &AtomicU64,
    progress: &(dyn Fn(u64) + Sync),
) -> Result<Vec<u8>, Failure> {
    let mut waits = [1, 2, 4].into_iter();
    loop {
        let before = done.load(Ordering::Relaxed);
        match attempt(url, PATIENT, stop, done, progress) {
            Err(Failure::Offline) => match waits.next() {
                Some(seconds) => {
                    done.fetch_min(before, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_secs(seconds));
                }
                None => return Err(Failure::Offline),
            },
            other => return other,
        }
    }
}

fn attempt(
    url: &str,
    patience: Duration,
    stop: &AtomicBool,
    done: &AtomicU64,
    progress: &(dyn Fn(u64) + Sync),
) -> Result<Vec<u8>, Failure> {
    let request = AGENT.get(url).config().timeout_connect(Some(patience)).build();
    let mut response = request.call().map_err(|e| match e {
        ureq::Error::StatusCode(code) if code != 429 && code < 500 => Failure::Other,
        _ => {
            set_aside(url);
            Failure::Offline
        }
    })?;
    let mut body = response.body_mut().as_reader();
    let mut data = Vec::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        let n = body.read(&mut chunk).map_err(|_| Failure::Offline)?;
        if n == 0 {
            return Ok(data);
        }
        data.extend_from_slice(&chunk[..n]);
        progress(done.fetch_add(n as u64, Ordering::Relaxed) + n as u64);
    }
}
