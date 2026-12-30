// Writing a document: headings, lists, tables, quotations, and footnotes that cite the library.
import * as pm from "./prosemirror.js";
import { h, button, call, t, ui, icon, dressText, number, report, toast, countWords } from "./lib.js";
import { save as saveFile } from "./bridge.js";
import { STYLES, styleOf } from "./cite.js";
import { hub } from "./hub.js";
import { pointer, titled } from "./docs.js";
import { COLORS } from "./notes.js";

const ALIGN = ["start", "center", "end", "justify"];
const lined = { align: { default: null }, dir: { default: null } };
const lineOf = (dom) => ({ align: ALIGN.includes(dom.style.textAlign) && dom.style.textAlign !== "start" ? dom.style.textAlign : null, dir: dom.getAttribute("dir") === "rtl" ? "rtl" : dom.getAttribute("dir") === "ltr" ? "ltr" : null });
const lineTo = ({ align, dir }) => ({ dir: dir ?? "auto", ...(align ? { style: `text-align:${align}` } : {}) });
const sound = (href) => /^(https?:|mailto:)/i.test(href ?? "");

const schema = new pm.Schema({
  nodes: {
    doc: { content: "block+" },
    paragraph: { content: "inline*", group: "block", attrs: lined, parseDOM: [{ tag: "p", getAttrs: lineOf }], toDOM: (n) => ["p", lineTo(n.attrs), 0] },
    heading: { content: "inline*", group: "block", defining: true, attrs: { level: { default: 1 }, ...lined },
      parseDOM: [1, 2, 3, 4, 5, 6].map((n) => ({ tag: `h${n}`, getAttrs: (dom) => ({ level: Math.min(n, 3), ...lineOf(dom) }) })), toDOM: (n) => [`h${n.attrs.level + 1}`, lineTo(n.attrs), 0] },
    blockquote: { content: "block+", group: "block", defining: true, parseDOM: [{ tag: "blockquote" }], toDOM: () => ["blockquote", 0] },
    horizontal_rule: { group: "block", parseDOM: [{ tag: "hr" }], toDOM: () => ["hr"] },
    ordered_list: { content: "list_item+", group: "block", attrs: { order: { default: 1 } }, parseDOM: [{ tag: "ol", getAttrs: (dom) => ({ order: dom.start || 1 }) }], toDOM: (n) => ["ol", n.attrs.order === 1 ? {} : { start: n.attrs.order }, 0] },
    bullet_list: { content: "list_item+", group: "block", parseDOM: [{ tag: "ul" }], toDOM: () => ["ul", 0] },
    list_item: { content: "paragraph block*", defining: true, parseDOM: [{ tag: "li" }], toDOM: () => ["li", 0] },
    ...pm.tableNodes({ tableGroup: "block", cellContent: "paragraph+", cellAttributes: {} }),
    text: { group: "inline" },
    hard_break: { inline: true, group: "inline", selectable: false, parseDOM: [{ tag: "br" }], toDOM: () => ["br"] },
    footnote: { inline: true, group: "inline", atom: true, attrs: { cite: { default: null }, text: { default: "" } },
      parseDOM: [{ tag: "sup[data-note]", getAttrs: (dom) => { try { return JSON.parse(dom.dataset.note); } catch { return false; } } }], toDOM: (n) => ["sup", { "data-note": JSON.stringify(n.attrs) }, "*"] },
  },
  marks: {
    link: { attrs: { href: {} }, inclusive: false, parseDOM: [{ tag: "a[href]", getAttrs: (dom) => (sound(dom.getAttribute("href")) ? { href: dom.getAttribute("href") } : false) }], toDOM: (m) => ["a", { href: m.attrs.href, title: m.attrs.href }, 0] },
    strong: { parseDOM: [{ tag: "strong" }, { tag: "b", getAttrs: (dom) => dom.style.fontWeight !== "normal" && null }, { style: "font-weight", getAttrs: (v) => /^(bold(er)?|[6-9]\d{2})$/.test(v) && null }], toDOM: () => ["strong", 0] },
    em: { parseDOM: [{ tag: "i" }, { tag: "em" }, { style: "font-style=italic" }], toDOM: () => ["em", 0] },
    underline: { parseDOM: [{ tag: "u" }, { style: "text-decoration=underline" }], toDOM: () => ["u", 0] },
    strike: { parseDOM: [{ tag: "s" }, { tag: "del" }, { style: "text-decoration=line-through" }], toDOM: () => ["s", 0] },
    mark: { attrs: { color: { default: 0 } }, parseDOM: [{ tag: "mark", getAttrs: (dom) => ({ color: Number(dom.dataset.color) || 0 }) }], toDOM: (m) => ["mark", { class: "noted", "data-color": m.attrs.color }, 0] },
    sup: { excludes: "sub", parseDOM: [{ tag: "sup" }], toDOM: () => ["sup", 0] },
    sub: { excludes: "sup", parseDOM: [{ tag: "sub" }], toDOM: () => ["sub", 0] },
  },
});
const { nodes: N, marks: M } = schema;

const typed = pm.inputRules({ rules: [
  pm.ellipsis, pm.wrappingInputRule(/^\s*>\s$/, N.blockquote), pm.wrappingInputRule(/^\s*([-*•])\s$/, N.bullet_list),
  pm.wrappingInputRule(/^(\d+)\.\s$/, N.ordered_list, (m) => ({ order: Number(m[1]) }), (m, node) => node.childCount + node.attrs.order === Number(m[1])),
  pm.textblockTypeInputRule(/^(#{1,3})\s$/, N.heading, (m) => ({ level: m[1].length })),
  new pm.InputRule(/^---$/, (state, m, from, to) => state.tr.replaceWith(from - 1, to, N.horizontal_rule.create())),
] });

/** Where a word stands in the document, whatever marks run through it. */
function places(doc, words) {
  const wanted = words.toLocaleLowerCase(ui);
  const found = [];
  if (wanted) doc.descendants((node, at) => {
    if (!node.isTextblock) return true;
    const text = node.textBetween(0, node.content.size, undefined, "\ufffc").toLocaleLowerCase(ui);
    for (let i = text.indexOf(wanted); i >= 0; i = text.indexOf(wanted, i + wanted.length)) found.push({ from: at + 1 + i, to: at + 1 + i + wanted.length });
    return false;
  });
  return found;
}
const seeking = new pm.PluginKey("find");
const seeker = () => new pm.Plugin({ key: seeking,
  state: { init: () => ({ words: "", now: 0, all: [] }), apply: (tr, value) => { const set = { ...value, ...tr.getMeta(seeking) }; return tr.docChanged || tr.getMeta(seeking) ? { ...set, all: places(tr.doc, set.words) } : value; } },
  props: { decorations(state) { const { all, now } = seeking.getState(state); return pm.DecorationSet.create(state.doc, all.map((p, i) => pm.Decoration.inline(p.from, p.to, { class: i === now ? "hit now" : "hit" }))); } } });

/** Something that the writer has to know, until it is closed. */
function telling(words) {
  const dialog = document.getElementById("dialog");
  dialog.replaceChildren(h("form", { method: "dialog" }, h("p", { dir: "auto" }, words), h("div.actions", {}, h("button.main", {}, t.close))));
  dialog.showModal();
}

/** Asks for one line of text. */
function asking(title, value, label) {
  const dialog = document.getElementById("dialog");
  return new Promise((done) => {
    let said = null;
    const field = h("input", { type: "text", value, dir: "ltr", autocomplete: "off", spellcheck: "false" });
    dialog.replaceChildren(h("form", { onsubmit: (e) => { e.preventDefault(); said = field.value.trim(); dialog.close(); } }, h("label.field", {}, h("span", {}, title), field),
      h("div.actions", {}, h("button.main", { type: "submit" }, label), h("button.plain", { type: "button", onclick: () => dialog.close() }, t.cancel))));
    dialog.addEventListener("close", () => done(said), { once: true });
    dialog.showModal();
    field.select();
  });
}

const digits = (value) => value.replace(/[\u0660-\u0669\u06f0-\u06f9]/g, (d) => d.charCodeAt(0) & 15).replace(/\D/g, "").slice(0, 5);

/** Asks for a place in the library: a work, its edition, volume and page. */
export function citingFrom(given = null) {
  const dialog = document.getElementById("dialog");
  return new Promise((done) => {
    let said = null;
    let turn = 0;
    const list = h("div.choice.works");
    const field = h("input", { type: "search", placeholder: t.ph, "aria-label": t.search, dir: "auto", autocomplete: "off", spellcheck: "false", oninput: () => { clearTimeout(turn); turn = setTimeout(find, 180); } });
    async function find() {
      const { rows } = await call("works", { query: { text: field.value }, from: 0, count: 30, ui });
      list.replaceChildren(...rows.map((w) => h("button.way", { type: "button", onclick: () => place(w.id).catch(report) }, h("span", { dir: "auto" }, h("b", {}, w.title), h("small", {}, [w.author, w.id].filter(Boolean).join(t.comma))))));
    }
    async function place(id, cite = null) {
      const work = await call("work", { id, ui });
      const all = [...work.editions_list].sort((a, b) => a.index - b.index);
      let edition = all.find((e) => cite && (cite.edition ? e.id === cite.edition : e.index === cite.index)) ?? all[0];
      const number = (label, value) => h("label.field", {}, h("span", {}, label), h("input", { type: "text", inputmode: "numeric", dir: "ltr", value: value ?? "", oninput: (e) => { e.target.value = digits(e.target.value); } }));
      const volume = number(t.cite.vol, cite?.spot?.volume);
      const page = number(t.page, cite?.spot?.page);
      const read = (box) => Number(box.lastChild.value) || null;
      dialog.replaceChildren(h("form.wide", { onsubmit: (e) => {
        e.preventDefault();
        const label = read(page) ? null : cite?.spot?.label;
        said = pointer(work, edition, { volume: read(volume), page: read(page), label });
        dialog.close();
      } }, h("h2", {}, t.cite.cite), h("p", { dir: "auto" }, [work.title, work.author].filter(Boolean).join(t.comma)),
        h("label.field", {}, h("span", {}, t.editions), h("select", { onchange: (e) => { edition = all[Number(e.target.value)]; } }, all.map((e, i) => h("option", { value: i, selected: e === edition }, [e.id ?? e.language, e.note?.replace(/https?:\/\/\S+\s*\|?\s*/g, "")].filter(Boolean).join(" "))))),
        h("div.spot", {}, volume, page),
        h("div.actions", {}, h("button.main", { type: "submit" }, t.pen.insert), h("button.plain", { type: "button", onclick: () => dialog.close() }, t.cancel))));
      volume.lastChild.focus();
    }
    dialog.addEventListener("close", () => done(said), { once: true });
    if (given) place(given.id, given).catch(report);
    else {
      dialog.replaceChildren(h("form.wide", { onsubmit: (e) => { e.preventDefault(); list.querySelector("button")?.click(); } }, h("h2", {}, t.pen.pick), field, list, h("div.actions", {}, h("button.plain", { type: "button", onclick: () => dialog.close() }, t.cancel))));
      find();
    }
    dialog.showModal();
    if (!given) field.focus();
  });
}

export async function editor(section, { id, state, save, leave, told, switcher }) {
  const doc = await call("doc", { id });
  const p = t.pen;
  let view;
  let changed = false;
  let closed = false;
  let writing;
  let lines = [];
  let entries = [];
  let inline = false;
  let asked = "";
  const noteViews = new Set();
  const styleNow = () => doc.style ?? (["bibtex", "ris"].includes(styleOf(state)) ? "chicago" : styleOf(state));

  // ---- Keeping ----

  function touch() {
    changed = true;
    clearTimeout(writing);
    writing = setTimeout(keep, 700);
    told();
  }
  async function keep() {
    clearTimeout(writing);
    if (!changed) return;
    changed = false;
    try {
      doc.tree = view.state.doc.toJSON();
      Object.assign(doc, await call("doc_save", { doc }));
    } catch (error) {
      changed = true;
      report(error);
    }
    told();
  }
  const leaving = () => { if (document.visibilityState === "hidden") keep(); };
  document.addEventListener("visibilitychange", leaving);

  // ---- Footnotes ----

  /** A footnote in the text: its number, or the citation itself in a style that puts it there. */
  class NoteView {
    constructor(node, _view, at) {
      this.node = node;
      this.at = at;
      this.dom = h("sup.note-mark", { contenteditable: "false" });
      this.dom.addEventListener("click", () => {
        const row = under.querySelector(`[data-note="${this.number}"]`);
        row?.scrollIntoView({ block: "center" });
        row?.querySelector("textarea")?.focus();
      });
      noteViews.add(this);
    }
    update(node) { if (node.type !== N.footnote) return false; this.node = node; return true; }
    destroy() { noteViews.delete(this); }
    ignoreMutation() { return true; }
  }
  const footnotes = () => { const all = []; view.state.doc.descendants((node, at) => { if (node.type === N.footnote) all.push({ node, at }); }); return all; };
  const isInline = (node, line) => inline && node.attrs.cite && line && !node.attrs.text.trim();

  function mark() {
    const all = footnotes();
    let n = 0;
    const numbers = new Map(all.map(({ node, at }, i) => [at, isInline(node, lines[i]) ? { i, said: lines[i] } : { i, n: ++n }]));
    for (const v of noteViews) {
      const it = numbers.get(v.at());
      if (!it) continue;
      v.number = it.i;
      const text = it.n ? String(it.n) : ` ${it.said.before}${it.said.title}${it.said.after}`;
      if (v.dom.textContent !== text) v.dom.textContent = text;
      v.dom.classList.toggle("said", !it.n);
    }
    return all.map((x, i) => ({ ...x, ...numbers.get(x.at), line: lines[i] }));
  }

  let citing = 0;
  async function cite() {
    const all = footnotes();
    const cites = all.map(({ node }) => node.attrs.cite);
    const key = JSON.stringify([cites, styleNow()]);
    if (key === asked) return draw();
    asked = key;
    const now = ++citing;
    const some = cites.filter(Boolean);
    const got = some.length ? await call("doc_cites", { cites: some, style: styleNow(), ui }).catch(() => null) : { inline: false, notes: [], entries: [] };
    if (now !== citing || closed || !got) return;
    let i = 0;
    lines = cites.map((c) => (c ? got.notes[i++] : null));
    entries = got.entries;
    inline = got.inline;
    draw(true);
  }

  const under = h("div.under");
  let drawn = "";
  function draw(anew = false) {
    const all = mark();
    const key = JSON.stringify(all.map((x) => [x.n, x.node.attrs.cite, x.line]));
    // While the writer types in a footnote its field stays as it is.
    if (!anew && key === drawn) return;
    drawn = key;
    const change = (i, attrs) => { const it = footnotes()[i]; if (it) view.dispatch(view.state.tr.setNodeMarkup(it.at, null, { ...it.node.attrs, ...attrs })); };
    const grow = (field) => { field.style.height = "auto"; field.style.height = `${field.scrollHeight}px`; };
    const row = (x) => {
      const words = h("textarea", { rows: 1, dir: "auto", placeholder: p.note_ph, "aria-label": p.note_ph, value: x.node.attrs.text, oninput: (e) => { grow(e.target); change(x.i, { text: e.target.value }); } });
      setTimeout(() => grow(words));
      return h("li", { "data-note": x.i }, h("span.n", {}, x.n ? String(x.n) : "–"),
        h("div", {}, x.line ? h("p", { dir: "auto" }, x.line.before, h("i", {}, x.line.title), x.line.after) : null, words),
        x.node.attrs.cite ? button("text", p.place, async () => { const cite = await citingFrom(x.node.attrs.cite); if (cite) change(x.i, { cite }); }) : null,
        x.node.attrs.cite ? button("open", t.read, () => { const c = x.node.attrs.cite; goTo(c).catch(report); }) : null,
        button("bin", t.notes.del, () => { const it = footnotes()[x.i]; if (it) view.dispatch(view.state.tr.delete(it.at, it.at + 1)); }));
    };
    const focused = document.activeElement?.closest?.("[data-note]")?.dataset.note;
    const styles = h("select", { "aria-label": p.style, onchange: (e) => { doc.style = e.target.value; touch(); cite(); } }, Object.entries(STYLES).slice(0, 4).map(([key, name]) => h("option", { value: key, selected: key === styleNow() }, name)));
    under.replaceChildren(...(all.length ? [
      h("header.line", {}, h("h2", {}, p.notes), h("label.choose", {}, h("span", {}, p.style), styles)),
      h("ol.feet", {}, all.map(row)),
      entries.length ? h("section.entries", {}, h("header.line", {}, h("h2", {}, t.notes.sources), h("label.tick", {}, h("input", { type: "checkbox", checked: doc.bibliography, onchange: (e) => { doc.bibliography = e.target.checked; touch(); draw(true); } }), h("span", {}, p.bib))),
        doc.bibliography ? entries.map((l) => h("p", { dir: "auto" }, l.before, h("i", {}, l.title), l.after)) : null) : null].filter(Boolean) : []));
    if (focused !== undefined) under.querySelector(`[data-note="${focused}"] textarea`)?.focus();
  }

  /** Opens the text that a footnote cites, at its page. */
  async function goTo(cite) {
    const work = await call("work", { id: cite.id, ui });
    const e = work.editions_list.find((x) => (cite.edition ? x.id === cite.edition : x.index === cite.index)) ?? work.editions_list[0];
    hub.open(`#/r/${work.id}/${e.index}`, { beside: true, spot: cite.spot });
  }

  // ---- What the buttons do ----

  const run = (command) => { command(view.state, view.dispatch, view); view.focus(); };
  const on = (mark) => { const { from, $from, to, empty } = view.state.selection; return empty ? !!mark.isInSet(view.state.storedMarks || $from.marks()) : view.state.doc.rangeHasMark(from, to, mark); };
  const lineNow = () => view.state.selection.$from.parent;
  const inside = (type) => { const { $from } = view.state.selection; for (let d = $from.depth; d > 0; d--) if ($from.node(d).type === type) return $from.node(d); return null; };
  const setLine = (attrs) => (state, dispatch) => {
    const tr = state.tr;
    state.doc.nodesBetween(state.selection.from, state.selection.to, (node, at) => { if (node.type === N.paragraph || node.type === N.heading) tr.setNodeMarkup(at, null, { ...node.attrs, ...attrs }); });
    dispatch(tr);
    return true;
  };
  const listing = (type, other) => (state, dispatch) => {
    if (inside(type)) return pm.liftListItem(N.list_item)(state, dispatch);
    const list = inside(other);
    if (list) {
      const { $from } = state.selection;
      for (let d = $from.depth; d > 0; d--) if ($from.node(d) === list) { dispatch(state.tr.setNodeMarkup($from.before(d), type)); return true; }
    }
    return pm.wrapInList(type)(state, dispatch);
  };
  const quoting = (state, dispatch) => (inside(N.blockquote) ? pm.lift(state, dispatch) : pm.wrapIn(N.blockquote)(state, dispatch));
  const put = (node) => { const { state: s } = view; view.dispatch(s.tr.replaceSelectionWith(node, false).scrollIntoView()); };
  const table = () => {
    const cell = (type) => type.createAndFill();
    const row = (type) => N.table_row.create(null, [cell(type), cell(type), cell(type)]);
    put(N.table.create(null, [row(N.table_header), row(N.table_cell), row(N.table_cell)]));
    view.focus();
  };
  async function linking() {
    const { from, to, empty } = view.state.selection;
    const old = M.link.isInSet(view.state.selection.$from.marks())?.attrs.href ?? "";
    const said = await asking(p.link, old || "https://", t.pen.insert);
    if (said === null) return view.focus();
    const tr = view.state.tr;
    const href = said && !/^[a-z]+:/i.test(said) ? `https://${said}` : said;
    if (empty && sound(href) && href !== "https://") tr.insert(from, schema.text(href, [M.link.create({ href })]));
    else { tr.removeMark(from, to, M.link); if (sound(href) && href !== "https://") tr.addMark(from, to, M.link.create({ href })); }
    view.dispatch(tr);
    view.focus();
  }
  /** A footnote stands after the words that are selected. */
  const footnote = (cite) => { const { to } = view.state.selection; view.dispatch(view.state.tr.insert(to, N.footnote.create({ cite })).scrollIntoView()); };
  function note() {
    footnote(null);
    const at = view.state.selection.to;
    setTimeout(() => { cite().then(() => { const i = Math.max(footnotes().findLastIndex((x) => x.at <= at), 0); under.querySelector(`[data-note="${i}"] textarea`)?.focus(); }); });
  }
  async function source() { const cite = await citingFrom(); if (cite) footnote(cite); view.focus(); }

  function exporting() {
    const dialog = document.getElementById("dialog");
    let paper = ["docx", "pdf", "html", "md"].includes(state.desk.paper) ? state.desk.paper : "docx";
    const KINDS = { docx: "Word", pdf: "PDF", html: "HTML", md: "Markdown" };
    const go = h("button.main", { type: "submit" }, t.export);
    dialog.replaceChildren(h("form", { onsubmit: async (event) => {
      event.preventDefault();
      go.disabled = true;
      state.desk.paper = paper;
      save();
      try {
        await keep();
        const done = await saveFile({ document: { id, paper, style: styleNow(), ui, list: t.notes.sources } }, () => {});
        dialog.close();
        if (done) toast(t.saved);
        const lacking = done && paper === "pdf" ? await call("doc_lacking", { document: { id, paper, style: styleNow(), ui, list: t.notes.sources } }) : "";
        if (lacking) telling(p.lacking.replace("{x}", [...lacking].slice(0, 12).join(" ")));
      } catch (error) {
        report(error);
      }
      go.disabled = false;
    } }, h("h2", {}, t.export), h("p", { dir: "auto" }, titled(doc)),
      h("div.formats", { dir: "ltr" }, Object.entries(KINDS).map(([key, name]) => h("label", {}, h("input", { type: "radio", name: "format", value: key, checked: key === paper, onchange: () => { paper = key; } }), h("span", {}, name)))),
      h("div.actions", {}, go, h("button.plain", { type: "button", onclick: () => dialog.close() }, t.cancel))));
    dialog.showModal();
  }

  // ---- The page ----

  const act = (name, label, onclick, kind = "") => h(`button.icon${kind}`, { type: "button", title: label, "aria-label": label, onclick }, icon(name));
  // Buttons of the toolbar leave the selection in the text.
  const tool = (name, label, command, active, face) => { const b = h(`button.tool${name ? `.t-${name}` : ""}`, { type: "button", title: label, "aria-label": label, onpointerdown: (e) => e.preventDefault(), onclick: () => run(command) }, face ?? icon(name)); b.active = active; return b; };
  const letter = (word, kind) => h(`span.letter.${kind}`, { "aria-hidden": "true" }, word);
  const align = (key, name) => tool(name, p[key], setLine({ align: key === "start" ? null : key }), () => (lineNow().attrs.align ?? "start") === key);
  const kinds = h("select.kind", { "aria-label": p.normal, onchange: (e) => {
    const level = Number(e.target.value);
    run(pm.setBlockType(level ? N.heading : N.paragraph, { ...lineNow().attrs, level: level || undefined }));
  } }, [[0, p.normal], ...[1, 2, 3].map((n) => [n, p.heading.replace("{n}", number(n))])].map(([value, name]) => h("option", { value }, name)));
  const colors = h("span.inks", {}, COLORS.map((name, i) => { const b = tool(null, `${p.mark}: ${t.notes[name]}`, pm.toggleMark(M.mark, { color: i }), () => on(M.mark.create({ color: i })), h("i", { "data-color": i })); return b; }));
  const inTable = h("span.set-of", { hidden: true }, [["row_add", pm.addRowAfter], ["row_del", pm.deleteRow], ["col_add", pm.addColumnAfter], ["col_del", pm.deleteColumn], ["table_del", pm.deleteTable]].map(([key, command]) => h("button.plain.small", { type: "button", onpointerdown: (e) => e.preventDefault(), onclick: () => run(command) }, p[key])));
  const gap = () => h("i.gap", { "aria-hidden": "true" });
  const tools = h("div.tools-bar", { role: "toolbar", "aria-label": p.tools },
    tool("undo", p.undo, pm.undo), tool("redo", p.redo, pm.redo), gap(), kinds, gap(),
    tool(null, p.bold, pm.toggleMark(M.strong), () => on(M.strong), letter("B", "b")), tool(null, p.italic, pm.toggleMark(M.em), () => on(M.em), letter("I", "i")),
    tool(null, p.under, pm.toggleMark(M.underline), () => on(M.underline), letter("U", "u")), tool(null, p.strike, pm.toggleMark(M.strike), () => on(M.strike), letter("S", "s")),
    tool(null, p.sup, pm.toggleMark(M.sup), () => on(M.sup), letter("x²", "x")), tool(null, p.sub, pm.toggleMark(M.sub), () => on(M.sub), letter("x₂", "x")), colors, gap(),
    align("start", "al_start"), align("center", "al_center"), align("end", "al_end"), align("justify", "al_justify"),
    tool("rtl", p.rtl, (s, d) => setLine({ dir: lineNow().attrs.dir === "rtl" ? "ltr" : "rtl" })(s, d), () => lineNow().attrs.dir === "rtl"), gap(),
    tool("bullets", p.bullets, listing(N.bullet_list, N.ordered_list), () => !!inside(N.bullet_list)), tool("numbers", p.numbers, listing(N.ordered_list, N.bullet_list), () => !!inside(N.ordered_list)),
    tool("cite", p.quote, quoting, () => !!inside(N.blockquote)), tool("table", p.table, table), tool("line", p.line, (s, d) => { d(s.tr.replaceSelectionWith(N.horizontal_rule.create())); }), tool("link", p.link, () => { linking(); }, () => on(M.link)), gap(),
    h("button.plain.small", { type: "button", onpointerdown: (e) => e.preventDefault(), onclick: () => note() }, letter("1", "x"), h("span", {}, p.note)),
    h("button.plain.small", { type: "button", onpointerdown: (e) => e.preventDefault(), onclick: () => source() }, icon("library"), h("span", {}, p.source)), inTable);

  const find = h("input", { type: "search", placeholder: t.find, "aria-label": t.find, dir: "auto", oninput: () => { seek({ words: find.value, now: 0 }); jump(0); } });
  const other = h("input", { type: "text", placeholder: p.replace_with, "aria-label": p.replace_with, dir: "auto" });
  const hits = h("span.hits");
  const finder = h("form.finder", { hidden: true, onsubmit: (e) => { e.preventDefault(); jump(1); } }, find, hits, button("before", t.prev, () => jump(-1)), button("after", t.next, () => jump(1)), other,
    h("button.plain.small", { type: "button", onclick: () => swap(false) }, p.replace), h("button.plain.small", { type: "button", onclick: () => swap(true) }, p.replace_all), button("close", t.close, () => finding(false)));
  const seek = (meta) => view.dispatch(view.state.tr.setMeta(seeking, meta));
  function jump(by) {
    const { all, now } = seeking.getState(view.state);
    hits.textContent = find.value ? (all.length ? "" : "0") : "";
    if (!all.length) return;
    const next = (now + by + all.length) % all.length;
    hits.textContent = `${number(next + 1)} / ${number(all.length)}`;
    seek({ now: next });
    const at = view.coordsAtPos(all[next].from);
    const box = scroller.getBoundingClientRect();
    if (at.top < box.top + 40 || at.bottom > box.bottom - 40) scroller.scrollTop += at.top - box.top - box.height / 3;
  }
  function swap(every) {
    const { all, now } = seeking.getState(view.state);
    const tr = view.state.tr;
    for (const { from, to } of (every ? [...all].reverse() : all.slice(now, now + 1))) if (other.value) tr.insertText(other.value, from, to); else tr.delete(from, to);
    view.dispatch(tr);
    jump(0);
  }
  function finding(open) {
    finder.hidden = !open;
    if (open) { const { from, to } = view.state.selection; if (to > from && to - from < 80) find.value = view.state.doc.textBetween(from, to, " "); find.select(); seek({ words: find.value, now: 0 }); jump(0); }
    else { seek({ words: "" }); view.focus(); }
  }

  const list = h("div.places");
  const panel = h("aside.panel", { hidden: true }, h("header", {}, h("h2", {}, t.contents), button("close", t.close, () => side(false))), list);
  const slim = () => section.classList.contains("narrow");
  function side(open) { panel.hidden = !open; if (!slim()) { state.desk.side = open; save(); } outline(); }
  const headings = () => { const all = []; view.state.doc.descendants((node, at) => { if (node.type === N.heading) all.push({ at, level: node.attrs.level, text: node.textContent }); return !node.isTextblock; }); return all; };
  function to(at) {
    view.dispatch(view.state.tr.setSelection(pm.TextSelection.near(view.state.doc.resolve(at + 1))));
    scroller.scrollTop += view.coordsAtPos(at + 1).top - scroller.getBoundingClientRect().top - 24;
    if (!slim()) view.focus();
  }
  function outline() {
    if (panel.hidden) return;
    const all = headings();
    list.replaceChildren(...(all.length ? all.map((c) => h("button", { type: "button", dir: "auto", style: { "--deep": c.level - 1 }, onclick: () => { to(c.at); if (slim()) side(false); } }, c.text || "…")) : [h("p.empty", {}, p.no_heads)]));
  }

  const name = h("textarea.title", { rows: 1, value: doc.title, placeholder: p.title_ph, "aria-label": p.title_ph, dir: "auto", oninput: () => { stretch(); doc.title = name.value.replace(/\s*\n\s*/g, " "); titleNow(); hub.renamed(`d/${id}`, titled(doc)); touch(); }, onkeydown: (e) => { if (e.key === "Enter") { e.preventDefault(); view.focus(); } } });
  const stretch = () => { name.style.height = "auto"; name.style.height = `${name.scrollHeight}px`; };
  const shownTitle = h("strong", { dir: "auto" });
  const titleNow = () => { shownTitle.textContent = titled(doc); };
  titleNow();
  const mount = h("div.writing");
  const sheet = h("article.paper.sheet", {}, name, mount, under);
  const scroller = h("div.scroll", { onclick: (e) => { if (e.target === scroller || e.target === sheet) { view.dispatch(view.state.tr.setSelection(pm.TextSelection.atEnd(view.state.doc))); view.focus(); } } }, sheet);
  const bar = h("header.bar", {}, act("back", t.back, leave, ".small-only"), act("contents", t.contents, () => side(panel.hidden)), h("div.name", {}, shownTitle),
    button("search", t.find, () => finding(finder.hidden)),
    doc.origin ? act("compare", t.desk.changes, changes) : null, button("out", t.export, exporting), switcher);
  async function changes() { await keep(); hub.open(`#/c/origin/${encodeURIComponent(`doc:${id}`)}`, {}); }

  section.classList.add("document");
  section.replaceChildren(h("div.desk", {}, panel, h("div.page", {}, bar, tools, finder, scroller)));
  dressText(section, state);

  const list_keys = { Enter: pm.splitListItem(N.list_item), Tab: pm.chainCommands(pm.goToNextCell(1), pm.sinkListItem(N.list_item), () => true), "Shift-Tab": pm.chainCommands(pm.goToNextCell(-1), pm.liftListItem(N.list_item), () => true) };
  const act_on = (fn) => () => { fn(); return true; };
  const broken = pm.chainCommands(pm.exitCode, (s, d) => { d(s.tr.replaceSelectionWith(N.hard_break.create()).scrollIntoView()); return true; });
  view = new pm.EditorView(mount, {
    state: pm.EditorState.create({ doc: read(doc.tree), plugins: [
      typed,
      pm.keymap({ "Mod-z": pm.undo, "Shift-Mod-z": pm.redo, "Mod-y": pm.redo, "Mod-b": pm.toggleMark(M.strong), "Mod-i": pm.toggleMark(M.em), "Mod-u": pm.toggleMark(M.underline),
        "Mod-Alt-0": pm.setBlockType(N.paragraph), "Mod-Alt-1": pm.setBlockType(N.heading, { level: 1 }), "Mod-Alt-2": pm.setBlockType(N.heading, { level: 2 }), "Mod-Alt-3": pm.setBlockType(N.heading, { level: 3 }),
        "Mod-Alt-f": act_on(note), "Mod-Alt-c": act_on(source), "Shift-Enter": broken, "Mod-Enter": broken, ...list_keys }),
      pm.keymap(pm.baseKeymap), pm.dropCursor({ width: 2, color: "currentColor" }), pm.gapCursor(), pm.history(), pm.tableEditing(), seeker(),
    ] }),
    nodeViews: { footnote: (node, v, at) => new NoteView(node, v, at) },
    attributes: { spellcheck: "true", "aria-label": p.write_ph, role: "textbox", "aria-multiline": "true" },
    dispatchTransaction(tr) {
      view.updateState(view.state.apply(tr));
      if (tr.docChanged) { touch(); cite(); outline(); }
      update();
    },
    handleDOMEvents: { focus: () => { hub.wrote?.(id); return false; } },
  });
  function read(tree) {
    try {
      const node = schema.nodeFromJSON(tree);
      node.check();
      return node;
    } catch {
      return schema.nodeFromJSON({ type: "doc", content: [{ type: "paragraph" }] });
    }
  }
  function update() {
    if (!view) return;
    for (const b of tools.querySelectorAll(".tool")) if (b.active) b.setAttribute("aria-pressed", String(!!b.active()));
    const line = lineNow();
    kinds.value = String(line.type === N.heading ? line.attrs.level : 0);
    inTable.hidden = !pm.isInTable(view.state);
    const d = view.state.doc;
    mount.dataset.empty = d.childCount === 1 && d.firstChild.type === N.paragraph && !d.firstChild.content.size ? p.write_ph : "";
  }
  const sized = new ResizeObserver(([box]) => {
    if (!box.contentRect.width) return;
    const was = slim();
    section.classList.toggle("narrow", (box.contentRect.width < 620 || innerWidth < 761));
    if (slim() !== was || panel.first === undefined) { panel.first = false; panel.hidden = slim() || !state.desk.side || !headings().length; outline(); }
    stretch();
  });
  sized.observe(section);
  update();
  await cite();
  setTimeout(() => { if (!doc.title && !slim()) name.focus({ preventScroll: true }); else if (!slim()) view.focus(); });
  hub.wrote?.(id);

  return {
    name: () => titled(doc),
    contents: headings,
    show: to,
    insert(node) {
      const { state: s } = view;
      const { $to } = s.selection;
      // After the block where the cursor is; an empty paragraph gives way to it.
      const at = $to.depth ? $to.after(1) : s.selection.to;
      const block = $to.depth ? $to.node(1) : null;
      const quote = schema.nodeFromJSON(node);
      const tr = s.tr;
      if (block?.type === N.paragraph && !block.content.size) tr.replaceWith($to.before(1), at, quote);
      else tr.insert(at, quote);
      const end = tr.mapping.map(at);
      if (!tr.doc.nodeAt(end)) tr.insert(end, N.paragraph.create());
      tr.setSelection(pm.TextSelection.near(tr.doc.resolve(Math.min(end + 1, tr.doc.content.size)))).scrollIntoView();
      view.dispatch(tr);
    },
    actions: { find: () => finding(true), side: () => side(panel.hidden), export: exporting, note, source, changes: doc.origin ? changes : null, keep },
    status: async () => {
      const text = view.state.doc.textBetween(0, view.state.doc.content.size, " ", " ");
      return { id: null, parts: [t.desk.words.replace("{n}", number(countWords(text))), changed ? "…" : t.saved] };
    },
    shown() { stretch(); },
    redress() { dressText(section, state); asked = ""; cite(); },
    key(event) {
      const mod = event.ctrlKey || event.metaKey;
      if (mod && !event.altKey && event.key === "f") { event.preventDefault(); finding(true); }
      else if (mod && event.key === "s") { event.preventDefault(); keep().then(() => toast(t.saved)); }
      else if (event.key === "Escape") { if (!finder.hidden) finding(false); else if (slim() && !panel.hidden) side(false); }
    },
    async close() {
      closed = true;
      sized.disconnect();
      document.removeEventListener("visibilitychange", leaving);
      await keep();
      view.destroy();
    },
  };
}
