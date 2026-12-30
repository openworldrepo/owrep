//! `owr upgrade`: brings in the latest version of the program the way it was installed.
//!
//! The package manager that installed it does the work, so that its records stay right. Only a
//! program downloaded from a release replaces itself.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, OnceLock};
use std::{env, fmt, fs, io};

use owrep_core::{download, Error, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const NAME: &str = "owrep";
const NPM_NAME: &str = "owrep";
const REPOSITORY: &str = "https://github.com/openworldrepo/owrep";
/// Set by the npm package, which starts npm itself once this program has ended.
const FROM_NPM: &str = "OWREP_NPM";
/// Tells the npm package that there is a newer version to install.
const GO_ON: u8 = 75;
const NOW: &str = env!("CARGO_PKG_VERSION");

static PYTHON: OnceLock<PathBuf> = OnceLock::new();
/// This program. Linux gives it another name once its file has been replaced.
static PROGRAM: LazyLock<Option<PathBuf>> = LazyLock::new(|| env::current_exe().ok());

/// Says that the program runs inside this Python.
pub fn set_python(python: &Path) {
    // On Windows shortcuts use the one without a console, where pip would say nothing.
    let quiet = python.file_name().is_some_and(|n| n.eq_ignore_ascii_case("pythonw.exe"));
    let _ = PYTHON.set(if quiet { python.with_file_name("python.exe") } else { python.to_owned() });
}

/// A command for the package manager, as it is run and as it is shown.
struct Call {
    program: PathBuf,
    args: Vec<String>,
    folder: Option<PathBuf>,
}

impl Call {
    fn new(program: impl Into<PathBuf>, args: &[&str]) -> Call {
        Call { program: program.into(), args: args.iter().map(|a| a.to_string()).collect(), folder: None }
    }

    fn run(&self, quiet: bool) -> io::Result<bool> {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        if let Some(folder) = &self.folder {
            command.current_dir(folder);
        }
        if quiet {
            command.stdout(Stdio::null());
        }
        Ok(command.status()?.success())
    }
}

impl fmt::Display for Call {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let program = self.program.to_string_lossy();
        for (n, word) in std::iter::once(&*program).chain(self.args.iter().map(|a| &**a)).enumerate() {
            let gap = if n > 0 { " " } else { "" };
            match word.contains(' ') {
                true => write!(f, "{gap}\"{word}\"")?,
                false => write!(f, "{gap}{word}")?,
            }
        }
        Ok(())
    }
}

/// How the program came to this computer.
enum Way {
    /// A package manager, its command, and what to try if the version was fixed at installation.
    Manager {
        name: &'static str,
        call: Call,
        instead: Option<String>,
    },
    Npm,
    /// The program from a release, on its own.
    Alone(PathBuf),
}

impl Way {
    fn find() -> Result<Way> {
        if let Some(python) = PYTHON.get() {
            return python_way(python);
        }
        if env::var_os(FROM_NPM).is_some() {
            return Ok(Way::Npm);
        }
        let program = own()?.to_owned();
        let program = fs::canonicalize(&program).unwrap_or(program);
        if program.components().any(|c| c.as_os_str() == "node_modules") {
            return Err(Error::Invalid(format!("installed with npm: npm install -g {NPM_NAME}@latest")));
        }
        let folder = program.parent().unwrap_or(Path::new("."));
        if folder.join(".cargo-lock").exists() {
            return Err(Error::Invalid(
                "this program was built from its source: git pull, then build it again".into(),
            ));
        }
        let root = plain(folder.parent().unwrap_or(folder));
        let kept = fs::read_to_string(root.join(".crates.toml")).unwrap_or_default();
        if kept.contains(&format!("\"{NAME} ")) {
            let cargo = root.join("bin").join(format!("cargo{}", env::consts::EXE_SUFFIX));
            let cargo = if on_path("cargo") || !cargo.exists() { "cargo".into() } else { cargo };
            let place = root.to_string_lossy();
            let call = Call::new(cargo, &["install", NAME, "--locked", "--root", &place]);
            return Ok(Way::Manager { name: "cargo", call, instead: None });
        }
        Ok(Way::Alone(program))
    }

    fn name(&self) -> &'static str {
        match self {
            Way::Manager { name, .. } => name,
            Way::Npm => "npm",
            Way::Alone(_) => "release",
        }
    }

    /// The latest version in the place that this way of installing takes it from.
    fn latest(&self) -> Result<String> {
        let version = match self {
            Way::Manager { name: "cargo", .. } => {
                let lines = get(&format!("https://index.crates.io/{}/{}/{NAME}", &NAME[..2], &NAME[2..4]))?;
                let lines = String::from_utf8_lossy(&lines).into_owned();
                let kept = lines.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok());
                kept.filter(|v| v["yanked"] != true).filter_map(|v| version(&v["vers"])).max()
            }
            Way::Manager { .. } => {
                let page: Value =
                    serde_json::from_slice(&get(&format!("https://pypi.org/pypi/{NAME}/json"))?)?;
                version(&page["info"]["version"])
            }
            Way::Npm => {
                let page = get(&format!("https://registry.npmjs.org/{NPM_NAME}/latest"))?;
                version(&serde_json::from_slice::<Value>(&page)?["version"])
            }
            Way::Alone(_) => {
                let sums = String::from_utf8_lossy(&get(&sums())?).into_owned();
                let names = sums.lines().filter_map(|l| l.split_whitespace().nth(1));
                names.filter_map(|n| parts(n.strip_prefix("owr-")?.split('-').next()?)).max()
            }
        };
        let [a, b, c] = version.ok_or_else(|| Error::Network("the server sent no version number".into()))?;
        Ok(format!("{a}.{b}.{c}"))
    }
}

fn own() -> io::Result<&'static Path> {
    PROGRAM.as_deref().ok_or_else(|| io::Error::other("this program has no file"))
}

fn get(url: &str) -> Result<Vec<u8>> {
    download(url)
}

fn sums() -> String {
    format!("{REPOSITORY}/releases/latest/download/SHA256SUMS")
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let numbers: Vec<u32> = version.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    numbers.try_into().ok()
}

fn version(value: &Value) -> Option<[u32; 3]> {
    parts(value.as_str()?)
}

/// Windows writes resolved paths as `\\?\C:\…`, which other programs do not understand.
fn plain(path: &Path) -> PathBuf {
    path.to_str().and_then(|p| p.strip_prefix(r"\\?\")).map_or_else(|| path.to_owned(), PathBuf::from)
}

fn on_path(program: &str) -> bool {
    let name = format!("{program}{}", env::consts::EXE_SUFFIX);
    env::var_os("PATH").is_some_and(|all| env::split_paths(&all).any(|folder| folder.join(&name).is_file()))
}

/// What Python knows about its copy of the package.
const PROBE: &str = r#"
import importlib.metadata, importlib.util, json, os, site, sys, sysconfig
package = importlib.metadata.distribution(sys.argv[1])
real = lambda path: os.path.normcase(os.path.realpath(path))
print(json.dumps({
    "prefix": sys.prefix,
    "own": sys.prefix != sys.base_prefix,
    "installer": (package.read_text("INSTALLER") or "").strip(),
    "pip": importlib.util.find_spec("pip") is not None,
    "user": bool(site.ENABLE_USER_SITE) and real(package.locate_file("")) == real(site.getusersitepackages()),
    "managed": os.path.exists(os.path.join(sysconfig.get_path("stdlib"), "EXTERNALLY-MANAGED")),
}))"#;

fn python_way(python: &Path) -> Result<Way> {
    // Python looks for modules in the folder it is started in, so that is not the reader's.
    let folder = python.parent().map(Path::to_owned);
    let mut probe = Command::new(python);
    probe.args(["-c", PROBE, NAME]);
    if let Some(folder) = &folder {
        probe.current_dir(folder);
    }
    let said = probe.stderr(Stdio::null()).output()?.stdout;
    let said: Value = serde_json::from_slice(&said)
        .map_err(|_| Error::Invalid(format!("{} does not know the package {NAME}", python.display())))?;
    let is = |key: &str| said[key] == true;
    let prefix = PathBuf::from(said["prefix"].as_str().unwrap_or_default());
    let place = prefix.file_name().unwrap_or_default().to_string_lossy();
    let manager = |name, call, instead| Ok(Way::Manager { name, call, instead });

    if prefix.join("pipx_metadata.json").exists() && on_path("pipx") {
        let mut args = vec!["upgrade", &place];
        if prefix.starts_with("/opt/pipx") {
            args.push("--global");
        }
        let instead = format!("pipx install --force {NAME}");
        return manager("pipx", Call::new("pipx", &args), Some(instead));
    }
    if prefix.join("uv-receipt.toml").exists() && on_path("uv") {
        let args = ["tool", "upgrade", &place, "--no-cache"];
        return manager("uv", Call::new("uv", &args), Some(format!("uv tool install {NAME}@latest")));
    }
    let installer = said["installer"].as_str().unwrap_or_default();
    if !["pip", "uv", ""].contains(&installer) {
        return Err(Error::Invalid(format!("{NAME} was installed by {installer}, which has to upgrade it")));
    }
    let shown = python.to_string_lossy();
    // The package has no dependencies, so nothing of the system is touched.
    let managed = is("managed") && !is("own");
    if is("pip") {
        let mut args = vec!["-m", "pip", "install", "--disable-pip-version-check", "--upgrade"];
        args.extend(is("user").then_some("--user"));
        args.extend(managed.then_some("--break-system-packages"));
        args.push(NAME);
        return manager("pip", Call { folder, ..Call::new(python, &args) }, None);
    }
    if on_path("uv") {
        let mut args = vec!["pip", "install", "--python", &shown, "--upgrade", "--refresh-package", NAME];
        args.extend(managed.then_some("--break-system-packages"));
        args.push(NAME);
        return manager("uv", Call::new("uv", &args), None);
    }
    Err(Error::Invalid(format!("{shown} has no pip. Upgrade {NAME} with the tool that installed it")))
}

/// Looks for a newer version, and installs it unless `check` is set. Returns the exit code.
pub fn run(check: bool, as_json: bool) -> Result<u8> {
    let way = Way::find()?;
    let latest = way.latest()?;
    let newer = parts(&latest) > parts(NOW);
    let command = match &way {
        Way::Manager { call, .. } => Some(call.to_string()),
        _ => None,
    };
    let told = |upgraded: bool| {
        let facts = json!({
            "installed": if upgraded { &latest } else { NOW }, "latest": latest, "newer": newer && !upgraded,
            "upgraded": upgraded, "installer": way.name(), "command": command,
        });
        println!("{facts}");
    };
    if !newer || check {
        if as_json {
            told(false);
        } else if newer {
            println!("{NAME} {latest} is available, you have {NOW}");
            println!("owr upgrade installs it{}", command.map(|c| format!(": {c}")).unwrap_or_default());
        } else {
            println!("{NAME} {NOW} is the latest version");
        }
        return Ok(0);
    }
    if !as_json {
        println!("{NAME} {NOW} -> {latest}");
    }
    match &way {
        Way::Npm => return Ok(GO_ON),
        Way::Alone(program) => replace(program, &latest)?,
        Way::Manager { name, call, instead } => {
            if !as_json {
                println!("Running {call}");
                if *name == "cargo" {
                    println!("cargo builds the program, which takes a few minutes");
                }
            }
            let done = if *name == "cargo" { build(call, as_json)? } else { started(call, as_json)? };
            if !done {
                return Err(Error::Invalid(format!("{name} could not install it, {NAME} is still {NOW}")));
            }
            let found = installed();
            if found.as_deref() != Some(&*latest) {
                let hint = instead.as_ref().map(|i| format!(". If its version was fixed, run {i}"));
                let found = found.unwrap_or_else(|| NOW.into());
                return Err(Error::Invalid(format!("{NAME} is still {found}{}", hint.unwrap_or_default())));
            }
        }
    }
    if as_json {
        told(true);
    } else {
        println!("{NAME} is now {latest}");
    }
    Ok(0)
}

fn started(call: &Call, quiet: bool) -> Result<bool> {
    call.run(quiet).map_err(|e| Error::Invalid(format!("{} did not start: {e}", call.program.display())))
}

/// The version that starts from now on.
fn installed() -> Option<String> {
    let mut command = match PYTHON.get() {
        Some(python) => {
            let mut command = Command::new(python);
            command.args(["-m", NAME]).current_dir(python.parent()?);
            command
        }
        None => Command::new(own().ok()?),
    };
    let said = command.arg("--version").output().ok()?.stdout;
    Some(String::from_utf8_lossy(&said).split_whitespace().last()?.to_owned())
}

/// Windows lets a running program be renamed, but not replaced.
fn aside(program: &Path) -> PathBuf {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    program.with_file_name(format!("{name}.old"))
}

/// Removes what the last upgrade had to leave on Windows, where it was still running.
pub fn tidy() {
    if cfg!(windows) && PYTHON.get().is_none() {
        if let Ok(program) = own() {
            let _ = fs::remove_file(aside(program));
        }
    }
}

fn build(call: &Call, quiet: bool) -> Result<bool> {
    if !cfg!(windows) {
        return started(call, quiet);
    }
    let program = own()?;
    let old = aside(program);
    fs::rename(program, &old)?;
    let done = started(call, quiet);
    if !program.exists() {
        fs::rename(&old, program)?;
    }
    done
}

/// Puts the program of the latest release in the place of this one.
fn replace(program: &Path, latest: &str) -> Result<()> {
    let system = match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64.tar.gz",
        ("linux", "aarch64") => "linux-arm64.tar.gz",
        ("macos", "x86_64") => "darwin-x64.tar.gz",
        ("macos", "aarch64") => "darwin-arm64.tar.gz",
        ("windows", _) => "win32-x64.zip",
        _ => {
            let way = format!("releases have no program for this system: cargo install {NAME}");
            return Err(Error::Invalid(way));
        }
    };
    let name = format!("owr-{latest}-{system}");
    let sums = String::from_utf8_lossy(&get(&sums())?).into_owned();
    let Some(sum) =
        sums.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, n)| n.trim() == name)
    else {
        return Err(Error::NotFound(format!("release {latest} has no {name}")));
    };
    let data = get(&format!("{REPOSITORY}/releases/download/v{latest}/{name}"))?;
    let own: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if own != sum.0 {
        return Err(Error::Checksum(format!("{name} does not match its published checksum")));
    }
    let new = if system.ends_with("zip") { unzip(&data, "owr.exe") } else { untar(&data, "owr") };
    let new = new.ok_or_else(|| Error::Invalid(format!("{name} cannot be read")))?;
    put(program, &new).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => {
            let who = if cfg!(windows) { "as an administrator" } else { "with sudo" };
            Error::Invalid(format!(
                "no permission to write {}. Run owr upgrade {who}",
                plain(program).display()
            ))
        }
        _ => e.into(),
    })
}

fn put(program: &Path, data: &[u8]) -> io::Result<()> {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let part = program.with_file_name(format!("{name}.{}.part", std::process::id()));
    let written = (|| {
        fs::write(&part, data)?;
        fs::set_permissions(&part, fs::metadata(program)?.permissions())?;
        if cfg!(windows) {
            let old = aside(program);
            fs::rename(program, &old)?;
            return fs::rename(&part, program).inspect_err(|_| {
                let _ = fs::rename(&old, program);
            });
        }
        fs::rename(&part, program)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

fn untar(data: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut all = Vec::new();
    flate2::read::GzDecoder::new(data).read_to_end(&mut all).ok()?;
    let mut at = 0;
    while let Some(head) = all.get(at..at + 512) {
        let text = |from: usize, to: usize| {
            String::from_utf8_lossy(&head[from..to]).trim_matches(['\0', ' ']).to_owned()
        };
        if head[0] == 0 {
            break;
        }
        let size = usize::from_str_radix(&text(124, 136), 8).ok()?;
        if text(0, 100).trim_start_matches("./") == name {
            return all.get(at + 512..at + 512 + size).map(<[u8]>::to_vec);
        }
        at += 512 + size.div_ceil(512) * 512;
    }
    None
}

fn unzip(data: &[u8], name: &str) -> Option<Vec<u8>> {
    let number = |at: usize, bytes: usize| -> Option<usize> {
        Some(data.get(at..at + bytes)?.iter().rev().fold(0, |n, b| (n << 8) | usize::from(*b)))
    };
    // The list of files stands at the end.
    let end = data.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let mut at = number(end + 16, 4)?;
    for _ in 0..number(end + 10, 2)? {
        let (method, packed, named) = (number(at + 10, 2)?, number(at + 20, 4)?, number(at + 28, 2)?);
        if data.get(at + 46..at + 46 + named)? == name.as_bytes() {
            let head = number(at + 42, 4)?;
            let from = head + 30 + number(head + 26, 2)? + number(head + 28, 2)?;
            let body = data.get(from..from + packed)?;
            let mut out = Vec::new();
            match method {
                0 => out.extend(body),
                8 => drop(flate2::read::DeflateDecoder::new(body).read_to_end(&mut out).ok()?),
                _ => return None,
            }
            return Some(out);
        }
        at += 46 + named + number(at + 30, 2)? + number(at + 32, 2)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn versions_are_compared_by_number() {
        assert!(parts("0.1.10") > parts("0.1.9"));
        assert!(parts("0.1.1-beta").is_none());
    }

    #[test]
    fn the_program_is_taken_out_of_an_archive() {
        let mut all = Vec::new();
        for (name, data) in [("./README.md", &b"read"[..]), ("./owr", &[7; 700])] {
            let mut head = [0u8; 512];
            head[..name.len()].copy_from_slice(name.as_bytes());
            head[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            all.extend(head);
            all.extend(data);
            all.resize(all.len().next_multiple_of(512), 0);
        }
        all.resize(all.len() + 1024, 0);
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(&all).unwrap();
        let packed = packed.finish().unwrap();
        assert_eq!(untar(&packed, "owr").unwrap(), [7; 700]);
        assert!(untar(&packed, "other").is_none());
    }

    #[test]
    fn commands_are_shown_as_they_are_typed() {
        let call = Call::new("C:/Program Files/python.exe", &["-m", "pip"]);
        assert_eq!(call.to_string(), "\"C:/Program Files/python.exe\" -m pip");
    }
}
