use owrep_core::{export, parse_files, ExportOptions, Filter, Format, Library, Sort};

fn library() -> Library {
    Library::open(std::env::temp_dir().join("owrep-test-home")).unwrap()
}

fn parse(source: &str) -> owrep_core::Result<Vec<owrep_core::Block>> {
    parse_files("TEI", [source.as_bytes()])
}

#[test]
fn finds_works_in_every_script() {
    let library = library();
    let first = |q: &str| library.search(q, &Filter::default()).first().map(|w| w.slug.clone());
    for (query, slug) in [
        ("iliad", "homer-iliad"),
        ("İlyada", "homer-iliad"),
        ("Ἰλιάς", "homer-iliad"),
        ("ιλιας", "homer-iliad"),
        ("owr-000001", "homer-iliad"),
        ("tlg0012.tlg001.perseus-eng3", "homer-iliad"),
        ("πολιτεία", "plato-republic"),
        ("devlet platon", "plato-republic"),
        ("महाभारत", "vyasa-traditional-mahabharata"),
        ("mahabharata", "vyasa-traditional-mahabharata"),
        ("論語", "confucius-analects"),
        ("konfüçyüs", "confucius-analects"),
        ("çehov martı", "anton-chekhov-the-seagull"),
        ("ревизор", "nikolai-gogol-the-government-inspector"),
        ("vergilius aeneis", "p-vergilius-maro-virgil-aeneid"),
    ] {
        assert_eq!(first(query).as_deref(), Some(slug), "{query}");
    }
    assert_eq!(first("no such work"), None);
}

#[test]
fn filters_and_looks_up() {
    let library = library();
    let count = |filter: Filter| library.search("", &filter).len();
    let all = Filter::default;
    assert_eq!(count(all()), library.works().len());
    let subject = |c: &str| count(Filter { category: Some(c.into()), ..all() });
    assert_eq!(subject("drama,poetry"), subject("drama") + subject("poetry"));
    assert_eq!(count(Filter { region: Some("south-asia".into()), ..all() }), 83);
    let by = |author: &str| library.search("", &Filter { author: Some(author.into()), ..all() });
    let ids = |author: &str| by(author).iter().map(|w| w.id.clone()).collect::<Vec<_>>();
    for (one, two) in [("sokrates", "socrates"), ("aiskhylos", "aeschylus"), ("thukydides", "thucydides")] {
        assert!(!ids(one).is_empty() && ids(one) == ids(two), "{one}");
    }
    let early = library.search("", &Filter { century: "..-6".parse().ok(), sort: Sort::Oldest, ..all() });
    assert!(early.len() > 10 && early.iter().all(|w| w.author_century.unwrap() <= -6));
    assert_eq!(early[0].author_century, Some(-9));
    assert!(count(Filter { imprint: Some("Teubner".into()), ..all() }) > 50);
    assert!(library.search("platon -devlet", &all()).iter().all(|w| w.slug != "plato-republic"));

    let work = library.work("1").unwrap();
    assert_eq!(library.work("homer-iliad").unwrap().id, work.id);
    assert_eq!(library.edition_in(work, "en").unwrap().language, "en");
    assert!(library.edition_in(work, "tr").is_err());
    assert!(library.work("999999").is_err() && library.edition(work, Some(0)).is_err());
    let yoga = library.work("owr-001792").unwrap();
    assert!(library.related_to(yoga).iter().any(|(kind, _)| *kind == "commentary_on"));
}

#[test]
fn every_edition_names_an_archive_and_a_checksum() {
    let library = library();
    for work in library.works() {
        for edition in &work.sources {
            assert!(library.source(&edition.source_id).is_some(), "{}", work.id);
            assert_eq!(edition.checksum_sha256.as_ref().map(String::len), Some(64), "{}", work.id);
        }
        for relation in &work.relations {
            assert!(library.work(&relation.target).is_ok(), "{}", work.id);
        }
    }
}

#[test]
fn export_keeps_credit_and_hides_links_and_ids() {
    let library = library();
    let work = library.work("1").unwrap();
    let edition = library.edition(work, None).unwrap();
    let blocks = parse(
        "<TEI><text><body><div n=\"1\"><head>A</head><l n=\"1\">one</l><l n=\"2\">two</l><p>* - [1]<note>aside</note></p></div></body></text></TEI>",
    )
    .unwrap();
    for format in Format::ALL {
        let write = |options| {
            let mut out = Vec::new();
            let source = library.source(&edition.source_id);
            export(&mut out, format, work, edition, source, &blocks, options).unwrap();
            String::from_utf8(out).unwrap()
        };
        let full = write(ExportOptions::default());
        assert!(full.contains("https://github.com/PerseusDL"), "{full}");
        assert!(
            full.contains("owr-000001")
                && full.contains("tlg0012")
                && full.contains("1.1")
                && full.contains("aside"),
            "{full}"
        );

        let bare =
            write(ExportOptions { links: false, ids: false, notes: false, ..ExportOptions::default() });
        assert!(!bare.contains("://") && !bare.contains("owr-") && !bare.contains("tlg0012"), "{bare}");
        assert!(
            !bare.contains("aside") && bare.contains("Perseus") && bare.contains("CC-BY-SA-4.0"),
            "{bare}"
        );
    }
}

/// Reads every text of the sources on this computer: `OWREP_TEXTS` is a list of files.
#[test]
fn reads_the_texts_at_hand() {
    let Some(list) = std::env::var_os("OWREP_TEXTS") else { return };
    // A line has the format and the files of an edition, with tabs between them.
    for line in std::fs::read_to_string(list).unwrap().lines() {
        let mut parts = line.split('\t');
        let format = parts.next().unwrap();
        let files: Vec<Vec<u8>> = parts.clone().map(|f| std::fs::read(f).unwrap()).collect();
        let name = parts.next().unwrap();
        match parse_files(format, files.iter().map(Vec::as_slice)) {
            Ok(blocks) => {
                let letters: usize =
                    blocks.iter().map(|b| b.text.chars().filter(|c| c.is_alphabetic()).count()).sum();
                let labels = blocks.iter().filter(|b| b.label.is_some()).count();
                let pages = blocks.iter().filter(|b| b.page.is_some()).count();
                let longest = blocks.iter().map(|b| b.text.chars().count()).max().unwrap_or_default();
                println!("{name}\t{}\t{letters}\t{labels}\t{pages}\t{longest}", blocks.len());
            }
            Err(e) => println!("{name}\tERROR {e}"),
        }
    }
}
