// Small helpers shared by the views.
export { call } from "./bridge.js";

/** Builds an element: h("a.row", { href, onclick }, child, "text", null). */
export function h(tag, props = {}, ...children) {
  const [name, ...classes] = tag.split(".");
  const element = document.createElement(name || "div");
  if (classes.length) element.className = classes.join(" ");
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key.startsWith("on")) element.addEventListener(key.slice(2), value);
    else if (key === "style") for (const [k, v] of Object.entries(value)) element.style.setProperty(k, v);
    else if (key === "value" || key === "checked") element[key] = value;
    else element.setAttribute(key, value === true ? "" : value);
  }
  element.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
  return element;
}

const PATHS = {
  library: "M3 20.5h18M5 20.5V5h3.5v15.500M8.500 20.500V8H12v12.500M13.300 8.800l3.200-.9 3.400 12.100",
  mine: "M6 3.500h12v17l-6-4.300-6 4.300z",
  settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.800v4.400M9 14.800v4.400",
  search: "M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.300 15.300 20.500 20.500",
  detail: "M4 6h7M15 6h5M4 12h3M11 12h9M4 18h9M17 18h3M13 4v4M9 10v4M15 16v4",
  back: "M14.500 5 7.500 12l7 7",
  forward: "M9.500 5l7 7-7 7",
  close: "M5.500 5.500l13 13M18.500 5.500l-13 13",
  contents: "M4 6h2M9 6h11M4 12h2M9 12h11M4 18h2M9 18h11",
  text: "M3 19 8.500 5h1L15 19M5 14.500h8M16 19l2.800-7h.8l2.400 7M16.800 17h4.400",
  star: "M12 3.800l2.500 5.300 5.800.7-4.300 4 1.100 5.700L12 16.700l-5.100 2.800L8 13.800l-4.300-4 5.800-.7z",
  down: "M12 4v11M7 10.500l5 5 5-5M5 20h14",
  check: "M5 12.500l4.500 4.500L19 7.500",
  bin: "M5 7h14M10 7V4.500h4V7M7 7l.8 13h8.400L17 7",
  out: "M12 15V4M7.500 8 12 3.500 16.500 8M5 13v7h14v-7",
  copy: "M9 8.500h11v12H9zM15.500 8.500v-5h-11v12H9",
  share: "M15.700 7.300 8.300 10.900M8.300 13.100l7.400 3.600M18 8.500a2.600 2.600 0 1 0 0-5.200 2.600 2.600 0 0 0 0 5.200zM6 14.600a2.600 2.600 0 1 0 0-5.200 2.600 2.600 0 0 0 0 5.200zM18 20.700a2.600 2.600 0 1 0 0-5.200 2.600 2.600 0 0 0 0 5.200z",
  open: "M13.500 4H20v6.500M20 4l-9.500 9.500M17.500 13.500V20H4V6.500h6.500",
  cite: "M4.500 6h6v6.500c0 3-1.500 5-4.500 5.500M13.500 6h6v6.500c0 3-1.500 5-4.500 5.500",
  notes: "M14.500 4.500l5 5L9 20H4v-5zM12 7l5 5",
  before: "M6 15l6-6 6 6",
  after: "M6 9l6 6 6-6",
  sun: "M12 7.500a4.500 4.500 0 1 0 0 9 4.500 4.500 0 0 0 0-9zM12 2.500v2M12 19.500v2M2.500 12h2M19.500 12h2M5.300 5.300l1.400 1.400M17.300 17.300l1.400 1.400M18.700 5.300l-1.400 1.400M6.700 17.300l-1.400 1.400",
  globe: "M12 3.500a8.500 8.500 0 1 0 0 17 8.500 8.500 0 0 0 0-17zM3.500 12h17M12 3.500c-5 5-5 12 0 17M12 3.500c5 5 5 12 0 17",
  disk: "M4 6.500C4 3.200 20 3.200 20 6.500v11c0 3.300-16 3.300-16 0zM4 6.500c0 3.300 16 3.300 16 0M4 12c0 3.300 16 3.300 16 0",
  link: "M4 5h16v11H4zM9 20h6M12 16v4M9.500 12.500l5-5M10.500 7.500h4v4",
  keys: "M3 6.500h18v11H3zM6.500 10h.01M10 10h.01M13.500 10h.01M17 10h.01M8 14h8",
  info: "M12 3.500a8.500 8.500 0 1 0 0 17 8.500 8.500 0 0 0 0-17zM12 11v5.500M12 7.700v.01",
  pen: "M14.500 4.500l5 5L9 20H4v-5zM12 7l5 5",
  plus: "M12 5v14M5 12h14",
  docs: "M6 3.500h8l4.500 4.500v12.500H6zM13.500 3.500V8.500h5M9 12.500h6.500M9 16h6.500",
  compare: "M3.500 4.500h7v15h-7zM13.500 4.500h7v15h-7zM6 8.500h2M6 12h2M16 8.500h2M16 15.500h2",
  split: "M3.500 4.500h17v15h-17zM12 4.500v15",
  theme: "M12 3.500a8.500 8.500 0 1 0 0 17zM12 3.500a8.500 8.500 0 0 1 0 17M12 8.500h5M12 12h8M12 15.500h5",
  undo: "M8.500 5 4.500 9l4 4M5 9h9a5.500 5.500 0 0 1 0 11h-4",
  redo: "M15.500 5l4 4-4 4M19 9h-9a5.500 5.500 0 0 0 0 11h4",
  al_start: "M4 6h16M4 10h10M4 14h16M4 18h10",
  al_center: "M4 6h16M7 10h10M4 14h16M7 18h10",
  al_end: "M4 6h16M10 10h10M4 14h16M10 18h10",
  al_justify: "M4 6h16M4 10h16M4 14h16M4 18h16",
  rtl: "M11 4.500v11M15 4.500v11M18 4.500h-8a3.300 3.300 0 0 0 0 6.600h1M20 19H5M8 16.500 5 19l3 2.500",
  bullets: "M9.500 6H20M9.500 12H20M9.500 18H20M5 6h.01M5 12h.01M5 18h.01",
  numbers: "M10 6h10M10 12h10M10 18h10M4.500 4.500 6 4v4.500M4.200 15.500c.6-1.200 2.700-1 2.500.5-.1 1-2.500 2.300-2.500 3.300h2.600",
  table: "M3.500 5h17v14h-17zM3.500 10h17M3.500 14.500h17M9.500 5v14M15 5v14",
  line: "M4 12h16M8 7h8M8 17h8",
  shelves: "M3 11h18M3 21h18M5.500 11V4M9 11V4M12.500 11V6M5.500 21v-7M9 21v-6M14 21v-7M18 21v-7",
};

export function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", PATHS[name]);
  svg.append(path);
  return svg;
}

export const button = (name, label, onclick, extra = {}) =>
  h("button.icon", { type: "button", title: label, "aria-label": label, onclick, ...extra }, icon(name));

// The sentences of the interface.
export let t = {};
export let ui = "en";
export const MENU = {
  en: "English", tr: "Türkçe", ar: "العربية", zh: "简体中文", hi: "हिन्दी", es: "Español", fr: "Français", bn: "বাংলা",
  pt: "Português", ru: "Русский", id: "Bahasa Indonesia", ur: "اردو", de: "Deutsch", ja: "日本語", mr: "मराठी",
  vi: "Tiếng Việt", te: "తెలుగు", ha: "Hausa", sw: "Kiswahili", fa: "فارسی",
};
let languageNames;

export async function speak(language) {
  t = await (await fetch(`lang/${language}.json`)).json();
  ui = language;
  document.documentElement.lang = language;
  document.documentElement.dir = t.dir;
  try {
    languageNames = new Intl.DisplayNames([language, "en"], { type: "language", fallback: "none" });
  } catch {
    languageNames = null;
  }
}

export function languageName(code) {
  let name = t.tongues[code];
  if (name) return name[0].toLocaleUpperCase(ui) + name.slice(1);
  try {
    name = languageNames?.of(code);
  } catch {
    // Not a code this system knows.
  }
  return name || code;
}

export const number = (n) => n.toLocaleString(ui === "ar" || ui === "fa" || ui === "ur" ? "en" : ui);
export function megabytes(bytes) {
  const n = bytes / 1e6;
  return t.mb.replace("{n}", number(Number(n >= 100 ? n.toFixed(0) : n >= 0.095 ? n.toFixed(1) : Math.max(n, 0.01).toFixed(2))));
}
const ROMAN = ",I,II,III,IV,V,VI,VII,VIII,IX,X,XI,XII,XIII,XIV,XV,XVI,XVII,XVIII,XIX,XX,XXI".split(",");
/** The number of a century as each language writes it. */
function ordinal(n) {
  if (ui === "en") return n + (n > 10 && n < 14 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th"));
  if (ui === "fr") return ROMAN[n] + (n === 1 ? "er" : "e");
  if (["es", "pt", "ru"].includes(ui)) return ROMAN[n];
  return ["de", "tr"].includes(ui) ? `${n}.` : String(n);
}
/** Centuries before the Common Era are negative. Zero stands for works without a date. */
export const century = (n) => (n ? (n < 0 ? t.bce : t.century).replace("{n}", ordinal(Math.abs(n))) : t.undated);
export const when = (work) => (work.century ? t.short[Number(work.century > 0)].replace("{n}", ordinal(Math.abs(work.century))) : "");
export const category = (id) => t.cats[id] ?? id;

const GROUPS = {
  faith: ["scripture", "religion"],
  thought: ["philosophy", "law", "politics"],
  past: ["history", "biography", "geography", "military"],
  verse: ["poetry", "drama", "narrative"],
  word: ["oratory", "letters", "language"],
  nature: ["mathematics", "astronomy", "medicine", "science", "music"],
};
export { GROUPS };
export const groupOf = (id) => Object.keys(GROUPS).find((g) => GROUPS[g].includes(id)) ?? "other";

export const RTL = new Set(["syr", "yi", "ar", "fa", "ur", "ps", "ug", "prs", "he", "nqo", "ku", "ks", "sd"]);
/** Attributes for a text in a given language. */
export const inLanguage = (code) => ({ lang: code, dir: RTL.has(code) ? "rtl" : "auto" });

// The steps of the settings, and what a text looks like with them.
export const SCALES = [0.9, 1, 1.1, 1.25];
export const SIZES = [0.85, 1, 1.15, 1.3, 1.5, 1.75];
export const LINES = [0.85, 1, 1.15, 1.35];
export const WIDTHS = [0.8, 1, 1.25, 1.6];
export const FACES = { alegreya: "Alegreya", sans: "Alegreya Sans" };

export function dressText(element, state) {
  element.style.setProperty("--zoom", SIZES[state.size]);
  element.style.setProperty("--lead", LINES[state.lines]);
  element.style.setProperty("--measure", WIDTHS[state.width]);
  element.style.setProperty("--face", FACES[state.face]);
  element.dataset.paper = state.paper;
  element.classList.toggle("justify", state.justify);
  element.classList.toggle("no-pages", !state.pages);
}

let hide;
export function toast(text) {
  const element = document.getElementById("toast");
  element.textContent = text;
  element.classList.add("on");
  clearTimeout(hide);
  hide = setTimeout(() => element.classList.remove("on"), 4500);
}

/** Tells what went wrong. A download the reader stopped is not a mistake. */
export function report(error) {
  if (error !== "cancelled") toast(t[error === "offline" || error === "unwritable" ? error : "failed"]);
}

// Letters without accents and spelling variants, as the engine compares them.
const VARIANTS = { "ٱ": "ا", "أ": "ا", "إ": "ا", "آ": "ا", "ى": "ي", "ی": "ي", "ئ": "ي", "ؤ": "و", "ة": "ه", "ک": "ك", "گ": "ك", "ı": "i", "ς": "σ", "ϲ": "σ", "æ": "ae", "œ": "oe" };
export function plain(text) {
  const bare = text.normalize("NFKD").replace(/[\p{M}ـ'’‘`ʿʾʼ]/gu, "").toLowerCase();
  return bare.replace(/[ٱأإآىیئؤةکگıςϲæœ]/g, (c) => VARIANTS[c]).replace(/^ال(?=..)/, "");
}

/** The text with the words of a search marked. */
export function marked(text, query) {
  const words = plain(query ?? "") && query.split(/[\s\p{P}]+/u).map(plain).filter(Boolean);
  if (!words) return [text];
  // Short words only as a whole: many longer ones hold them.
  const hit = (word) => words.some((w) => (w.length < 4 ? word === w || (word.length === w.length + 1 && /^[وفبلك]/.test(word) && word.endsWith(w)) : word.includes(w)));
  return text.split(/([\s\p{P}]+)/u).map((word, i) => (i % 2 === 0 && word && hit(plain(word)) ? h("mark", {}, word) : word));
}

/** The language of an edition, with its number if there are others in it. */
export const editionName = (edition, all) => (all.filter((e) => e.language === edition.language).length > 1
  ? `${languageName(edition.language)} (${edition.index + 1})` : languageName(edition.language));

/** What the catalogue says about an edition, without addresses. */
export const plainNote = (note) => note.replace(/https?:\/\/\S+\s*\|?\s*/g, "");

/** Chinese and Japanese put no space between words, so each character counts as one. Tibetan has a sign between syllables. */
const ALONE = /[\u3005-\u3007\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff\u{20000}-\u{3ffff}]/gu;
export const standsAlone = (text) => text.trimEnd().match(/.$/u)?.[0].match(ALONE) !== null && text.length > 0;
export const countWords = (text) => (text.match(ALONE)?.length ?? 0) + text.replace(ALONE, " ").split(/[\s\u0f0b-\u0f14]+/).filter((w) => /[\p{L}\p{N}]/u.test(w)).length;
