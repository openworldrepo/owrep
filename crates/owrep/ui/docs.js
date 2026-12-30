// The reader's own documents: the page that lists them, and the ways words from the library get into one.
import { h, button, call, t, ui, icon, inLanguage, number, report, toast } from "./lib.js";
import { hub } from "./hub.js";
import { today } from "./cite.js";
import { sure } from "./settings.js";

/** What a footnote points to. */
export const pointer = (work, edition, spot = {}) => ({
  id: work.id, edition: edition.id ?? null, index: edition.index,
  spot: { volume: spot.volume ?? null, page: spot.page ?? null, label: spot.label ?? null }, day: today(),
});

const line = (text, dir, more = []) => ({ type: "paragraph", attrs: { dir }, content: [...(text ? [{ type: "text", text }] : []), ...more] });

/** A quotation with its footnote, as the editor keeps it. */
export function quotation(quote, language, cite) {
  const dir = inLanguage(language).dir === "rtl" ? "rtl" : null;
  const lines = quote.split("\n").filter(Boolean);
  const note = { type: "footnote", attrs: { cite, text: "" } };
  return { type: "blockquote", content: lines.map((words, i) => line(words, dir, i === lines.length - 1 ? [note] : [])) };
}

export const titled = (doc) => doc.title.trim() || t.desk.untitled;

export const create = (doc = {}) => call("doc_save", { doc: { title: "", tree: { type: "doc", content: [{ type: "paragraph" }] }, ...doc } });

export async function fresh(beside = false) {
  const { id } = await create();
  hub.open(`#/d/${id}`, { beside });
}

/** Puts a quotation into the open document, or asks for one. */
export async function quoteInto({ quote, language, cite }) {
  const node = quotation(quote, language, cite);
  const open = hub.document();
  if (open) {
    open.insert(node);
    return toast(t.desk.added.replace("{name}", open.name()));
  }
  const docs = await call("docs");
  const chosen = docs.length ? await which(docs) : "new";
  if (!chosen) return;
  const doc = chosen === "new" ? { title: "", tree: { type: "doc", content: [] } } : await call("doc", { id: chosen });
  // An empty line after it, to go on writing.
  const content = (doc.tree.content ?? []).filter((n, i, all) => i < all.length - 1 || n.content);
  doc.tree = { ...doc.tree, content: [...content, node, { type: "paragraph" }] };
  const { id } = await call("doc_save", { doc });
  if (hub.roomy()) hub.open(`#/d/${id}`, { beside: true });
  toast(t.desk.added.replace("{name}", titled(doc)));
}

function which(docs) {
  const dialog = document.getElementById("dialog");
  return new Promise((done) => {
    let chosen = null;
    const way = (id, name, mark) => h("button.way", { type: "button", onclick: () => { chosen = id; dialog.close(); } }, icon(mark), h("span", { dir: "auto" }, name));
    dialog.replaceChildren(h("form", { method: "dialog" }, h("h2", {}, t.desk.which),
      h("div.choice", {}, way("new", t.desk.new, "plus"), docs.map((d) => way(d.id, titled(d), "docs"))),
      h("div.actions", {}, h("button.plain", {}, t.cancel))));
    dialog.addEventListener("close", () => done(chosen), { once: true });
    dialog.showModal();
  });
}

/** Copies passages of a text into a document, which remembers where they are from. */
export async function copySection({ work, edition, text, from, to }) {
  const passages = await call("passages", { text, from, count: to - from });
  const rtl = inLanguage(edition.language).dir === "rtl" ? "rtl" : null;
  const lowest = Math.min(9, ...passages.filter((p) => p.k === "heading").map((p) => p.l));
  const content = passages.map((p) => {
    const said = [{ type: "text", text: p.t.replace(/\s+/g, " ") || " " }];
    return p.k === "heading" ? { type: "heading", attrs: { level: Math.min(p.l - lowest + 1, 3), dir: rtl }, content: said } : { type: "paragraph", attrs: { dir: rtl }, content: said };
  });
  const [first] = passages;
  const last = [...content].reverse().find((n) => n.type === "paragraph") ?? content.at(-1);
  last?.content.push({ type: "footnote", attrs: { cite: pointer(work, edition, { volume: first.v, page: first.p, label: first.n }), text: "" } });
  const head = passages.find((p) => p.k === "heading")?.t.trim().slice(0, 60);
  const { id } = await create({ title: head ? `${work.title}: ${head}` : work.title, tree: { type: "doc", content }, origin: { text, edition: edition.id ?? null, from, to } });
  hub.open(`#/d/${id}`, { beside: true });
}

const ago = (time) => new Date(time).toLocaleDateString(ui, { day: "numeric", month: "long", year: "numeric" });

export async function documents(section) {
  const docs = await call("docs");
  const card = (doc) => h("article.sheet-card", {},
    h("a", { href: `#/d/${doc.id}` }, h("strong", { dir: "auto" }, titled(doc)), h("p", { dir: "auto" }, doc.start),
      h("small", {}, `${ago(doc.changed)}${t.comma}${t.desk.words.replace("{n}", number(doc.words))}`)),
    button("bin", t.notes.del, async () => {
      if (!(await sure(t.desk.del_q.replace("{name}", titled(doc)), t.notes.del))) return;
      try {
        await call("doc_remove", { id: doc.id });
        hub.closed(`d/${doc.id}`);
        await documents(section);
      } catch (error) {
        report(error);
      }
    }));
  section.replaceChildren(
    h("header.head", {}, h("div.strip", { "aria-hidden": "true" }), h("div.line", {}, h("h1", {}, t.desk.docs),
      h("button.main", { type: "button", onclick: () => fresh().catch(report) }, t.desk.new))),
    h("div.body", {}, docs.length ? h("div.sheets", {}, docs.map(card)) : h("p.empty", {}, t.desk.docs_empty)));
}
