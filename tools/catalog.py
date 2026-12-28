"""Puts the catalog of a release into owrep-core.

    python3 tools/catalog.py index.json sources.json

Both files come from a release of openworldrepo. BUILT_IN in library.rs has to name its version.
"""
import gzip
import json
import sys
from pathlib import Path

DATA = Path(__file__).parent.parent / "crates/owrep-core/data"

index, sources = (Path(p).read_bytes() for p in sys.argv[1:3])
(DATA / "index.json.gz").write_bytes(gzip.compress(index, 9, mtime=0))
(DATA / "sources.json").write_bytes(sources)
print(len(json.loads(index)), "works,", len(json.loads(sources)), "sources")
