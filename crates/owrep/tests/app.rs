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
    assert!(code == 200 && boot.contains("\"works\":13348"), "{boot}");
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
    assert_eq!(
        (name.as_str(), &backup),
        ("owrep-backup.json", &json!({"theme": "dark", "notes": [], "documents": []}))
    );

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
    assert_eq!(call("notes_here", json!({"text": "nothing"})), Err("failed"));

    // A document: kept, listed, cited, written out and taken back from a backup.
    let cite = json!({"id": "owr-000001", "edition": "owr-000001.grc.1", "spot": {"label": "1.23"}, "day": "2026-12-30"});
    let tree = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
        {"type": "text", "text": "İki kelime"}, {"type": "footnote", "attrs": {"cite": cite, "text": ""}}]}]});
    let saved = call("doc_save", json!({"doc": {"title": "Deneme: 1/2", "tree": tree}})).unwrap();
    let id = saved["id"].as_str().unwrap();
    let list = call("docs", Value::Null).unwrap();
    assert_eq!((&list[0]["title"], &list[0]["words"]), (&json!("Deneme: 1/2"), &json!(2)));
    let cited = call("doc_cites", json!({"cites": [cite], "style": "isnad", "ui": "tr"})).unwrap();
    assert_eq!((&cited["inline"], &cited["notes"][0]["after"]), (&json!(false), &json!(", 1.23.")));
    let order = |paper: &str| json!({"document": {"id": id, "paper": paper, "style": "isnad", "ui": "tr", "list": "Kaynakça"}});
    let (name, md) = app.export(order("md"), &|_| ()).unwrap();
    let md = String::from_utf8(md).unwrap();
    assert!(
        name == "Deneme 1 2.md" && md.contains("[^1]: Homeros") && md.contains("owr-000001.grc.1"),
        "{name} {md}"
    );
    assert!(app.export(order("pdf"), &|_| ()).unwrap().1.starts_with(b"%PDF"));
    let whole = call("doc", json!({"id": id})).unwrap();
    call("doc_remove", json!({"id": id})).unwrap();
    assert_eq!(call("doc", json!({"id": id})), Err("failed"));
    assert_eq!(call("docs_load", json!({"docs": [whole, {"id": "../../x", "tree": {}}]})).unwrap(), 1);
    assert_eq!(call("doc", json!({"id": "../../app"})), Err("failed"));
    std::fs::remove_dir_all(home).unwrap();
}

/// Two texts at once, and what one has that the other has not.
#[test]
fn texts_are_read_and_compared_side_by_side() {
    let home = std::env::temp_dir().join(format!("owrep-two-{}", std::process::id()));
    std::fs::create_dir_all(home.join("catalog/9.9.9")).unwrap();
    std::fs::create_dir_all(home.join("files")).unwrap();
    let tei = |second: &str| {
        format!("<TEI><teiHeader/><text><body><head>論語</head><p>μῆνιν ἄειδε θεὰ Πηληϊάδεω Ἀχιλῆος</p><p>{second}</p><p>最後</p></body></text></TEI>")
    };
    let texts = [tei("子曰學而時習之不亦說乎"), tei("子曰:學而時習之,不亦悅乎")];
    let sources: Vec<Value> = texts.iter().enumerate().map(|(n, text)| {
        use sha2::{Digest, Sha256};
        let sum: String = Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect();
        std::fs::write(home.join("files").join(&sum), text).unwrap();
        json!({"id": format!("owr-000001.lzh.{}", n + 1), "source_id": "perseus", "type": "text", "format": "TEI",
            "language": "lzh", "checksum_sha256": sum, "size_bytes": text.len(), "license": "CC0-1.0", "path": "x"})
    }).collect();
    let index = json!([{"id": "owr-000001", "slug": "a", "title": {"canonical": "A"}, "author": {"canonical": "B"},
        "category": "poetry", "original_language": "lzh", "languages": ["lzh"], "sources": sources}]);
    std::fs::write(home.join("catalog/VERSION"), "9.9.9").unwrap();
    std::fs::write(home.join("catalog/9.9.9/index.json"), index.to_string()).unwrap();
    std::fs::write(home.join("catalog/9.9.9/sources.json"), "[]").unwrap();
    let app = App::open(home.clone(), home.join("app.json"), false).unwrap();
    let call = |command: &str, args: Value| app.call(command, args, &|_| ());
    for edition in 0..2 {
        assert!(
            call("open", json!({"id": "owr-000001", "edition": edition})).unwrap()["passages"].as_u64()
                > Some(2)
        );
    }
    let first = call("passages", json!({"text": "owr-000001/0", "from": 2, "count": 1})).unwrap();
    let second = call("passages", json!({"text": "owr-000001/1", "from": 2, "count": 1})).unwrap();
    assert_ne!(first[0]["t"], second[0]["t"]);
    let sides = |more: Value| {
        let mut args = json!({"a": "owr-000001/0", "b": "owr-000001/1"});
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    let rows = call("compare", sides(json!({"from": 0, "count": 9}))).unwrap();
    assert_eq!(rows["rows"][2]["parts"][1]["b"], "悅", "{rows}");
    assert_eq!(call("differ", sides(json!({"from": 0, "by": 1}))).unwrap(), 2);
    assert_eq!(call("differ", sides(json!({"from": 3, "by": 1}))).unwrap(), Value::Null);
    assert_eq!(call("align", sides(json!({"at": 1}))).unwrap(), 1);

    // A copy of a passage, changed by the reader, beside the passage itself.
    let tree = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "子曰學而時習之不亦悅乎"}]}]});
    let origin = json!({"text": "owr-000001/7", "edition": "owr-000001.lzh.1", "from": 2, "to": 3});
    let id = call("doc_save", json!({"doc": {"tree": tree, "origin": origin}})).unwrap()["id"].clone();
    let own = json!({"a": "origin", "b": format!("doc:{}", id.as_str().unwrap()), "from": 0, "count": 5});
    let rows = call("compare", own).unwrap();
    assert_eq!((&rows["total"], &rows["rows"][0]["parts"][1]["a"]), (&json!(1), &json!("說")), "{rows}");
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
        for part in ["set", "desk", "pen", "looks"] {
            assert_eq!(keys(&text[part]), keys(&texts[0][part]));
        }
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
