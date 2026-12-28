// Works as books on a shelf, as rows of a list, and as a cover.
import { h, t, when, category, groupOf, languageName, inLanguage, number, ui } from "./lib.js";

/** The tooling follows the home of a book: meander, laurel, lotus, waves, stepped diamonds, vine. */
const HOMES = { mediterranean: 1, "south-asia": 3, "central-asia": 3, "east-asia": 4, "near-east": 5, africa: 5, europe: 6 };
const home = (work) => (work.original_language === "la" ? 2 : (HOMES[work.region] ?? 6));
const grain = (id) => ([...id].reduce((sum, c) => sum * 31 + c.charCodeAt(0), 7) >>> 0) % 240;
const LOOSE = new Set("of the and a an in on to for by with de del la le les et ou du des en y el los las e di il i o der die das und von zu im ein eine a ve ile и в на с о περὶ εἰς πρὸς κατὰ καὶ ἢ ὁ ἡ τὸ τοῦ τῆς τῶν ad in cum ex".split(" "));

/** As many whole words of a title as fit in the room. */
function shorten(title, room) {
  const words = title.split(/[([=:«;]/)[0].trim().split(/\s+/);
  const all = [...words];
  while (words.length > 1 && (words.join(" ").length > room || LOOSE.has(words.at(-1).toLowerCase()))) words.pop();
  // A title that begins with "On" says nothing without its next word.
  if (words.length === 1 && LOOSE.has(words[0].toLowerCase())) words.push(...all.slice(1, 2));
  return words.join(" ").replace(/[،,.\-–]+$/, "") || title;
}

const leather = (work) => ({ "--c": `var(--${groupOf(work.category)})`, "--s": `${grain(work.id)}px`, "--age": `url(book/age${(grain(work.id) % 3) + 1}.webp)` });
const about = (work) => [work.title, work.author, when(work)].filter(Boolean).join("\n");

export function spine(work) {
  const editions = Math.min(work.editions, 10);
  const height = 172 + editions * 7 + (grain(work.id) % 5) * 5;
  const width = Math.min(34 + Math.sqrt(work.size / 1e6) * 17, 112);
  const title = work.original ?? work.title;
  return h(
    `a.spine.e${home(work)}${width < 52 ? ".thin" : ""}`,
    { href: `#/w/${work.id}`, title: about(work), style: { ...leather(work), "--w": `${width.toFixed(0)}px`, "--h": `${height}px` } },
    h("b", inLanguage(work.original ? work.original_language : ui), shorten(title, (height - 92) / 6.3)),
  );
}

export function cover(work) {
  const title = work.original ?? work.title;
  return h(
    `div.cover.e${home(work)}`,
    { "aria-hidden": "true", style: leather(work) },
    h("i"),
    h("b", inLanguage(work.original ? work.original_language : ui), shorten(title, 46)),
  );
}

export function row(work, note) {
  const some = work.languages.slice(0, work.languages.length > 4 ? 3 : 4).map(languageName).join(t.comma);
  const languages = work.languages.length > 4 ? `${some} +${number(work.languages.length - 3)}` : some;
  return h(
    "a.row",
    { href: `#/w/${work.id}` },
    h(`span.back.e${home(work)}`, { "aria-hidden": "true", style: leather(work) }),
    h("span.titles", {},
      note ? h("small.note", {}, note) : null,
      h("strong", { dir: "auto" }, work.title),
      h("span.who", { dir: "auto" }, [work.author, when(work)].filter(Boolean).join(t.comma))),
    work.original ? h("span.original", inLanguage(work.original_language), work.original) : null,
    h("span.facts", {}, category(work.category), h("small", {}, languages)),
  );
}
