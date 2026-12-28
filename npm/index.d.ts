export interface Edition {
  source_id: string;
  role?: string | null;
  upstream_id?: string | null;
  upstream_version?: string | null;
  upstream_url?: string | null;
  type: "text" | "media";
  format: string;
  language: string;
  path?: string | null;
  external_url?: string | null;
  /** File names of an edition in several files; path and external_url are then their folder. */
  parts?: string[];
  editor?: string | null;
  publisher?: string | null;
  publication_year?: string | null;
  size_bytes?: number | null;
  checksum_sha256?: string | null;
  license: string;
  [field: string]: unknown;
}

export interface Work {
  id: string;
  slug: string;
  title: Record<string, string>;
  author: Record<string, string>;
  aliases: string[];
  /** Negative before the Common Era: -4 is the 4th century BCE. */
  author_century?: number | null;
  author_dates?: string | null;
  category: string;
  region: string;
  original_language: string;
  languages: string[];
  relations?: { type: string; target: string }[];
  sources: Edition[];
  [field: string]: unknown;
}

export interface Source {
  id: string;
  name: string;
  url: string;
  license: string | null;
  [field: string]: unknown;
}

export interface Filter {
  /** Several values with commas between them, as in "history,biography". Also for region, language and source. */
  category?: string;
  region?: "mediterranean" | "near-east" | "africa" | "europe" | "central-asia" | "south-asia" | "east-asia" | string;
  language?: string;
  author?: string;
  /** ID of an archive, as in sources(). */
  source?: string;
  title?: string;
  /** Words of the printed edition a text follows: publisher, editor, place or year. */
  imprint?: string;
  /** Century of the author, negative before the Common Era: 2, -4, "-5..-3", "4.." or "..-1". */
  century?: number | string;
  /** Only works with a text on this computer. */
  saved?: boolean;
  sort?: "relevance" | "oldest" | "newest" | "title" | "author" | "longest";
}

/** Works matching every word of the query, best first. An empty query lists all works. The query may be an ID; "a phrase" in double quotes is found as it is, a -word is left out. */
export function search(query?: string, options?: Filter & { limit?: number }): Work[];
/** One work by ID ("owr-000001" or 1), slug or upstream ID. Throws if there is none. */
export function work(key: string | number): Work;
/** The archives the catalog draws on. */
export function sources(): Source[];
/** Download a text, check its SHA-256, save it and return the path. An edition in several files is saved as a folder. */
export function get(key: string | number, options?: { edition?: number; language?: string; output?: string; force?: boolean }): string;
/** Convert a text and return the result. */
export function exportText(
  key: string | number,
  format: "txt" | "md" | "json" | "csv",
  options?: { edition?: number; language?: string; links?: boolean; ids?: boolean; pages?: boolean; notes?: boolean },
): string;
/** A citation: `note` for the text or a footnote, `entry` for the bibliography. BibTeX and RIS have only an entry. */
export function cite(
  key: string | number,
  style?: "apa" | "chicago" | "mla" | "isnad" | "bibtex" | "ris",
  options?: {
    /** 23, or "1/23" for a page of a volume. */
    page?: number | string;
    /** A place that all editions share, such as book and line "1.23". */
    number?: number | string;
    /** "tr" for Turkish names, "original" for the title in its own language. */
    names?: string;
    edition?: number;
  },
): { note: string; entry: string };
/** Download the latest catalog. */
export function update(): { updated: boolean; version: string };
/** Path of the owr program for this computer. */
export function binary(): string;
