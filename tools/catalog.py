"""Builds the catalog that is compiled into owrep-core.

    python3 tools/catalog.py index.json sources.json names.txt

index.json and sources.json come from a release of openworldrepo. names.txt has the names of well-known
works, one per line: key|original title|English|Turkish|author in Turkish. Once the catalog itself
carries these names, the file can go.
"""
import gzip
import json
import re
import sys
from pathlib import Path

DATA = Path(__file__).parent.parent / "crates/owrep-core/data"

index, sources, names = (Path(p) for p in sys.argv[1:4])
raw = index.read_bytes()
works = json.loads(gzip.decompress(raw) if index.suffix == ".gz" else raw)
key = lambda w: ".".join(w["sources"][0]["upstream_id"].split(".")[:2])  # noqa: E731
first = {}
for work in works:
    first.setdefault(key(work), work)
    # Subjects that catalog 0.0.1 has wrong.
    life = re.match(r"tlg0007\.tlg(\d{3})", key(work))
    if life and int(life[1]) <= 66:
        work["category"] = "biography"
    if key(work) == "tlg0086.tlg025":
        work["category"] = "philosophy"
turkish = {}
for line in names.read_text("utf-8").split("\n"):
    if line:
        upstream, original, english, turk, author = line.split("|")
        work = first[upstream]
        work["title"] |= {work["original_language"]: original, "en": english, "tr": turk}
        turkish[work["author"]["canonical"]] = author
for work in works:
    if name := turkish.get(work["author"]["canonical"]):
        work["author"]["tr"] = name
text = "[\n" + ",\n".join(json.dumps(w, ensure_ascii=False, separators=(",", ":")) for w in works) + "\n]\n"
(DATA / "index.json.gz").write_bytes(gzip.compress(text.encode(), 9, mtime=0))
(DATA / "sources.json").write_bytes(sources.read_bytes())
print(len(works), "works,", len(turkish), "authors with a Turkish name")
