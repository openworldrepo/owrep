// Two texts side by side with what is different between them marked.
import { h, button, call, t, ui, icon, editionName, inLanguage, languageName, number, plainNote, report, standsAlone, toast } from "./lib.js";
import { hub } from "./hub.js";
import { titled } from "./docs.js";

const CHUNK = 40;

/** Asks for the edition to set beside this one. */
export function choosing(work, edition) {
  const dialog = document.getElementById("dialog");
  const all = [...work.editions_list].sort((a, b) => a.index - b.index);
  const own = all.find((e) => e.index === edition);
  const others = all.filter((e) => e.index !== edition && e.readable).sort((a, b) => (b.language === own.language) - (a.language === own.language) || a.index - b.index);
  const go = (e, address) => { dialog.close(); hub.open(address, { beside: address.startsWith("#/r") }); };
  const name = (e) => h("span", { dir: "auto" }, h("b", { dir: "ltr" }, e.id ?? editionName(e, all)), h("small", {}, [languageName(e.language), e.note && plainNote(e.note)].filter(Boolean).join(t.comma)));
  dialog.replaceChildren(h("form.wide", { method: "dialog" }, h("h2", {}, t.desk.compare_with),
    others.length ? h("div.choice", {}, others.map((e) => h("div.way", {}, name(e),
      // Words can only be compared within a language. Other editions stand beside it to be read.
      e.language === own.language ? h("button.plain", { type: "button", onclick: () => go(e, `#/c/${encodeURIComponent(`${work.id}~${edition}`)}/${encodeURIComponent(`${work.id}~${e.index}`)}`) }, icon("compare"), h("span", {}, t.desk.compare)) : null,
      hub.roomy() ? h("button.plain", { type: "button", onclick: () => go(e, `#/r/${work.id}/${e.index}`) }, icon("split"), h("span", {}, t.desk.beside)) : null))) : h("p", {}, t.desk.no_other),
    h("div.actions", {}, h("button.plain", {}, t.cancel))));
  dialog.showModal();
}

export async function comparison(section, { a, b, leave, told, switcher }) {
  const sides = {};
  let closed = false;
  let total = 0;
  let first = 0;
  let last = 0;
  let busy = false;
  let now = -1;
  let shared = 0;
  const own = b.startsWith("doc:");
  const args = { a: a.replace("~", "/"), b: own ? b : b.replace("~", "/") };
  const rows = h("div.twins");
  const scroller = h("div.scroll", { tabindex: "0", onscroll: () => requestAnimationFrame(near) }, rows);
  const said = h("span.hits");
  const heads = h("div.twins-head");
  const act = (name, label, onclick, kind = "") => h(`button.icon${kind}`, { type: "button", title: label, "aria-label": label, onclick }, icon(name));
  section.replaceChildren(h("div.page", {},
    h("header.bar", {}, act("back", t.back, leave, ".small-only"), h("div.name", {}, h("strong", {}, own ? t.desk.changes : t.desk.compare), h("small", {}, said)),
      button("before", t.prev, () => next(-1)), button("after", t.next, () => next(1)), switcher), heads, scroller));
  section.dataset.busy = "";
  const loading = h("div.loading", {}, h("p", {}, t.loading), h("progress"));
  scroller.prepend(loading);

  /** A stretch that differs, under the color of its side. */
  const marked = (parts, side) => parts.flatMap((p) => {
    const words = p[side];
    if (!words && !(side === "b" && p.more)) return [];
    const gap = standsAlone(words) ? "" : " ";
    if (p.same) return [words, gap];
    return [h(side === "a" ? "del" : "ins", {}, words, side === "b" && p.more ? ` ${t.desk.more_words.replace("{n}", number(p.more))}` : ""), gap];
  });
  const row = (r) => h("div.twin", { "data-at": r.at, "data-differs": r.parts.some((p) => !p.same) },
    h("p", sides.a, marked(r.parts, "a")), h("p", sides.b, marked(r.parts, "b")));

  const load = async (from, count) => (await call("compare", { ...args, from, count }));
  async function show(at) {
    busy = true;
    first = last = Math.max(0, at - 3);
    const got = await load(first, CHUNK);
    if (closed) return;
    total = got.total;
    shared = got.shared;
    last = first + got.rows.length;
    rows.replaceChildren(...got.rows.map(row));
    said.textContent = t.desk.shared.replace("{n}", number(Math.round(shared * 100)));
    const target = rows.querySelector(`[data-at="${at}"]`);
    scroller.scrollTop = target && first > 0 ? target.offsetTop - 60 : 0;
    busy = false;
    told();
    near();
  }
  async function near() {
    if (busy || closed || !scroller.clientHeight) return;
    if (scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 1400 && last < total) {
      busy = true;
      const got = await load(last, CHUNK).catch(() => null);
      if (got && !closed) { rows.append(...got.rows.map(row)); last += got.rows.length; }
    } else if (scroller.scrollTop < 800 && first > 0) {
      busy = true;
      const from = Math.max(0, first - CHUNK);
      const got = await load(from, first - from).catch(() => null);
      if (got && !closed) {
        const before = scroller.scrollHeight;
        rows.prepend(...got.rows.map(row));
        scroller.scrollTop += scroller.scrollHeight - before;
        first = from;
      }
    } else return;
    busy = false;
    requestAnimationFrame(near);
  }
  async function next(by) {
    try {
      const at = await call("differ", { ...args, from: by > 0 ? now + 1 : Math.max(now, 0), by });
      if (at === null) return toast(t.desk.no_more);
      now = at;
      if (at < first || at >= last) await show(at);
      const target = rows.querySelector(`[data-at="${at}"]`);
      scroller.scrollTop = target.offsetTop - 60;
      for (const r of rows.querySelectorAll(".now")) r.classList.remove("now");
      target.classList.add("now");
    } catch (error) {
      report(error);
    }
  }
  const sized = new ResizeObserver(([box]) => section.classList.toggle("narrow", (box.contentRect.width < 620 || innerWidth < 761)));
  sized.observe(section);

  let name = t.desk.compare;
  const side = async (text) => {
    const [id, index] = text.split("/");
    const work = await call("work", { id, ui });
    const e = work.editions_list.find((x) => x.index === Number(index));
    if (!e) throw "failed";
    await call("open", { id, edition: e.index }, () => {});
    return { work, e, head: h("div", {}, h("a", { href: `#/r/${id}/${index}`, dir: "ltr" }, e.id ?? id), h("small", { dir: "auto" }, e.note ? plainNote(e.note) : work.title)) };
  };
  try {
    if (own) {
      const doc = await call("doc", { id: b.slice(4) });
      const whole = doc.origin.text;
      const { work, e, head } = await side(whole);
      sides.a = sides.b = inLanguage(e.language);
      name = `${t.desk.changes}: ${titled(doc)}`;
      heads.replaceChildren(head, h("div", {}, h("a", { href: `#/d/${doc.id}`, dir: "auto" }, titled(doc)), h("small", {}, work.title)));
    } else {
      const [left, right] = [await side(args.a), await side(args.b)];
      sides.a = inLanguage(left.e.language);
      sides.b = inLanguage(right.e.language);
      name = `${t.desk.compare}: ${left.work.title}`;
      heads.replaceChildren(left.head, right.head);
    }
    if (!closed) await show(0);
    loading.remove();
    delete section.dataset.busy;
  } catch (error) {
    if (!closed) { report(error); leave(true); }
  }
  return {
    name: () => name,
    contents: () => [],
    actions: { next: () => next(1), previous: () => next(-1) },
    status: async () => ({ id: null, parts: [t.desk.shared.replace("{n}", number(Math.round(shared * 100)))] }),
    shown() { near(); },
    redress() {},
    key(event) {
      if (event.key === "F3" || (event.altKey && event.key === "ArrowDown")) { event.preventDefault(); next(event.shiftKey ? -1 : 1); }
      else if (event.altKey && event.key === "ArrowUp") { event.preventDefault(); next(-1); }
      else if (event.key === "Escape" && section.classList.contains("narrow")) leave();
    },
    close() { closed = true; sized.disconnect(); },
  };
}
