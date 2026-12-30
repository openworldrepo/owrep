//! Shows the app in a window of the browser that is on the computer.
//!
//! The page is served to this computer only, on a free port. Every command has to carry a key that
//! only the opened page knows, so no other site or user can ask for anything.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{App, PAGE};

/// After the last window is closed the program waits this long, as a page also goes away to load again.
const LEAVE_AFTER: Duration = Duration::from_secs(4);
/// Browsers built on Chromium know every name that ends so as this computer, and name the window after it.
const NAME: &str = "owrep.localhost";
const FIRST_VISIT: Duration = Duration::from_secs(120);
/// A browser opens connections ahead of need and may never use them.
const PATIENCE: Duration = Duration::from_secs(20);
const LONGEST_HEAD: u64 = 32 << 10;
const LONGEST_BODY: u64 = 32 << 20;
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data:; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; \
    frame-ancestors 'none'";

/// How the page is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// In a window of its own if a browser can do that, otherwise in a tab.
    Own,
    Tab,
    /// Only the address is printed.
    None,
}

struct Shared {
    app: App,
    key: String,
    hosts: [String; 2],
    /// Converted texts waiting to be saved by the browser.
    files: Mutex<HashMap<String, (String, Vec<u8>)>>,
    windows: AtomicUsize,
    last_seen: Mutex<Option<Instant>>,
}

/// Runs the app until its window is closed.
pub fn serve(app: App, port: u16, window: Window) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let host = listener.local_addr()?.to_string();
    let named = host.replace("127.0.0.1", NAME);
    let home = app.home();
    let shared = Arc::new(Shared {
        app,
        key: random()?,
        hosts: [host.clone(), named.clone()],
        files: Mutex::default(),
        windows: AtomicUsize::new(0),
        last_seen: Mutex::new(None),
    });
    let address = format!("http://{host}/?key={}", shared.key);
    let served = shared.clone();
    std::thread::spawn(move || {
        // Each connection has a thread of its own, so none can wait for another.
        for stream in listener.incoming().flatten() {
            let shared = served.clone();
            std::thread::spawn(move || {
                let _ = answer(&shared, stream);
            });
        }
    });
    let shown = match window {
        Window::Own => {
            open_window(&address.replace(&host, &named), &home) || open::that_detached(&address).is_ok()
        }
        Window::Tab => open::that_detached(&address).is_ok(),
        Window::None => false,
    };
    let mut out = io::stdout().lock();
    if shown {
        let _ = writeln!(out, "owrep is open. Close its window to leave. If you do not see it: {address}");
    } else {
        let _ = writeln!(out, "Open this address in a browser on this computer: {address}");
    }
    let _ = out.flush();
    drop(out);

    let started = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        if window == Window::None || shared.windows.load(Ordering::Relaxed) > 0 {
            continue;
        }
        let last = shared.last_seen.lock().ok().and_then(|t| *t);
        if last.map_or(started.elapsed() > FIRST_VISIT, |t| t.elapsed() > LEAVE_AFTER) {
            return Ok(());
        }
    }
}

fn random() -> io::Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// What a browser asks for. A connection carries one request.
struct Request {
    stream: TcpStream,
    method: String,
    address: String,
    host: Option<String>,
    key: Option<String>,
    body: Vec<u8>,
}

impl Request {
    fn read(stream: TcpStream) -> io::Result<Request> {
        let broken = || io::Error::from(io::ErrorKind::InvalidData);
        stream.set_read_timeout(Some(PATIENCE))?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut head = reader.by_ref().take(LONGEST_HEAD);
        let mut line = String::new();
        head.read_line(&mut line)?;
        let mut words = line.split_whitespace().map(str::to_owned);
        let (method, address) = (words.next().ok_or_else(broken)?, words.next().ok_or_else(broken)?);
        let (mut host, mut key, mut length) = (None, None, 0);
        loop {
            line.clear();
            if head.read_line(&mut line)? == 0 {
                return Err(broken());
            }
            let Some((name, value)) = line.trim_end().split_once(':') else {
                if line.trim_end().is_empty() {
                    break;
                }
                return Err(broken());
            };
            let value = value.trim();
            match name.to_ascii_lowercase().as_str() {
                "host" => host = Some(value.to_owned()),
                "x-owrep-key" => key = Some(value.to_owned()),
                "content-length" => length = value.parse().map_err(|_| broken())?,
                _ => {}
            }
        }
        if length > LONGEST_BODY {
            return Err(broken());
        }
        let mut body = vec![0; length as usize];
        reader.read_exact(&mut body)?;
        Ok(Request { stream, method, address, host, key, body })
    }

    fn respond(mut self, status: &str, headers: &[(&str, &str)], body: &[u8]) -> io::Result<()> {
        let mut head =
            format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        self.stream.write_all(head.as_bytes())?;
        if self.method != "HEAD" {
            self.stream.write_all(body)?;
        }
        self.stream.flush()
    }

    fn refuse(self) -> io::Result<()> {
        self.respond("403 Forbidden", &[], b"")
    }

    fn missing(self) -> io::Result<()> {
        self.respond("404 Not Found", &[], b"")
    }
}

fn answer(shared: &Shared, stream: TcpStream) -> io::Result<()> {
    let mut request = Request::read(stream)?;
    // Another site could give its own name to this address; it is known by the name it asks for.
    if !request.host.as_ref().is_some_and(|host| shared.hosts.contains(host)) {
        return request.refuse();
    }
    let address = std::mem::take(&mut request.address);
    let (path, query) = address.split_once('?').unwrap_or((&address, ""));
    let known = request.key.as_ref() == Some(&shared.key);
    match (request.method.as_str(), path) {
        ("GET", "/alive") if known => alive(shared, request),
        ("POST", _) if known => {
            let Some(command) = path.strip_prefix("/call/") else { return request.missing() };
            let args = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            call(shared, request, command, args)
        }
        ("GET", _) => match path.strip_prefix("/file/") {
            Some(name) => {
                let file = shared.files.lock().ok().and_then(|mut files| files.remove(name));
                // The browser itself asks for a file to save, so the key is in the address here.
                match file.filter(|_| query == format!("key={}", shared.key)) {
                    Some((name, data)) => {
                        let saved_as = format!("attachment; filename=\"{name}\"");
                        let headers = [
                            ("Content-Type", "application/octet-stream"),
                            ("Content-Disposition", &saved_as),
                        ];
                        request.respond("200 OK", &headers, &data)
                    }
                    None => request.missing(),
                }
            }
            None => page(request, path),
        },
        _ => request.refuse(),
    }
}

fn page(request: Request, path: &str) -> io::Result<()> {
    let name = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    let Some(file) = PAGE.get_file(name) else { return request.missing() };
    let kind = match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        _ => "text/plain; charset=utf-8",
    };
    let headers = [
        ("Content-Type", kind),
        ("Content-Security-Policy", POLICY),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cache-Control", "no-cache"),
    ];
    request.respond("200 OK", &headers, file.contents())
}

/// A body sent line by line, so that the page can follow a download.
struct Lines(Mutex<TcpStream>);

impl Lines {
    fn start(request: Request) -> io::Result<Lines> {
        let mut out = request.stream;
        out.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nCache-Control: no-store\r\n\
              X-Content-Type-Options: nosniff\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n",
        )?;
        Ok(Lines(Mutex::new(out)))
    }

    fn send(&self, line: &str) -> io::Result<()> {
        let mut out = self.0.lock().map_err(|_| io::Error::other("a thread broke down"))?;
        write!(out, "{:x}\r\n{line}\n\r\n", line.len() + 1)?;
        out.flush()
    }

    fn end(self) -> io::Result<()> {
        let mut out = self.0.into_inner().map_err(|_| io::Error::other("a thread broke down"))?;
        out.write_all(b"0\r\n\r\n")?;
        out.flush()
    }
}

fn call(shared: &Shared, request: Request, command: &str, args: Value) -> io::Result<()> {
    let lines = Lines::start(request)?;
    let told = Mutex::new(Instant::now());
    let progress = |done: u64| {
        let Ok(mut last) = told.lock() else { return };
        if last.elapsed() > Duration::from_millis(80) {
            *last = Instant::now();
            let _ = lines.send(&json!({ "done": done }).to_string());
        }
    };
    let result = match command {
        "export" => shared.app.export(args, &progress).and_then(|file| {
            let id = random().map_err(|_| "failed")?;
            shared.files.lock().map_err(|_| "failed")?.insert(id.clone(), file);
            Ok(json!(format!("file/{id}?key={}", shared.key)))
        }),
        "visit" => match args["url"].as_str().filter(|u| u.starts_with("https://")) {
            Some(url) => open::that_detached(url).map(|()| Value::Null).map_err(|_| "failed"),
            None => Err("failed"),
        },
        _ => shared.app.call(command, args, &progress),
    };
    let last = match result {
        Ok(value) => json!({ "ok": value }),
        Err(error) => json!({ "error": error }),
    };
    lines.send(&last.to_string())?;
    lines.end()
}

/// Stays open as long as the window. When it breaks off, the window is gone.
fn alive(shared: &Shared, request: Request) -> io::Result<()> {
    shared.windows.fetch_add(1, Ordering::Relaxed);
    let ended = Lines::start(request).and_then(|lines| loop {
        lines.send("")?;
        std::thread::sleep(Duration::from_secs(1));
    });
    if let Ok(mut last) = shared.last_seen.lock() {
        *last = Some(Instant::now());
    }
    shared.windows.fetch_sub(1, Ordering::Relaxed);
    ended
}

/// Opens a window without tabs or an address bar. Browsers built on Chromium can do that.
///
/// The window has a browser of its own, with its own folder. One that is open already would show the
/// window too, but without heeding how it is to be shown.
fn open_window(address: &str, home: &Path) -> bool {
    browsers().into_iter().any(|browser| {
        let mut command = Command::new(&browser);
        command.arg(format!("--app={address}")).arg("--start-maximized");
        command.arg(format!("--user-data-dir={}", folder(&browser, home).display()));
        command.args(["--no-first-run", "--no-default-browser-check", "--hide-crash-restore-bubble"]);
        command.arg("--disable-features=Translate");
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            // The passwords of the reader are of no concern here, so their store is not opened.
            command.arg("--password-store=basic");
            let _ = super::shortcut::name_window(&window_name(&browser), home);
        }
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
    })
}

fn folder(browser: &Path, home: &Path) -> PathBuf {
    // Chromium from a snap may write only into the folder of the snap.
    let snap = Path::new("/snap/bin/chromium").exists()
        && browser.file_name().is_some_and(|n| n.to_string_lossy().starts_with("chromium"));
    match dirs::home_dir().filter(|_| snap) {
        Some(own) => own.join("snap/chromium/common/owrep"),
        None => home.join("window"),
    }
}

/// The name by which the desktop knows the window, and looks for its icon.
#[cfg(not(any(windows, target_os = "macos")))]
fn window_name(browser: &Path) -> String {
    let file = browser.file_name().unwrap_or_default().to_string_lossy();
    let kind = match () {
        _ if file.starts_with("brave") => "brave",
        _ if file.starts_with("microsoft-edge") => "msedge",
        _ if file.starts_with("vivaldi") => "vivaldi",
        _ => "chrome",
    };
    format!("{kind}-{NAME}__-Default")
}

#[cfg(windows)]
fn browsers() -> Vec<PathBuf> {
    let folders =
        ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"].into_iter().filter_map(std::env::var_os);
    let folders: Vec<PathBuf> = folders.map(PathBuf::from).collect();
    let programs = [
        r"Microsoft\Edge\Application\msedge.exe",
        r"Google\Chrome\Application\chrome.exe",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ];
    let all = programs.iter().flat_map(|p| folders.iter().map(move |f| f.join(p)));
    all.filter(|p| p.is_file()).collect()
}

#[cfg(target_os = "macos")]
fn browsers() -> Vec<PathBuf> {
    let names = ["Google Chrome", "Microsoft Edge", "Brave Browser", "Chromium"];
    let all = names.iter().map(|n| PathBuf::from(format!("/Applications/{n}.app/Contents/MacOS/{n}")));
    all.filter(|p| p.is_file()).collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn browsers() -> Vec<PathBuf> {
    // Without a screen, as over SSH, a browser would start and stop again.
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Vec::new();
    }
    let names = [
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
        "chrome",
        "brave",
        "brave-browser",
        "microsoft-edge-stable",
        "microsoft-edge",
        "vivaldi-stable",
        "vivaldi",
    ];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    names.iter().filter_map(|n| folders.iter().map(|f| f.join(n)).find(|p| p.is_file())).collect()
}
