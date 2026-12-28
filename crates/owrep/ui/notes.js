// The reader's highlights and notes: the page that lists them, and the dialog that changes one.
import { h, button, call, t, ui, icon, inLanguage, number, plain, report, toast } from "./lib.js";
import { save as saveFile } from "./bridge.js";
import { quoted, styleOf, STYLES, today } from "./cite.js";
import { copy } from "./share.js";
import { sure } from "./settings.js";

export const COLORS = ["yellow", "green", "blue", "pink"];

/** The page as printed, or the number of a hadith or verse. */
export const placed = (n) => (n.page ? (n.volume ? `${n.volume}/${n.page}` : `${n.page}`) : n.label ?? "");

export const palette = (now, choose) => h("div.colors", { role: "group", "aria-label": t.notes.color }, COLORS.map((name, i) =>
  h("button", { type: "button", "data-color": i, title: t.notes[name], "aria-label": t.notes[name], "aria-pressed": now === null ? null : String(now === i), onclick: () => choose(i) })));

/** Shows one note to read, write and recolor. `done` gets the changed note, or null if it is gone. */
export function noting(note, { state, work, done, go, write = false }) {
  const dialog = document.getElementById("dialog");
  const words = h("textarea", { value: note.note, placeholder: t.notes.write, "aria-label": t.notes.note, dir: "auto", rows: 5 });
  let color = note.color;
  const colors = palette(color, (i) => {
    color = i;
    for (const [at, b] of [...colors.children].entries()) b.setAttribute("aria-pressed", String(at === i));
  });
  const keep = async () => {
    if (color === note.color && words.value.trim() === note.note) return;
    try {
      done(await call("note_change", { note: note.id, color, words: words.value }));
    } catch (error) {
      report(error);
    }
  };
  const remove = async () => {
    dialog.close();
    if (words.value.trim() && !(await sure(t.notes.del_q, t.notes.del))) return;
    try {
      await call("note_remove", { note: note.id });
      done(null);
    } catch (error) {
      report(error);
    }
  };
  const take = async (e) => {
    const from = e.currentTarget;
    try {
      copy(await quoted(state, work, note.index ?? 0, note.quote, note), from);
    } catch (error) {
      report(error);
    }
  };
  dialog.replaceChildren(h("form", { onsubmit: async (e) => { e.preventDefault(); await keep(); dialog.close(); } },
    h("header.line", {}, h("h2", {}, t.notes.note), colors),
    h("blockquote", { dir: "auto", "data-color": note.color }, note.quote),
    words,
    h("div.actions", {}, h("button.main", { type: "submit" }, t.notes.save),
      note.index === null ? null : h("button.plain", { type: "button", onclick: take }, icon("copy"), h("span", {}, t.notes.quote)),
      go ? h("button.plain", { type: "button", onclick: async () => { await keep(); dialog.close(); go(); } }, icon("library"), h("span", {}, t.read)) : null,
      h("button.plain", { type: "button", onclick: remove }, icon("bin"), h("span", {}, t.notes.del)))));
  dialog.showModal();
  if (write) words.focus();
}

/** Every note as a line: its words, what the reader wrote, and its place. */
export const noteLine = (note, language, onclick) => h("button.noted", { type: "button", "data-color": note.color, onclick },
  h("span.quote", inLanguage(language ?? "und"), note.quote),
  note.note ? h("span.words", { dir: "auto" }, note.note) : null,
  h("small", { dir: "ltr" }, placed(note)));

const shown = { text: "", color: null };

export async function notes(section, { state, save }) {
  const { works, notes: all } = await call("notes", { ui });
  const byId = new Map(works.map((w) => [w.id, w]));
  const results = h("div.chapters");
  const again = () => notes(section, { state, save }).catch(report);

  function draw() {
    const words = plain(shown.text).split(/\s+/).filter(Boolean);
    const fits = (n) => (shown.color === null || n.color === shown.color) && (!words.length || ((text) => words.every((w) => text.includes(w)))(plain([n.quote, n.note, byId.get(n.work)?.title, byId.get(n.work)?.author].join(" "))));
    const some = all.filter(fits);
    // What was worked on last stands first.
    const last = new Map();
    for (const n of some) last.set(n.work, Math.max(last.get(n.work) ?? 0, n.time));
    const chapters = [...last].sort((a, b) => b[1] - a[1]).map(([id]) => {
      const work = byId.get(id) ?? { id, title: id, author: "" };
      const own = some.filter((n) => n.work === id).sort((a, b) => a.edition.localeCompare(b.edition) || a.at - b.at || a.from - b.from);
      return h("section", {},
        h("header.line", {}, h("h2", { dir: "auto" }, byId.has(id) ? h("a", { href: `#/w/${id}` }, work.title) : work.title), h("span", { dir: "auto" }, work.author)),
        h("div.notes", {}, own.map((n) => noteLine(n, work.original_language, () => open(n, work)))));
    });
    results.replaceChildren(...(chapters.length ? chapters : [h("p.empty", {}, all.length ? t.notes.none : t.notes.empty)]));
  }

  async function open(note, row) {
    const work = await call("work", { id: row.id, ui }).catch(() => row);
    noting(note, { state, work, done: again, go: note.index === null ? null : () => { location.hash = `#/r/${note.work}/${note.index}/${note.at}`; } });
  }

  const file = h("input", { type: "file", accept: ".json,application/json", hidden: true, onchange: async () => {
    try {
      const saved = JSON.parse(await file.files[0].text());
      if (!Array.isArray(saved?.notes)) throw 0;
      toast(t.notes.loaded.replace("{n}", number(await call("notes_load", { notes: saved.notes }))));
      again();
    } catch {
      toast(t.notes.bad);
    }
    file.value = "";
  } });
  const field = h("input", { type: "search", value: shown.text, placeholder: t.notes.find, "aria-label": t.notes.find, dir: "auto", autocomplete: "off", spellcheck: "false", oninput: () => { shown.text = field.value; draw(); } });
  const colors = palette(shown.color, (i) => {
    shown.color = shown.color === i ? null : i;
    for (const [at, b] of [...colors.children].entries()) b.setAttribute("aria-pressed", String(at === shown.color));
    draw();
  });
  for (const [at, b] of [...colors.children].entries()) b.setAttribute("aria-pressed", String(at === shown.color));

  section.replaceChildren(
    h("header.head", {}, h("div.strip", { "aria-hidden": "true" }), h("h1", {}, t.notes.notes),
      all.length ? [h("label.search", {}, icon("search"), field), h("div.filters", {}, colors)] : null),
    h("div.body", {},
      h("div.line.tools", {}, h("p", {}, t.notes.own),
        h("div.pair", {}, all.length ? h("button.plain", { type: "button", onclick: () => writing({ state, save }) }, icon("out"), h("span", {}, t.notes.out)) : null,
          h("button.plain", { type: "button", onclick: () => file.click() }, icon("down"), h("span", {}, t.notes.load)), file)),
      results));
  draw();
}

/** Asks how the notes are written out. `work` keeps to the notes on one work. */
export function writing({ state, save, work = null }) {
  const dialog = document.getElementById("dialog");
  let format = "rtf";
  let style = ["bibtex", "ris"].includes(styleOf(state)) ? "chicago" : styleOf(state);
  const FORMATS = { rtf: "Word", md: "md", csv: "csv", json: "json" };
  const about = h("p.tip");
  const tell = () => { about.textContent = t.notes[`as_${format}`]; styles.hidden = format === "json"; };
  const styles = h("div.segments", { role: "group", "aria-label": t.cite.cite }, Object.entries(STYLES).slice(0, 4).map(([id, name]) =>
    h("button", { type: "button", dir: "ltr", "aria-pressed": String(style === id), onclick: (e) => {
      style = id;
      state.cite = id;
      save();
      for (const b of styles.children) b.setAttribute("aria-pressed", String(b === e.currentTarget));
    } }, name)));
  const go = h("button.main", { type: "submit" }, t.export);
  dialog.replaceChildren(h("form", { onsubmit: async (event) => {
    event.preventDefault();
    go.disabled = true;
    try {
      const done = await saveFile({ notes: { format, style, ui, day: today(), list: t.notes.sources, work } }, () => {});
      dialog.close();
      if (done) toast(t.saved);
    } catch (error) {
      report(error);
    }
    go.disabled = false;
  } },
    h("h2", {}, t.notes.out),
    h("div.formats", { dir: "ltr" }, Object.entries(FORMATS).map(([id, name]) => h("label", {}, h("input", { type: "radio", name: "format", value: id, checked: id === format, onchange: () => { format = id; tell(); } }), h("span", {}, name)))),
    about, styles,
    h("div.actions", {}, go, h("button.plain", { type: "button", onclick: () => dialog.close() }, t.cancel))));
  tell();
  dialog.showModal();
}
