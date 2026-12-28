# owrep-core

The library behind [`owrep`](https://github.com/openworldrepo/owrep): the Open World Repo catalog, search across scripts and spellings, verified downloads, readers for the TEI files of eight archives and for the Chinese and Tibetan texts of Kanripo and Esukhia, citations, and export to txt, md, json and csv.

```rust,no_run
use owrep_core::{export, ExportOptions, Filter, Format, Library};

fn main() -> owrep_core::Result<()> {
    let library = Library::open(owrep_core::default_home())?;
    let work = library.search("ilyada", &Filter::default())[0];
    let edition = library.edition(work, None)?;
    let blocks = library.read(edition)?;
    let source = library.source(&edition.source_id);
    let mut out = std::fs::File::create("iliad.md")?;
    export(&mut out, Format::Md, work, edition, source, &blocks, ExportOptions::default())
}
```

The `net` feature, on by default, provides downloads. Without it, search, parsing and export still work.

The code is under the MIT licence. The built-in catalog is from Open World Repo, CC BY 4.0. Texts carry the licence stated for each edition; some may not be used commercially.
