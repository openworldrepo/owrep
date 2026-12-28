//! The app as its page and as a stranger would talk to it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

use owrep::app::{App, PAGE};
use serde_json::{json, Value};

struct Running(Child, String, String);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(home: &str) -> Running {
    let home = std::env::temp_dir().join(format!("owrep-{home}-{}", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_owr"))
        .args(["app", "--no-open"])
        .env("OWREP_HOME", home)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let address = line.split("http://").nth(1).unwrap().trim();
    let (host, key) = address.split_once("/?key=").unwrap();
    Running(child, host.to_owned(), key.to_owned())
}

impl Running {
    fn ask(&self, method: &str, path: &str, host: &str, key: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.1).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nX-Owrep-Key: {key}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let answer = String::from_utf8_lossy(&answer).into_owned();
        (answer[9..12].parse().unwrap(), answer)
    }
}

#[test]
fn answers_only_its_own_page() {
    let app = start("server");
    let (host, key) = (app.1.clone(), app.2.clone());
    let (code, page) = app.ask("GET", "/", &host, "", "");
    assert!(code == 200 && page.contains("app.js") && page.contains("default-src 'none'"), "{page}");
    let (code, boot) = app.ask("POST", "/call/boot", &host, &key, "{}");
    assert!(code == 200 && boot.contains("\"works\":8122"), "{boot}");
    // Without the key, with another name for this address, and outside the page's folder.
    assert_eq!(app.ask("POST", "/call/boot", &host, "guess", "{}").0, 403);
    assert_eq!(app.ask("GET", "/", "example.com", &key, "").0, 403);
    assert_eq!(app.ask("GET", "/../Cargo.toml", &host, &key, "").0, 404);
    assert_eq!(app.ask("GET", "/file/none", &host, &key, "").0, 404);
    let (_, visit) = app.ask("POST", "/call/visit", &host, &key, r#"{"url":"file:///etc/passwd"}"#);
    assert!(visit.contains("\"error\""), "{visit}");
}

#[test]
fn finds_works_and_keeps_the_shelf_of_the_reader() {
    let home = std::env::temp_dir().join(format!("owrep-app-{}", std::process::id()));
    let app = App::open(home.clone(), home.join("app.json"), false).unwrap();
    let call = |command: &str, args: Value| app.call(command, args, &|_| ());
    let found =
        call("works", json!({"query": {"text": "ilyada"}, "from": 0, "count": 5, "ui": "tr"})).unwrap();
    assert_eq!(found["rows"][0]["id"], "owr-000001");
    assert_eq!(found["rows"][0]["title"], "İlyada");
    let work = call("work", json!({"id": "owr-000001", "ui": "en"})).unwrap();
    assert!(work["editions_list"].as_array().unwrap().len() > 1);
    assert!(call("centuries", json!({"query": {}})).unwrap()["-4"].as_u64().unwrap() > 100);
    // The boards of the library: a century or several, and the works without a date.
    let board = |ages: [i32; 2]| {
        let query = json!({"ages": ages, "region": "east-asia"});
        call("works", json!({"query": query, "from": 0, "count": 99, "ui": "zh"})).unwrap()
    };
    assert_eq!(board([-9, -7])["rows"][0]["title"], "周易");
    assert!(board([0, 0])["rows"].as_array().unwrap().iter().all(|w| w["century"].is_null()));
    call("save_state", json!({"state": {"theme": "dark"}})).unwrap();
    assert_eq!(call("boot", Value::Null).unwrap()["state"]["theme"], "dark");
    assert_eq!(call("shelf", Value::Null).unwrap()["bytes"], 0);
    assert_eq!(call("nothing", Value::Null), Err("failed"));
    assert_eq!(call("work", json!({"id": "owr-999999", "ui": "en"})).unwrap_err(), "failed");
    let file = home.join("files");
    std::fs::create_dir_all(&file).unwrap();
    std::fs::write(file.join("a"), "text").unwrap();
    call("clear", Value::Null).unwrap();
    assert_eq!(std::fs::read_dir(file).unwrap().count(), 0);
    let (name, backup) = app.export(json!({"backup": true}), &|_| ()).unwrap();
    let backup: Value = serde_json::from_slice(&backup).unwrap();
    assert_eq!((name.as_str(), &backup), ("owrep-backup.json", &json!({"theme": "dark", "notes": []})));

    let note = json!({"id": "a1", "work": "owr-000001", "edition": "perseus/tlg0012.tlg001.perseus-grc2",
        "at": 4, "from": 0, "to_at": 4, "to": 5, "quote": "words", "volume": 1, "page": 23, "label": null, "time": 5});
    assert_eq!(call("notes_load", json!({"notes": [note, {"id": "b"}, 7]})).unwrap(), 1);
    let changed = call("note_change", json!({"note": "a1", "color": 2, "words": " mine "})).unwrap();
    assert_eq!(
        (&changed["color"], &changed["note"], &changed["page"]),
        (&json!(2), &json!("mine"), &json!(23))
    );
    let all = call("notes", json!({"ui": "tr"})).unwrap();
    assert_eq!((&all["notes"][0]["index"], &all["works"][0]["title"]), (&json!(0), &json!("İlyada")));
    let way = json!({"notes": {"format": "md", "style": "bibtex", "ui": "tr", "day": "2026-12-28", "list": "Kaynakça"}});
    let (name, text) = app.export(way, &|_| ()).unwrap();
    assert!(name == "owrep-notes.md" && String::from_utf8(text).unwrap().contains("*İlyada*, 1:23"));
    let cite = json!({"id": "owr-000001", "edition": 0, "style": "bibtex", "ui": "tr", "day": "2026-12-28"});
    let (name, text) = app.export(json!({"cite": cite}), &|_| ()).unwrap();
    assert!(name == "owr-000001.bib" && text.starts_with(b"@book{owr-000001"));
    call("note_remove", json!({"note": "a1"})).unwrap();
    assert_eq!(call("notes", json!({"ui": "tr"})).unwrap()["notes"], json!([]));
    assert_eq!(call("notes_here", Value::Null), Err("failed"));
    std::fs::remove_dir_all(home).unwrap();
}

/// Browsers open several connections at once, and leave some of them unused.
#[test]
fn no_connection_waits_for_another() {
    let app = start("crowd");
    let idle: Vec<_> = (0..12).map(|_| TcpStream::connect(&app.1).unwrap()).collect();
    std::thread::scope(|scope| {
        for _ in 0..24 {
            scope.spawn(|| assert_eq!(app.ask("GET", "/app.js", &app.1, "", "").0, 200));
        }
    });
    drop(idle);
}

#[test]
fn every_language_has_every_sentence() {
    let texts: Vec<Value> = PAGE
        .get_dir("lang")
        .unwrap()
        .files()
        .map(|f| serde_json::from_slice(f.contents()).unwrap())
        .collect();
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    for text in &texts {
        assert_eq!(keys(text), keys(&texts[0]));
        assert_eq!(keys(&text["set"]), keys(&texts[0]["set"]));
    }
}

#[test]
fn every_file_the_page_asks_for_is_there() {
    let page = PAGE.get_file("index.html").unwrap().contents_utf8().unwrap();
    for name in page.split('"').filter(|s| s.contains('.') && !s.contains(' ')) {
        assert!(PAGE.get_file(name).is_some(), "{name}");
    }
    assert_eq!(PAGE.get_dir("lang").unwrap().files().count(), 20);
}
