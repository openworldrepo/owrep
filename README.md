# owrep

Search, download, convert and cite the world's written heritage from the [Open World Repo](https://github.com/openworldrepo/openworldrepo): 2,270 works by 491 authors in 3,417 editions, from Homer to the scholars of India. Greek, Latin and Sanskrit originals, many with an English translation. The catalog is built in, so search works offline.

## Install

```text
pip install owrep
npm install -g owrep
cargo install owrep
```

Each gives you the same program under two names, `owrep` and `owr` for short. Programs without an installer are attached to every [release](https://github.com/openworldrepo/owrep/releases).

## Use

Search in any script or spelling:

```text
owr search iliad
owr search Ἰλιάς
owr search ilyada
owr search महाभारत
owr search "devlet platon"
```

Greek, Latin, English and Turkish spellings of a name find the same works: `Sophokles` and `Sophocles`, `Aiskhylos` and `Aeschylus`. An ID is a question too, `owr search owr-11`. `"A phrase"` in quotes is found as it is, a `-word` is left out.

Narrow the search by title, author, subject, region, century, archive or printed edition, and choose the order:

```text
owr search --author sophokles --language en
owr search --century=-5..-3 --category drama --sort oldest
owr search --region south-asia --category medicine
owr search homer --imprint oxford
```

Centuries before the Common Era are negative: `-4` is the 4th century BCE, `-5..-3` a span, `4..` everything from the 4th CE on. `--saved` keeps to texts on your computer.

Look at a work, its editions and its commentaries. A work is named by its ID, `owr-000001`, or just `1`:

```text
owr show 1
```

Every work has a lasting link made of its ID, `https://openworldrepo.com/owr-000001`.

Download the original TEI file. It is checked against its published SHA-256:

```text
owr get 1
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

Conversion removes the markup of the source files and leaves the wording as it is. Square brackets hold words that the editor of the print takes out, `⟨ ⟩` words that he adds.

Cite a work, or a place in it, in APA, Chicago, MLA or [İSNAD](https://www.isnadsistemi.org), or as BibTeX and RIS for Zotero and other reference managers:

```text
owr cite 1 --number 1.23
owr cite 1 --edition 2 --style isnad
owr cite 1 2 424 --style bibtex -o sources.bib
```

Names stand as the catalog has them, and pages are those of the print behind the text: compare both with the print before you publish. `--names tr` gives Turkish names, `--names original` the title in its own language.

Other commands: `owr list`, `owr sources`, `owr update` for the latest catalog. Add `--json` to any command for machine-readable output, and `--help` for its options.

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
| `perseus` | [Perseus Digital Library](https://www.perseus.tufts.edu) | 2,131 |
| `first1kgreek` | [First Thousand Years of Greek](https://opengreekandlatin.github.io/First1KGreek/) | 1,203 |
| `sarit` | [SARIT](https://sarit.indology.info) | 83 |

If Open World Repo cannot be reached, a text is fetched from the archive it came from. Either way its checksum has to match.

Islamic works are in the sister project, [Open Islamic Repo](https://openislamicrepo.com), with its own program, `isrepo`.

## Files

Downloaded texts and catalogs are kept in the `owrep` folder of your user data folder. Set `OWREP_HOME` to use another place.

## Licence

The program is under the [MIT licence](LICENSE). The built-in catalog is from Open World Repo, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

**The texts have their own licences**, stated for each edition. Most are [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/): credit required, and adaptations under the same licence. Every export ends with its source and licence for this reason, also with `--no-links` and `--no-ids`.
