"""Search, download, convert and cite the world's written heritage from the Open World Repo."""

from __future__ import annotations

import json
import signal
import sys
from pathlib import Path
from typing import Any

from . import _owrep
from ._owrep import __version__

__all__ = ["search", "work", "sources", "fetch", "export", "cite", "update", "app", "__version__"]


def search(
    query: str = "",
    *,
    category: str | None = None,
    region: str | None = None,
    language: str | None = None,
    author: str | None = None,
    source: str | None = None,
    title: str | None = None,
    imprint: str | None = None,
    century: str | int | None = None,
    saved: bool = False,
    sort: str = "relevance",
) -> list[dict[str, Any]]:
    """Works matching every word of the query, best first. An empty query lists all works.

    The query may be an ID. "A phrase" in double quotes is found as it is, a -word is left out.

    `category`, `region`, `language` and `source` take several values with commas between them.
    `imprint` looks for words of the printed edition: publisher, editor, place or year. `century` is
    that of the author, negative before the Common Era: 2, -4, "-5..-3", "4.." or "..-1". `saved`
    keeps to texts on this computer. `sort` is "relevance", "oldest", "newest", "title", "author" or
    "longest".
    """
    century = None if century is None else str(century)
    return json.loads(
        _owrep.search(
            query, category, region, language, author, source, title, imprint, century, saved, sort
        )
    )


def work(key: str | int) -> dict[str, Any]:
    """One work by ID ("owr-000001" or 1), slug or upstream ID. Raises LookupError."""
    return json.loads(_owrep.work(str(key)))


def sources() -> list[dict[str, Any]]:
    """The archives the catalog draws on."""
    return json.loads(_owrep.sources())


def fetch(key: str | int, *, edition: int | None = None, language: str | None = None) -> Path:
    """Download a text, check its SHA-256 and return the path of the local copy."""
    return Path(_owrep.fetch(str(key), edition, language))


def export(
    key: str | int,
    format: str,
    *,
    edition: int | None = None,
    language: str | None = None,
    links: bool = True,
    ids: bool = True,
    pages: bool = False,
    notes: bool = True,
) -> str:
    """Convert a text to "txt", "md", "json" or "csv" and return the result.

    `notes=False` leaves out the notes of editors and translators.
    """
    return _owrep.convert(str(key), format, edition, language, links, ids, pages, notes)


def cite(
    key: str | int,
    style: str = "apa",
    *,
    page: str | int | None = None,
    number: str | int | None = None,
    names: str = "en",
    edition: int | None = None,
    language: str | None = None,
) -> dict[str, str]:
    """A citation: "note" for the text or a footnote, "entry" for the bibliography.

    `style` is "apa", "chicago", "mla", "isnad", "bibtex" or "ris"; the last two have only an entry.
    `page` is 23 or "1/23" for a page of a volume, `number` a place that all
    editions share, such as book and line "1.23". `names` is "tr" for Turkish names and "original" for
    the title in its own language.
    """
    place = [None if p is None else str(p) for p in (page, number)]
    note, entry = _owrep.cite(str(key), style, *place, names, edition, language)
    return {"note": note, "entry": entry}


def update() -> tuple[bool, str]:
    """Download the latest catalog. Returns whether it was newer, and its version."""
    return _owrep.update()


def _python() -> str:
    """The interpreter for a shortcut: on Windows the one that opens no console."""
    program = Path(sys.executable or "")
    quiet = program.with_name("pythonw.exe") if program.name else program
    return str(quiet if sys.platform == "win32" and quiet.is_file() else program)


def main() -> None:
    # Python would only take note of Ctrl+C while the program runs.
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    sys.exit(_owrep.main(["isr", *sys.argv[1:]], _python()))


def main() -> None:
    # Python would only take note of Ctrl+C while the program runs.
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    sys.exit(_owrep.main(["owr", *sys.argv[1:]], _python()))


def app() -> None:
    """Open the desktop app and return when its window is closed."""
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    sys.exit(_owrep.main(["owr", "app"], _python()))
