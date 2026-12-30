//! The `owrep` command line, `owr` for short, and the owrep app. The library behind both is
//! [`owrep_core`].

pub mod app;
pub mod upgrade;

use std::ffi::OsString;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand};
use owrep_core::{
    default_home, export, stands_alone, Alignment, Centuries, Cited, Day, Edition, Error, ExportOptions,
    Filter, Format, Library, Result, Sort, Spot, Style, Work,
};
use serde_json::{json, Value};

/// Search, read, download, convert and cite the world's written heritage.
#[derive(Parser)]
#[command(name = "owr", version, disable_version_flag = true, arg_required_else_help = true)]
struct Cli {
    /// Print version
    #[arg(short = 'V', short_alias = 'v', long, action = clap::ArgAction::Version)]
    version: Option<bool>,

    /// Print JSON instead of text
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Find works by title, author or ID, in any script or spelling
    #[command(after_help = SEARCHES)]
    Search {
        /// Words or an ID to look for. "a phrase" in quotes is found as it is, a -word is left out
        #[arg(required_unless_present_any = FILTERS)]
        query: Vec<String>,
        #[command(flatten)]
        filter: FilterArgs,
        /// Show at most this many results
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: usize,
    },
    /// List the works in the catalog
    List {
        #[command(flatten)]
        filter: FilterArgs,
    },
    /// Show a work, its editions and related works
    Show {
        /// Work ID (owr-000001 or just 1), slug or upstream ID
        work: String,
    },
    /// Download a text and check it against its published checksum
    Get {
        /// Work ID (owr-000001 or just 1), slug or upstream ID
        work: String,
        #[command(flatten)]
        output: OutputArgs,
    },
    /// Convert a text to txt, md, json or csv
    Export {
        /// Work ID (owr-000001 or just 1), slug or upstream ID
        work: String,
        /// txt, md, json or csv. Taken from the name given to --output if left out
        #[arg(short, long)]
        format: Option<String>,
        #[command(flatten)]
        output: OutputArgs,
        /// Leave out links
        #[arg(long)]
        no_links: bool,
        /// Leave out work and edition IDs
        #[arg(long)]
        no_ids: bool,
        /// Mark printed page numbers in txt and md
        #[arg(long)]
        pages: bool,
        /// Leave out the notes of editors and translators
        #[arg(long)]
        no_notes: bool,
    },
    /// Cite works in APA, Chicago, MLA or İSNAD, or for Zotero and the like as BibTeX or RIS
    #[command(after_help = CITATIONS)]
    Cite {
        /// ID of a work (owr-000001 or just 1) or of an edition (owr-000001.grc.1), slug or upstream ID. Several at once
        #[arg(required = true)]
        works: Vec<String>,
        /// apa, chicago, mla, isnad, bibtex or ris [default: the first four]
        #[arg(short, long)]
        style: Option<Style>,
        /// Printed page, 23 or 1/23 for a page of a volume
        #[arg(short, long)]
        page: Option<Spot>,
        /// Place that all editions share: book and line 1.23, book, chapter and section 1.2.3, or 327a
        #[arg(short, long, conflicts_with = "page")]
        number: Option<String>,
        /// Names in Turkish (tr), or the title in its own language (original)
        #[arg(long, value_name = "LANGUAGE", default_value = "en", hide_default_value = true)]
        names: String,
        /// Edition number, as listed by `owr show`
        #[arg(short, long)]
        edition: Option<usize>,
        /// File to write
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace an existing file
        #[arg(long)]
        force: bool,
    },
    /// Write out the highlights and notes made in the app, each with its citation
    Notes {
        /// Only the notes on this work
        work: Option<String>,
        /// txt, md, rtf for word processors, csv or json. Taken from --output if left out
        #[arg(short, long)]
        format: Option<String>,
        /// apa, chicago, mla or isnad
        #[arg(short, long, default_value = "chicago")]
        style: Style,
        /// Names in Turkish (tr), or the title in its own language (original)
        #[arg(long, value_name = "LANGUAGE", default_value = "en", hide_default_value = true)]
        names: String,
        /// File to write [default: standard output]
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace an existing file
        #[arg(long)]
        force: bool,
    },
    /// Set two editions side by side and show where they differ
    #[command(after_help = COMPARISONS)]
    Compare {
        /// Edition by its ID: owr-000001.en.1, or 1.en.1
        first: String,
        second: String,
        /// Passages to show
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: usize,
        /// Passage of the first text to begin with
        #[arg(long, default_value_t = 1)]
        from: usize,
    },
    /// List the documents written in the app, or write one of them to a file
    Docs {
        /// ID of a document, or words of its title. Without it all are listed
        document: Option<String>,
        /// docx, pdf, html or md [default: from the file name, else docx]
        #[arg(short, long)]
        format: Option<String>,
        /// Style of the citations, if the document has none of its own
        #[arg(short, long, value_name = "STYLE", default_value = "chicago")]
        style: Style,
        /// Names in Turkish (tr), or the title in its own language (original)
        #[arg(long, value_name = "LANGUAGE", default_value = "en", hide_default_value = true)]
        names: String,
        /// Heading of the bibliography
        #[arg(long, value_name = "WORDS", default_value = "Bibliography")]
        heading: String,
        /// File to write, or - for standard output [default: named after the document]
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace an existing file
        #[arg(long)]
        force: bool,
    },
    /// List the archives the catalog draws on
    Sources,
    /// Download the latest catalog. The program itself is upgraded by `owr upgrade`
    Update,
    /// Install the latest version of the program, the way it was installed
    #[command(after_help = UPGRADES)]
    Upgrade {
        /// Only say whether there is a newer version
        #[arg(long)]
        check: bool,
    },
    /// Open the library in a window: shelves, reading, search in a text, export
    #[command(visible_alias = "gui")]
    App {
        /// Open it in a tab of the default browser instead of a window of its own
        #[arg(long)]
        tab: bool,
        /// Only print the address, to open it yourself
        #[arg(long, conflicts_with = "tab")]
        no_open: bool,
        /// Port on this computer [default: any free one]
        #[arg(long, default_value_t = 0, hide_default_value = true)]
        port: u16,
        /// Add shortcuts to the desktop and to the menu of programs, without opening the app
        #[arg(long, conflicts_with_all = ["tab", "no_open", "remove_shortcut"])]
        shortcut: bool,
        /// Remove these shortcuts
        #[arg(long, conflicts_with_all = ["tab", "no_open"])]
        remove_shortcut: bool,
        /// Started by a shortcut: no terminal is needed
        #[arg(long, hide = true)]
        from_shortcut: bool,
    },
}

const UPGRADES: &str = "Examples:
  owr upgrade --check
  owr upgrade

It works with pip, pipx, uv, npm, pnpm, yarn, bun and cargo, and with a program downloaded from a
release. Your texts, notes and documents stay as they are. The catalog is updated by owr update.";

const CITATIONS: &str = "Examples:
  owr cite 1
  owr cite 1 --number 1.23
  owr cite 1 --edition 2 --style isnad --page 1/23
  owr cite 1 2 424 --style bibtex -o sources.bib

Names stand as the catalog has them, and page numbers are those of the print behind the text.
Compare both with the print before you publish.";

const COMPARISONS: &str = "Examples:
  owr compare 1.en.1 1.en.2
  owr compare owr-000001.grc.1 owr-000001.grc.2 --from 300 -n 50
  owr --json compare 1.en.1 1.en.2 -n 1000 > differences.json

Accents, punctuation and variants of a letter do not count. [-words-] stand only in the first
text, {+words+} only in the second.";

/// Any of these is enough for a search without words.
const FILTERS: [&str; 10] =
    ["category", "region", "language", "author", "source", "title", "imprint", "century", "saved", "sort"];

const SEARCHES: &str = "Examples:
  owr search ilyada
  owr search owr-11
  owr search 'πολιτεία'
  owr search 'platon -devlet' -c philosophy
  owr search --author sophokles --language en
  owr search --century=-5..-3 -c drama --sort oldest
  owr search --region south-asia -c medicine
  owr search homer --imprint oxford";

#[derive(Args)]
struct FilterArgs {
    /// Only this category, such as poetry, drama or medicine. Several with commas: history,biography
    #[arg(short, long)]
    category: Option<String>,
    /// Only this region: mediterranean, near-east, africa, europe, central-asia, south-asia or east-asia
    #[arg(short, long)]
    region: Option<String>,
    /// Only works with an edition in this language, such as grc, la, sa or en
    #[arg(short, long)]
    language: Option<String>,
    /// Only this author
    #[arg(short, long)]
    author: Option<String>,
    /// Only this archive, as listed by `owr sources`
    #[arg(short, long)]
    source: Option<String>,
    /// Only works with these words in the title
    #[arg(short, long)]
    title: Option<String>,
    /// Only works with a text from this printed edition: publisher, editor, place or year
    #[arg(short, long, value_name = "WORDS")]
    imprint: Option<String>,
    /// Century of the author: 2, -4 for the 4th BCE, -5..-3, 4.. or ..-1
    #[arg(long, value_name = "CENTURY", allow_hyphen_values = true)]
    century: Option<Centuries>,
    /// Only works with a text on this computer
    #[arg(long)]
    saved: bool,
    /// relevance, oldest, newest, title, author or longest
    #[arg(long, value_name = "ORDER")]
    sort: Option<Sort>,
}

#[derive(Args)]
struct OutputArgs {
    /// Edition number, as listed by `owr show`
    #[arg(short, long)]
    edition: Option<usize>,
    /// First edition in this language, such as en
    #[arg(short, long, conflicts_with = "edition")]
    language: Option<String>,
    /// File to write, or - for standard output [default: named after the work]
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Replace an existing file
    #[arg(long)]
    force: bool,
}

impl FilterArgs {
    fn build(self, library: &Library) -> Result<Filter> {
        for category in self.category.iter().flat_map(|c| c.split(',')).map(str::trim) {
            known(library, "category", category, |w| &w.category)?;
        }
        for region in self.region.iter().flat_map(|r| r.split(',')).map(str::trim) {
            known(library, "region", region, |w| &w.region)?;
        }
        for source in self.source.iter().flat_map(|s| s.split(',')).map(str::trim) {
            if library.source(source).is_none() {
                return Err(Error::Invalid(format!("no archive \"{source}\"; see owr sources")));
            }
        }
        Ok(Filter {
            category: self.category,
            language: self.language,
            author: self.author,
            source: self.source,
            title: self.title,
            imprint: self.imprint,
            region: self.region,
            century: self.century,
            saved: self.saved,
            sort: self.sort.unwrap_or_default(),
        })
    }
}

/// Checks a word against those the catalog uses.
fn known(library: &Library, what: &str, word: &str, of: impl Fn(&Work) -> &String) -> Result<()> {
    let mut words: Vec<&str> = library.works().iter().map(|w| of(w).as_str()).collect();
    words.sort_unstable();
    words.dedup();
    if words.contains(&word) {
        return Ok(());
    }
    Err(Error::Invalid(format!("no {what} \"{word}\"; there are: {}", words.join(", "))))
}

/// What `get` and `export` work on.
struct Choice<'a> {
    work: &'a Work,
    edition: &'a Edition,
    /// File name without an extension.
    name: String,
}

impl OutputArgs {
    fn choose<'a>(&self, library: &'a Library, key: &str) -> Result<Choice<'a>> {
        let work = library.work(key)?;
        let named = library.named_edition(work, key);
        let (work, edition, mark) = match (self.edition, &self.language, named) {
            (Some(n), _, _) => (work, library.edition(work, Some(n))?, format!(".e{n}")),
            (None, Some(language), _) => (work, library.edition_in(work, language)?, format!(".{language}")),
            (None, None, Some(edition)) => (work, edition, format!(".{}", key.trim())),
            (None, None, None) => (work, library.edition(work, None)?, String::new()),
        };
        Ok(Choice { work, edition, name: format!("{}{mark}", work.slug) })
    }
}

/// Runs the command line and returns its exit code. The first argument is the program name.
pub fn run(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> u8 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return e.exit_code() as u8;
        }
    };
    upgrade::tidy();
    let done = match cli.command {
        Command::Upgrade { check } => upgrade::run(check, cli.json),
        _ => execute(cli).map(|()| 0),
    };
    match done {
        Ok(code) => code,
        // The reader of our output went away, as in `owr list | head`.
        Err(Error::Io(e)) if e.kind() == io::ErrorKind::BrokenPipe => 0,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

/// Adds the shortcuts of the app, or removes them, and says where they are.
fn shortcuts(add: bool, json: bool) -> Result<()> {
    use app::shortcut::{self, Place};
    let mut files = Vec::new();
    for place in Place::ALL {
        if add && shortcut::file(place).is_some() {
            files.push(shortcut::add(place, &default_home())?);
        } else if !add {
            files.extend(shortcut::remove(place)?);
        }
    }
    let mut out = io::stdout().lock();
    if json {
        return print_json(&mut out, &json!({ "shortcuts": files }));
    }
    let word = if add { "Added" } else { "Removed" };
    for file in &files {
        writeln!(out, "{word} {}", file.display())?;
    }
    if files.is_empty() {
        writeln!(out, "{}", if add { "There is no place for a shortcut" } else { "There was no shortcut" })?;
    }
    Ok(())
}

/// Writes out what the reader marked in the app.
fn notes(
    work: Option<String>,
    format: Option<String>,
    style: Style,
    names: &str,
    output: Option<PathBuf>,
    force: bool,
    json: bool,
) -> Result<()> {
    let unreadable = || Error::Invalid("the file with the notes could not be read".into());
    let named = output.as_ref().and_then(|p| p.extension()?.to_str().map(str::to_lowercase));
    let format = format.or(named).unwrap_or_else(|| if json { "json" } else { "txt" }.into());
    if !["txt", "md", "rtf", "csv", "json"].contains(&format.as_str()) {
        return Err(Error::Invalid(format!("unknown format \"{format}\"; use txt, md, rtf, csv or json")));
    }
    let work = work.map(|key| Ok(Library::open(default_home())?.work(&key)?.id.clone())).transpose();
    let work: Option<String> = work.map_err(|e: Error| e)?;
    let app = app::App::of_this_computer()?;
    let notes = app.call("notes", json!({"ui": names}), &|_| ()).map_err(|_| unreadable())?;
    let mut notes = notes["notes"].as_array().into_iter().flatten();
    if !notes.any(|n| work.as_ref().is_none_or(|id| n["work"] == **id)) {
        return Err(Error::NotFound("there are no notes; mark words while reading in owr app".into()));
    }
    let Day { year, month, day } = Day::today();
    let args = json!({"notes": {
        "format": format, "style": style, "ui": names, "list": "Bibliography", "work": work,
        "day": format!("{year}-{month:02}-{day:02}"),
    }});
    let (name, data) = app.export(args, &|_| ()).map_err(|_| unreadable())?;
    let target = output.map(|o| target(Some(o), name, force)).transpose()?.flatten();
    let mut out = io::stdout().lock();
    write_target(&mut out, target.as_deref(), &data)?;
    match target {
        Some(path) => report(&mut out, Some(&path), json),
        None => Ok(()),
    }
}

/// The edition that an ID names, or the first one with a text.
fn edition<'a>(library: &'a Library, key: &str) -> Result<(&'a Work, &'a Edition)> {
    let work = library.work(key)?;
    let named = library.named_edition(work, key);
    if named.is_none() && key.contains('.') {
        return Err(Error::NotFound(format!("no edition with ID \"{key}\"; see owr show {}", work.id)));
    }
    Ok((work, named.map_or_else(|| library.edition(work, None), Ok)?))
}

fn compare(
    out: &mut dyn Write,
    library: &Library,
    (first, second): (&str, &str),
    (from, limit): (usize, usize),
    json: bool,
) -> Result<()> {
    let (a, b) = (edition(library, first)?.1, edition(library, second)?.1);
    let (a_blocks, b_blocks) = (library.read(a)?, library.read(b)?);
    let alignment = Alignment::new(&a_blocks, &b_blocks);
    let mut found = Vec::new();
    let mut at = from.saturating_sub(1);
    while at < a_blocks.len() && found.len() < limit {
        found.extend(
            alignment.rows(&a_blocks, &b_blocks, at, 200).into_iter().filter(owrep_core::Row::differs),
        );
        at += 200;
    }
    found.truncate(limit);
    if json {
        return print_json(out, &json!({ "shared": alignment.shared(), "differences": found }));
    }
    let name = |e: &Edition| e.id.clone().or(e.upstream_id.clone()).unwrap_or_default();
    writeln!(out, "{:.0} % of {} stands in {}\n", alignment.shared() * 100.0, name(a), name(b))?;
    for row in &found {
        let block = &a_blocks[row.at];
        let page = match (block.volume, block.page) {
            (Some(v), Some(p)) => format!("  p. {v}/{p}"),
            (None, Some(p)) => format!("  p. {p}"),
            _ => String::new(),
        };
        let place = block.label.as_ref().map(|l| format!("  {l}")).unwrap_or_default();
        writeln!(out, "{}{place}{page}", row.at + 1)?;
        let mut line = String::new();
        for part in &row.parts {
            if part.same {
                line += &part.a;
            } else {
                if !part.a.is_empty() {
                    line += &format!("[-{}-]", part.a);
                }
                if !part.b.is_empty() {
                    let more = if part.more > 0 { format!(" … {} more", part.more) } else { String::new() };
                    line += &format!("{{+{}{more}+}}", part.b);
                }
            }
            if !line.trim_end_matches(['-', '+', ']', '}']).ends_with(stands_alone) {
                line.push(' ');
            }
        }
        writeln!(out, "{}\n", line.trim_end())?;
    }
    if found.is_empty() {
        writeln!(out, "No differences found")?;
    }
    Ok(())
}

struct DocsArgs {
    document: Option<String>,
    format: Option<String>,
    style: Style,
    names: String,
    heading: String,
    output: Option<PathBuf>,
    force: bool,
}

/// Lists what the reader wrote in the app, or writes one document out.
fn docs(args: DocsArgs, json: bool) -> Result<()> {
    let unreadable = || Error::Invalid("the documents could not be read".into());
    let app = app::App::of_this_computer()?;
    let all = app.call("docs", Value::Null, &|_| ()).map_err(|_| unreadable())?;
    let mut out = io::stdout().lock();
    let rows: Vec<&Value> = all.as_array().into_iter().flatten().collect();
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or_default().to_owned();
    let Some(wanted) = args.document else {
        if json {
            return print_json(&mut out, &all);
        }
        if rows.is_empty() {
            return Err(Error::NotFound("there are no documents; write one in owr app".into()));
        }
        for row in rows {
            writeln!(out, "{}  {}  ({} words)", text(row, "id"), text(row, "title"), row["words"])?;
        }
        return Ok(());
    };
    let words = owrep_core::fold(&wanted);
    let fits = |row: &&&Value| owrep_core::fold(&text(row, "title")).contains(&words);
    let named = rows.iter().find(|r| text(r, "id") == wanted).or_else(|| rows.iter().find(fits));
    let id =
        text(named.ok_or_else(|| Error::NotFound(format!("no document \"{wanted}\"; see owr docs")))?, "id");
    let ending = args.output.as_ref().and_then(|p| p.extension()?.to_str().map(str::to_lowercase));
    let format = args.format.or(ending).unwrap_or_else(|| "docx".into());
    if !["docx", "pdf", "html", "md"].contains(&format.as_str()) {
        return Err(Error::Invalid(format!("unknown format \"{format}\"; use docx, pdf, html or md")));
    }
    let order = json!({"document": {
        "id": id, "paper": format, "style": args.style, "ui": args.names, "list": args.heading,
    }});
    let (name, data) = app.export(order, &|_| ()).map_err(|_| unreadable())?;
    let target = target(args.output, name, args.force)?;
    write_target(&mut out, target.as_deref(), &data)?;
    report(&mut out, target.as_deref(), json)
}

/// Closes the console that Windows opens for a program started by a shortcut.
#[cfg(windows)]
fn leave_terminal() {
    #[link(name = "kernel32")]
    extern "system" {
        fn FreeConsole() -> i32;
    }
    // SAFETY: takes nothing and only lets go of the console of this program.
    unsafe { FreeConsole() };
}

#[cfg(not(windows))]
fn leave_terminal() {}

fn execute(cli: Cli) -> Result<()> {
    if let Command::App { shortcut, remove_shortcut, .. } = cli.command {
        if shortcut || remove_shortcut {
            return shortcuts(shortcut, cli.json);
        }
    }
    if let Command::App { tab, no_open, port, from_shortcut, .. } = cli.command {
        if from_shortcut {
            leave_terminal();
        }
        let window = match (tab, no_open) {
            (_, true) => app::Window::None,
            (true, _) => app::Window::Tab,
            _ => app::Window::Own,
        };
        return Ok(app::serve(app::App::of_this_computer()?, port, window)?);
    }
    if let Command::Notes { work, format, style, names, output, force } = cli.command {
        return notes(work, format, style, &names, output, force, cli.json);
    }
    if let Command::Docs { document, format, style, names, heading, output, force } = cli.command {
        return docs(DocsArgs { document, format, style, names, heading, output, force }, cli.json);
    }
    let mut library = Library::open(default_home())?;
    let mut out = BufWriter::new(io::stdout().lock());
    let out = &mut out;
    match cli.command {
        Command::Search { query, filter, limit } => {
            let query = query.join(" ");
            let hits = library.search(&query, &filter.build(&library)?);
            if cli.json {
                works(out, &hits[..hits.len().min(limit)], true)?;
            } else if hits.is_empty() {
                let what = if query.is_empty() { String::new() } else { format!(" for \"{query}\"") };
                return Err(Error::NotFound(format!("nothing found{what}")));
            } else {
                let shown = &hits[..hits.len().min(limit)];
                works(out, shown, false)?;
                if hits.len() > shown.len() {
                    writeln!(out, "\n{} of {} shown. Use -n to see more.", shown.len(), hits.len())?;
                }
            }
        }
        Command::List { filter } => {
            let hits = library.search("", &filter.build(&library)?);
            works(out, &hits, cli.json)?;
        }
        Command::Show { work } => {
            let work = library.work(&work)?;
            if cli.json {
                print_json(out, &serde_json::to_value(work)?)?;
            } else {
                show(out, &library, work)?;
            }
        }
        Command::Get { work, output } => {
            let Choice { edition, name, .. } = output.choose(&library, &work)?;
            let several = !edition.parts.is_empty();
            let extension = if edition.format == "TEI" { "xml" } else { "txt" };
            // An edition in several files becomes a folder.
            let name = if several { name } else { format!("{name}.{extension}") };
            let target = target(output.output, name, output.force)?;
            let mut files = library.files(edition)?;
            match target.as_deref() {
                Some(folder) if several => {
                    fs::create_dir_all(folder).map_err(|e| not_written(folder, e))?;
                    for (name, data) in &files {
                        write_target(out, Some(&folder.join(name)), data)?;
                    }
                }
                target => {
                    for (_, data) in files.drain(..) {
                        write_target(out, target, &data)?;
                    }
                }
            }
            report(out, target.as_deref(), cli.json)?;
        }
        Command::Export { work, format, output, no_links, no_ids, pages, no_notes } => {
            let Choice { work, edition, name } = output.choose(&library, &work)?;
            let format = match &format {
                Some(name) => name.parse()?,
                None => output
                    .output
                    .as_ref()
                    .and_then(|p| p.extension()?.to_str()?.parse::<Format>().ok())
                    .ok_or_else(|| Error::Invalid("choose a format: -f txt, md, json or csv".into()))?,
            };
            let target = target(output.output, format!("{name}.{}", format.extension()), output.force)?;
            let blocks = library.read(edition)?;
            let options = ExportOptions { links: !no_links, ids: !no_ids, pages, notes: !no_notes };
            let mut data = Vec::new();
            if format == Format::Csv && target.is_some() {
                // Lets spreadsheet programs recognise UTF-8.
                data.extend("\u{feff}".as_bytes());
            }
            let source = library.source(&edition.source_id);
            export(&mut data, format, work, edition, source, &blocks, options)?;
            write_target(out, target.as_deref(), &data)?;
            report(out, target.as_deref(), cli.json)?;
        }
        Command::Cite { works, style, page, number, names, edition, output, force } => {
            let spot = page.unwrap_or(Spot { label: number, ..Spot::default() });
            let styles = style.map_or(Style::ALL[..4].to_vec(), |s| vec![s]);
            let mut text = String::new();
            let mut all = Vec::new();
            for key in &works {
                let work = library.work(key)?;
                let edition = match (edition, library.named_edition(work, key)) {
                    (None, Some(named)) => named,
                    _ => library.edition(work, edition)?,
                };
                let cited =
                    Cited { work, edition, source: library.source(&edition.source_id), names: &names };
                for style in &styles {
                    let citation = cited.cite(*style, &spot, Day::today());
                    let (note, entry) = (citation.note.to_string(), citation.entry.to_string());
                    if cli.json {
                        all.push(json!({"id": work.id, "style": style, "note": note, "entry": entry}));
                    } else if style.is_data() {
                        text += &entry;
                        text.push('\n');
                    } else {
                        if styles.len() > 1 {
                            text += &format!("{}\n", style.name());
                        }
                        if !spot.is_empty() {
                            text += &format!("{note}\n");
                        }
                        text += &format!("{entry}\n\n");
                    }
                }
            }
            if cli.json {
                text = serde_json::to_string_pretty(&all)?;
            }
            let target =
                output.map(|o| target(Some(o), "citations.txt".into(), force)).transpose()?.flatten();
            write_target(out, target.as_deref(), (text.trim_end().to_owned() + "\n").as_bytes())?;
            if let Some(path) = target {
                report(out, Some(&path), false)?;
            }
        }
        Command::Sources => {
            if cli.json {
                print_json(out, &serde_json::to_value(library.sources())?)?;
            } else {
                for source in library.sources() {
                    let count = library
                        .works()
                        .iter()
                        .flat_map(|w| &w.sources)
                        .filter(|s| s.source_id == source.id)
                        .count();
                    let license = match (&source.license, count) {
                        (Some(license), _) => license,
                        (None, 0) => "not in use yet",
                        (None, _) => "licence per edition",
                    };
                    writeln!(out, "{:<16} {}", source.id, source.name)?;
                    writeln!(out, "{:<16} {count} editions, {license}, {}", "", source.url)?;
                }
            }
        }
        Command::Compare { first, second, limit, from } => {
            compare(out, &library, (&first, &second), (from, limit), cli.json)?;
        }
        Command::App { .. } | Command::Upgrade { .. } | Command::Notes { .. } | Command::Docs { .. } => {
            unreachable!("handled above")
        }
        Command::Update => {
            let changed = library.update()?;
            if cli.json {
                print_json(out, &json!({"updated": changed, "version": library.version()}))?;
            } else {
                let state = if changed { "Updated to" } else { "Already up to date:" };
                writeln!(out, "{state} catalog {}, {} works", library.version(), library.works().len())?;
                if !changed {
                    writeln!(out, "To upgrade the program itself: owr upgrade")?;
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}

fn works(out: &mut dyn Write, works: &[&Work], as_json: bool) -> Result<()> {
    if as_json {
        return print_json(out, &serde_json::to_value(works)?);
    }
    for work in works {
        let original = work.original_title().map(|t| format!("  {t}")).unwrap_or_default();
        writeln!(out, "{}  {}{original}", work.id, work.title())?;
        let author = author(work);
        let gap = if author.is_empty() { "" } else { " · " };
        writeln!(out, "            {author}{gap}{} · {}", work.category, work.languages.join(" "))?;
    }
    Ok(())
}

fn author(work: &Work) -> String {
    match work.author_century {
        Some(century) => format!("{} ({})", work.author(), in_words(century)),
        None => work.author().to_owned(),
    }
}

/// `-4` as `4th century BCE`.
fn in_words(century: i32) -> String {
    let n = century.abs();
    let ending = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{ending} century {}", if century < 0 { "BCE" } else { "CE" })
}

/// Longest note printed under an edition, in characters.
const NOTE: usize = 100;

fn show(out: &mut dyn Write, library: &Library, work: &Work) -> Result<()> {
    writeln!(out, "{}\n{}\n", work.title(), author(work))?;
    for (names, label) in [(&work.title, "Title"), (&work.author, "Author")] {
        for (language, name) in names.iter().filter(|(l, _)| *l != "canonical") {
            writeln!(out, "{:<12} {name}", format!("{label} ({language})"))?;
        }
    }
    writeln!(
        out,
        "{:<12} {}\n{:<12} {}\n{:<12} {}",
        "ID", work.id, "Slug", work.slug, "Category", work.category
    )?;
    writeln!(out, "{:<12} {}", "Region", work.region)?;
    writeln!(out, "{:<12} https://openworldrepo.com/{}", "Link", work.id)?;
    for relation in &work.relations {
        let target = library.work(&relation.target)?;
        writeln!(out, "{:<12} {} ({})", words(&relation.kind), target.title(), target.id)?;
    }
    let related = library.related_to(work);
    if !related.is_empty() {
        writeln!(out, "\nRelated works")?;
        for (kind, other) in related {
            writeln!(out, "  {}  {} is a {}", other.id, other.title(), noun(kind))?;
        }
    }
    writeln!(out, "\nEditions")?;
    for (n, edition) in work.sources.iter().enumerate() {
        let size = edition.size_bytes.map(|b| format!("{:.1} MB", b as f64 / 1e6)).unwrap_or_default();
        // The archive behind a text of ours stands under it, in a line of its own.
        let from = edition.upstream_id.as_deref().unwrap_or("-");
        let id = edition.id.as_deref().unwrap_or(from);
        let role = if edition.role.as_deref() == Some("primary") { "  primary" } else { "" };
        writeln!(out, "  {:>2}  {id}  {}  {size}  {}{role}", n + 1, edition.language, edition.license)?;
        if let Some(note) = edition.extra.get("edition_note").and_then(Value::as_str) {
            let short: String = note.chars().take(NOTE).collect();
            writeln!(out, "      {short}{}", if short.len() < note.len() { "…" } else { "" })?;
        }
        if edition.id.is_some() {
            writeln!(out, "      Source: {}, {from}", edition.source_id)?;
        }
    }
    Ok(())
}

fn words(kind: &str) -> String {
    let text = kind.replace('_', " ");
    text[..1].to_uppercase() + &text[1..]
}

fn noun(kind: &str) -> &str {
    match kind {
        "commentary_on" => "commentary on it",
        "abridgement_of" => "abridgement of it",
        "translation_of" => "translation of it",
        "selection_from" => "selection from it",
        "based_on" => "work based on it",
        _ => "related work",
    }
}

/// The file to write, or `None` for standard output. Checked before any download.
fn target(output: Option<PathBuf>, name: String, force: bool) -> Result<Option<PathBuf>> {
    let path = match output {
        Some(path) if path.as_os_str() == "-" => return Ok(None),
        Some(path) if path.is_dir() => path.join(name),
        Some(path) => path,
        None => PathBuf::from(name),
    };
    if path.exists() && !force {
        return Err(Error::Invalid(format!("{} already exists; use --force to replace it", path.display())));
    }
    Ok(Some(path))
}

fn write_target(out: &mut dyn Write, target: Option<&Path>, data: &[u8]) -> Result<()> {
    match target {
        Some(path) => fs::write(path, data).map_err(|e| not_written(path, e))?,
        None => out.write_all(data)?,
    }
    Ok(())
}

fn not_written(path: &Path, e: io::Error) -> Error {
    Error::Invalid(format!("could not write {}: {e}", path.display()))
}

fn report(out: &mut dyn Write, target: Option<&Path>, as_json: bool) -> Result<()> {
    match target {
        Some(path) if as_json => print_json(out, &json!({"path": path})),
        Some(path) => Ok(writeln!(out, "Saved {}", path.display())?),
        None => Ok(()),
    }
}

fn print_json(out: &mut dyn Write, value: &Value) -> Result<()> {
    serde_json::to_writer_pretty(&mut *out, value)?;
    Ok(writeln!(out)?)
}
