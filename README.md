# owrep

Search, read, download, convert and cite the world's written heritage from the [Open World Repo](https://github.com/openworldrepo/openworldrepo): 13,348 works in 14,813 editions, in full text. Greek, Latin and Sanskrit works, Chinese literature from the classics to the Daoist canon, literary papyri, the Tibetan canon, Syriac, Coptic and Ethiopic literature, and novels and plays of Europe. On the command line, or in an app with shelves of books. The catalog is built in, so search works offline.

## Install

```text
pip install owrep
npm install -g owrep
cargo install owrep
```

Each gives you the same program under two names, `owrep` and `owr` for short. Programs without an installer are attached to every [release](https://github.com/openworldrepo/owrep/releases).

## The app

A workspace for reading and writing, in twenty languages and nine looks. The library stands on shelves by century. Every text opens in a tab of its own, two of them side by side if you like, with the contents on one side and the edition, its permanent ID and its citation on the other.

```text
owr app
```

It comes with every one of the packages above and needs nothing else. It opens in a window of Chrome, Edge, Chromium or Brave, or in a tab of another browser, and ends when you close it. It works on this computer only: the page is served to your own browser, nothing is sent anywhere, and texts are downloaded once and then read offline.

| Option | Effect |
| :--- | :--- |
| `--tab` | Opens a tab of the default browser instead of a window |
| `--no-open` | Only prints the address |
| `--port N` | Uses this port instead of any free one |

What it can do:

- **Two texts together.** Drag a tab to the side, or press Alt S. Two editions scroll together: the app finds the passage of one in the other, whatever their numbers.
- **Compare editions.** The differences between two editions of a work are marked word by word. Accents, punctuation and variants of a letter do not count, and Chinese is compared character by character.
- **Write.** Documents with headings, lists, tables, quotations and footnotes. Words selected in a text go into your document with a footnote that cites their place. The bibliography writes itself, in APA, Chicago, MLA or İSNAD, and a document becomes a Word, PDF, HTML or Markdown file.
- **Your own copy.** Copy a section into a document, change it, and see what you changed. The text in the library stays as it is.
- **Everything from one field.** Ctrl K finds works, IDs such as `1.grc.1`, headings, documents and commands.

`pip` also installs `owrep-app`, which opens it without a terminal.

Want to open it with a click? Turn on a shortcut in Settings, or from the command line:

```sh
owr app --shortcut         # on the desktop and in the menu of programs
owr app --remove-shortcut
```

Settings also has the paper, typeface, line spacing and width for reading, what is chosen when you export, the catalogue update, the texts on your computer, and a backup of your favourites, notes and reading places.

Prefer an installer? Every [release](https://github.com/openworldrepo/owrep/releases) has the app as a program of its own: `deb`, `rpm` and AppImage for Linux, a setup file for Windows, a `dmg` for macOS and an archive for FreeBSD. The Windows and macOS files are not signed by a paid certificate, so the system asks before it opens them the first time.

## Use

Search in any script or spelling:

```text
owr search iliad
owr search Ἰλιάς
owr search ilyada
owr search महाभारत
owr search 論語
owr search "çehov martı"
owr search "devlet platon"
```

Greek, Latin, English and Turkish spellings of a name find the same works: `Sophokles` and `Sophocles`, `Aiskhylos` and `Aeschylus`. An ID is a question too, `owr search owr-11`. `"A phrase"` in quotes is found as it is, a `-word` is left out.

Narrow the search by title, author, subject, region, century, archive or printed edition, and choose the order:

```text
owr search --author sophokles --language en
owr search --century=-5..-3 --category drama --sort oldest
owr search --region south-asia --category medicine
owr search --region east-asia,central-asia --category philosophy
owr search homer --imprint oxford
```

Regions are `mediterranean`, `near-east`, `africa`, `europe`, `central-asia`, `south-asia` and `east-asia`. Centuries before the Common Era are negative: `-4` is the 4th century BCE, `-5..-3` a span, `4..` everything from the 4th CE on. `--saved` keeps to texts on your computer.

Look at a work, its editions and its commentaries. A work is named by its ID, `owr-000001`, or just `1`:

```text
owr show 1
```

Every work has a lasting link made of its ID, `https://openworldrepo.com/owr-000001`.

Download the original file. It is checked against its published SHA-256. An edition in several files, such as a Chinese classic, becomes a folder:

```text
owr get 1
owr get 2271
```

Convert it to `txt`, `md`, `json` or `csv`:

```text
owr export 1 -f txt
owr export 1 -l en -o iliad.md
owr export 424 -l en -f txt --no-notes
```

| Option | Effect |
| :--- | :--- |
| `-l en` | Uses the first edition in that language |
| `-e N` | Uses edition N from `owr show` |
| `--no-notes` | Leaves out the notes of editors and translators |
| `--no-links` | Leaves out web addresses |
| `--no-ids` | Leaves out work and edition IDs |
| `--pages` | Marks the pages of the print in txt and md, such as `[1/23]`. json and csv always carry them. |
| `-o -` | Writes to standard output |

Passages carry the numbers that all editions of a work share, where the file has them: `1.23` for a book and line of Homer, `1.2.3` for a book, chapter and section, `327a` for a page of Plato. In txt and md every fifth line of a poem is numbered, in json and csv every line.

Papyri keep the lines of the sheet, each with its number.

Conversion removes the markup of the source files and leaves the wording as it is. Square brackets hold words that the editor of the print takes out, `⟨ ⟩` words that he adds.

Cite a work, or a place in it, in APA, Chicago, MLA or [İSNAD](https://www.isnadsistemi.org), or as BibTeX and RIS for Zotero and other reference managers:

```text
owr cite 1 --number 1.23
owr cite 1 --edition 2 --style isnad
owr cite 1 2 424 --style bibtex -o sources.bib
```

Names stand as the catalog has them, and pages are those of the print behind the text: compare both with the print before you publish. `--names tr` gives Turkish names, `--names original` the title in its own language.

## Compare

Every edition has a permanent ID: the work, the language and a number. It can stand wherever a work is asked for, as `owr-000001.en.1` or `1.en.1`.

```text
owr show 1
owr export 1.en.2 -f txt
owr compare 1.en.1 1.en.2
owr --json compare 1.en.1 1.en.2 -n 1000 > differences.json
```

`[-words-]` stand only in the first text, `{+words+}` only in the second.

## Notes

Select words while reading in the app to highlight them in one of four colours or to write a note. The words can also be copied together with their citation. All notes stand on a page of their own, with a search, and are written out for word processors (`rtf`), as Markdown, as a table or as a file to load on another device. Each quotation has its citation, and the works stand at the end as a bibliography.

```text
owr notes
owr notes 1 --style isnad --names tr -o notes.rtf
```

Documents written in the app are listed and written out in the same way:

```text
owr docs
owr docs "my article" --style isnad --names tr -o article.docx
owr docs "my article" -f pdf
```

PDF files bring their own letters for Latin, Greek, Cyrillic, Arabic, Hebrew, Syriac, Coptic, Ethiopic, Devanagari and Tibetan. Chinese and Japanese take a typeface of your computer, and the app says so if there is none.

Notes and documents are kept on your computer only, and are a part of the backup in Settings.

## Keep it up to date

The catalog and the program each have a command of their own:

```text
owr update             # the latest catalog
owr upgrade            # the latest version of the program
owr upgrade --check    # only say whether there is one
```

`owr upgrade` works with pip, pipx, uv, npm, pnpm, yarn, bun and cargo, and with a program downloaded from a release. Versions before 0.0.4 do not have it yet; upgrade those once with the tool that installed them, such as `pip install --upgrade owrep`.

## Other commands

`owr list` and `owr sources`. Add `--json` to any command for machine-readable output, and `--help` for its options.

## Python

```python
import owrep

for work in owrep.search("ilyada"):
    print(work["id"], work["title"]["canonical"])

plays = owrep.search(category="drama", century="-5..-3", sort="oldest")

text = owrep.export(1, "txt", language="en", notes=False)
path = owrep.fetch(1)
source = owrep.cite(1, "chicago", number="1.23")
print(source["note"], source["entry"])
```

## Node

```js
const owrep = require("owrep");

const [work] = owrep.search("ilyada");
const plays = owrep.search("", { category: "drama", century: "-5..-3" });
const text = owrep.exportText(work.id, "txt", { language: "en", notes: false });
const { note } = owrep.cite(work.id, "chicago", { number: "1.23" });
```

## Rust

The core library is [`owrep-core`](https://crates.io/crates/owrep-core).

```rust
use owrep_core::{Filter, Library};

let library = Library::open(owrep_core::default_home())?;
let works = library.search("ilyada", &Filter::default());
```

## Sources

| ID | Archive | Editions |
| :--- | :--- | ---: |
| `kanripo` | [Kanripo: Kanseki Repository](https://www.kanripo.org) | 5,155 |
| `dracor` | [DraCor: Drama Corpora Project](https://dracor.org) | 3,486 |
| `perseus` | [Perseus Digital Library](https://www.perseus.tufts.edu) | 2,131 |
| `eltec` | [European Literary Text Collection (ELTeC)](https://www.distant-reading.net/eltec/) | 1,335 |
| `first1kgreek` | [First Thousand Years of Greek](https://opengreekandlatin.github.io/First1KGreek/) | 1,203 |
| `syriac` | [Digital Syriac Corpus](https://syriaccorpus.org) | 627 |
| `papyri` | [Papyri.info: literary papyri](https://papyri.info) | 523 |
| `betamasaheft` | [Beta maṣāḥǝft](https://betamasaheft.eu) | 141 |
| `coptic` | [Coptic Scriptorium](https://copticscriptorium.org) | 114 |
| `sarit` | [SARIT: Search and Retrieval of Indic Texts](https://sarit.indology.info) | 83 |
| `esukhia` | [Esukhia: Derge Kangyur](https://github.com/Esukhia/derge-kangyur) | 15 |

If GitHub cannot be reached, the texts and the catalog come from the [copy on Hugging Face](https://huggingface.co/datasets/openworldrepo/openworldrepo), or a text from the archive it came from. Its checksum has to match in any case.

Islamic works are in the sister project, [Open Islamic Repo](https://openislamicrepo.com), with its own program, `isrepo`.

## Files

Downloaded texts and catalogs are kept in the `owrep` folder of your user data folder. Set `OWREP_HOME` to use another place.

## Licence

The program and the app are under the [MIT licence](LICENSE); the fonts of the app are under the [Open Font License](crates/owrep/ui/fonts/LICENSE.txt). The built-in catalog is from Open World Repo, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

**The texts have their own licences**, stated for each edition: CC BY-SA, CC BY, CC0 or public domain. Some may not be used commercially, among them the French plays (CC BY-NC-SA) and Shakespeare (CC BY-NC). Every export ends with its source and licence for this reason, also with `--no-links` and `--no-ids`.
