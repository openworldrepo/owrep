// Citations of a work or of a place in it, ready to copy.
import { h, button, call, t, ui, icon, editionName, plainNote, report, toast } from "./lib.js";
import { save as saveFile } from "./bridge.js";
import { copy, sharing } from "./share.js";

export const STYLES = { apa: "APA", chicago: "Chicago", mla: "MLA", isnad: "İSNAD", bibtex: "BibTeX", ris: "RIS" };
const DATA = ["bibtex", "ris"];

/** The style chosen last. */
export const styleOf = (state) => state.cite ?? "apa";

export function today() {
  const now = new Date();
  const two = (n) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

export const plainLine = ({ before, title, after }) => before + title + after;
const shownLine = ({ before, title, after }) => [before, title ? h("i", {}, title) : null, after];

const ask = (work, edition, style, spot) => call("cite", { id: work.id, edition, style, ui, spot, day: today() });

/** Words of a text with their source under them, as they go into an article. */
export async function quoted(state, work, edition, quote, spot) {
  // Records for programs cannot stand under a quotation.
  const { note, url } = await ask(work, edition, DATA.includes(styleOf(state)) ? "chicago" : styleOf(state), spot);
  const line = plainLine(note);
  return `«${quote}»\n${line}${line.includes(url) ? "" : `\n${url}`}`;
}

/** `spot` is the volume, page and number where the reader is. */
export function citing(work, edition, { state, save, spot = {} }) {
  const dialog = document.getElementById("dialog");
  const c = t.cite;
  let place = { volume: spot.volume ?? null, page: spot.page ?? null, label: spot.label ?? null };
  const out = h("div.cited", { "aria-live": "polite" });
  let turn = 0;

  const box = (name, line) => {
    const text = plainLine(line);
    return h("section", {}, h("header", {}, h("h3", {}, name), h("button.plain", { type: "button", onclick: (e) => copy(text, e.currentTarget) }, icon("copy"), h("span", {}, c.copy))),
      h("p", { dir: "auto" }, shownLine(line)));
  };
  async function draw() {
    const now = ++turn;
    try {
      const { note, entry } = await ask(work, edition, styleOf(state), place);
      if (now !== turn) return;
      const data = DATA.includes(styleOf(state));
      out.replaceChildren(...(data
        ? [h("section", {}, h("header", {}, h("h3", {}, STYLES[styleOf(state)]), h("button.plain", { type: "button", onclick: (e) => copy(entry.before, e.currentTarget) }, icon("copy"), h("span", {}, c.copy)), button("out", c.file, file)),
            h("pre", { dir: "ltr", tabindex: "0" }, entry.before))]
        : [box(c.foot, note), box(c.list, entry)]));
    } catch (error) {
      report(error);
    }
  }
  async function file() {
    try {
      if (await saveFile({ cite: { id: work.id, edition, style: styleOf(state), ui, spot: place, day: today() } }, () => {})) toast(t.saved);
    } catch (error) {
      report(error);
    }
  }
  const styles = h("div.segments", { role: "group", "aria-label": t.cite.cite }, Object.entries(STYLES).map(([id, name]) =>
    h("button", { type: "button", dir: "ltr", "aria-pressed": String(styleOf(state) === id), onclick: (e) => {
      state.cite = id;
      save();
      for (const b of styles.children) b.setAttribute("aria-pressed", String(b === e.currentTarget));
      where.hidden = DATA.includes(id);
      draw();
    } }, name)));
  const digits = (value) => value.replace(/[\u0660-\u0669\u06f0-\u06f9]/g, (d) => d.charCodeAt(0) & 15).replace(/\D/g, "").slice(0, 5);
  const field = (key, label) => h("label.field", {}, h("span", {}, label), h("input", { type: "text", inputmode: "numeric", dir: "ltr", autocomplete: "off", value: place[key] ?? "", oninput: (e) => {
    e.target.value = digits(e.target.value);
    place = { ...place, [key]: e.target.value ? Number(e.target.value) : null };
    draw();
  } }));
  const where = h("div.spot", { hidden: DATA.includes(styleOf(state)) }, field("volume", c.vol), field("page", t.page));
  const editions = [...work.editions_list].sort((a, b) => a.index - b.index);
  const name = (e) => [editionName(e, editions), e.note && plainNote(e.note)].filter(Boolean).join(t.comma);
  dialog.replaceChildren(h("form.wide", { method: "dialog" },
    h("h2", {}, c.cite), h("p", { dir: "auto" }, [work.title, work.author].filter(Boolean).join(t.comma)),
    editions.length > 1 ? h("label.field", {}, h("span", {}, t.editions), h("select", { onchange: (e) => { edition = Number(e.target.value); draw(); } }, editions.map((e) => h("option", { value: e.index, selected: e.index === edition }, name(e))))) : null,
    styles, where, out, h("p.tip", {}, c.check),
    h("div.actions", {}, h("button.main", {}, t.close), h("button.plain", { type: "button", onclick: () => { dialog.close(); sharing(work); } }, icon("share"), h("span", {}, t.share.share)))));
  draw();
  dialog.showModal();
}
