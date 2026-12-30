// Reading a text. Only the passages around the reader's place are in the page: some texts
// have a hundred thousand.
import { h, button, call, t, ui, icon, dressText, inLanguage, marked, SIZES, megabytes, number, plain, report } from "./lib.js";
import { address, copy, sharing } from "./share.js";
import { citing, plainLine, quoted, STYLES, styleOf, today } from "./cite.js";
import { copySection, pointer, quoteInto } from "./docs.js";
import { choosing } from "./compare.js";
import { noteLine, noting, palette, writing } from "./notes.js";

const CHUNK = 60;
const KEPT = 8;
const NEAR = 1600;
// Between the halves of a line of verse, as the program joins them.
const GAP = 2;

/** `leave` goes back to the library, `told` hears about every new place, `switcher` is the button for
 *  the other open tabs. */
export function reader(section, { state, save, work, edition, start, query, leave, told, switcher }) {
  const text = `${work.id}/${edition}`;
  let count = 0;
  let contents = [];
  let first = 0;
  let last = -1;
  let busy = false;
  let closed = false;
  let place = start;
  let found = null;
  let asked = "";
  let notes = [];
  const chosen = work.editions_list.find((e) => e.index === edition);
  const direction = inLanguage(chosen.language);

  const paper = h("article.paper", direction);
  const scroller = h("div.scroll", { onscroll: () => requestAnimationFrame(moved), tabindex: "0" }, paper);
  const slider = h("input.slider", {
    type: "range", min: 0, max: 0, value: 0, dir: direction.dir === "rtl" ? "rtl" : "ltr", "aria-label": t.page,
    oninput: () => tell(Number(slider.value)),
    onchange: () => show(Number(slider.value)),
  });
  const where = h("output.where");
  const list = h("div.places");
  const panel = h("aside.panel", { hidden: true }, h("header", {}, h("div.segments", { role: "group" },
    h("button", { type: "button", "aria-pressed": "true", onclick: () => page("contents") }, t.contents), h("button", { type: "button", "aria-pressed": "false", onclick: () => page("notes") }, t.notes.notes)),
    button("close", t.close, () => side(false))), list, h("div.places.mine", { hidden: true }));
  const [tabs] = panel.firstChild.children;
  const own = panel.lastChild;
  const field = h("input", { type: "search", placeholder: t.find, "aria-label": t.find, dir: "auto", enterkeyhint: "search" });
  const hits = h("span.hits");
  const finder = h("form.finder", { hidden: true, onsubmit: (e) => { e.preventDefault(); if (field.value !== asked) search(); else step(e.submitter?.value === "before" ? -1 : 1); } },
    field, hits,
    h("button.icon", { value: "before", title: t.prev, "aria-label": t.prev }, icon("before")),
    h("button.icon", { value: "after", title: t.next, "aria-label": t.next }, icon("after")),
    button("close", t.close, () => finding(false)));
  const look = h("div.look", { hidden: true });
  const act = (name, label, onclick, kind = "") => h(`button.icon${kind}`, { type: "button", title: label, "aria-label": label, onclick }, icon(name));
  const bar = h("header.bar", {},
    act("back", t.back, leave, ".small-only"),
    act("contents", `${t.contents}, ${t.notes.notes}`, () => side(panel.hidden)),
    h("div.name", {}, h("strong", { dir: "auto" }, work.title), h("small", { dir: "auto" }, work.author)),
    button("search", t.find, () => finding(finder.hidden)),
    button("cite", t.cite.cite, async () => citing(work, edition, { state, save, spot: await spotAt(place) })),
    act("compare", t.desk.compare, () => choosing(work, edition), ".wide"),
    act("pen", t.desk.copy_doc, copied, ".wide"),
    act("share", t.share.share, () => sharing(work), ".wide"),
    button("text", t.size, () => { look.hidden = !look.hidden; }),
    act("info", t.desk.info, () => details(facts.hidden)),
    switcher);
  const foot = h("footer.foot", {}, slider, where);
  const pick = h("div.pick", { hidden: true, role: "toolbar", "aria-label": t.notes.note, onpointerdown: (e) => e.preventDefault() },
    palette(null, (color) => mark(color)),
    h("button.plain", { type: "button", onclick: () => mark(0, true) }, icon("notes"), h("span", {}, t.notes.note)),
    h("button.plain", { type: "button", onclick: taken }, icon("copy"), h("span", {}, t.notes.quote)),
    h("button.plain", { type: "button", onclick: intoDocument }, icon("pen"), h("span", {}, t.desk.to_doc)));
  const facts = h("aside.facts-side", { hidden: true, "aria-label": t.desk.info });
  section.replaceChildren(h("div.desk", {}, panel, grip(panel, "side", 1), h("div.page", {}, bar, finder, look, scroller, foot, pick), grip(facts, "facts", -1), facts));
  section.dataset.busy = "";

  const loading = h("div.loading", {}, h("p", {}, t.loading), h("progress", { max: chosen.size || 1, value: 0 }), h("span"),
    h("button.plain", { type: "button", onclick: () => { call("stop", { id: work.id, edition }); leave(true); } }, t.cancel));
  scroller.prepend(loading);
  dress();

  function dress() {
    dressText(section, state);
    look.replaceChildren(
      h("div", {}, h("span", {}, t.size),
        h("button.plain", { type: "button", "aria-label": "−", disabled: state.size === 0, onclick: () => zoom(-1) }, "−"),
        h("button.plain", { type: "button", "aria-label": "+", disabled: state.size === SIZES.length - 1, onclick: () => zoom(1) }, "+")));
  }

  async function zoom(by) {
    state.size += by;
    save();
    dress();
    await show(place);
  }

  function side(open) {
    panel.hidden = !open;
    if (room !== "text") { state.desk.side = open; save(); }
    if (!open) return;
    let now = null;
    for (const item of list.children) {
      item.removeAttribute("aria-current");
      if (Number(item.dataset.at) <= place) now = item;
    }
    now?.setAttribute("aria-current", "true");
    now?.scrollIntoView({ block: "center" });
  }

  const narrow = () => section.classList.contains("narrow");
  // Two texts side by side have less room than one, whatever the size of the window.
  let room = null;
  const sized = new ResizeObserver(([box]) => {
    const width = box.contentRect.width;
    if (!width || closed) return;
    section.classList.toggle("narrow", width < 620 || innerWidth < 761);
    section.classList.toggle("tight", width < 1120);
    const now = narrow() || width < 900 ? "text" : width < 1120 ? "side" : "all";
    if (room !== now) arrange(now);
  });
  /** Shows as many of the side panels as there is room for. */
  function arrange(now) {
    room = section.dataset.room = now;
    panel.hidden = now === "text" || !state.desk.side || !count;
    details(now === "all" && state.desk.facts, true);
  }
  sized.observe(section);

  /** The edge of a side panel, to drag it wider. */
  function grip(side, name, way) {
    side.style.setProperty("--wide", `${state.desk[`${name}_w`]}px`);
    return h("div.grip", { "aria-hidden": "true", onpointerdown: (down) => {
      const start = side.getBoundingClientRect().width;
      const forward = way * (t.dir === "rtl" ? -1 : 1);
      down.currentTarget.setPointerCapture(down.pointerId);
      down.currentTarget.onpointermove = (move) => {
        state.desk[`${name}_w`] = Math.round(Math.min(Math.max(start + (move.clientX - down.clientX) * forward, 220), 560));
        side.style.setProperty("--wide", `${state.desk[`${name}_w`]}px`);
      };
      down.currentTarget.onpointerup = (up) => { up.currentTarget.onpointermove = null; save(); };
    } });
  }

  /** What is known of the edition, its permanent number and the citation of the page. */
  function details(open, quiet) {
    facts.hidden = !open;
    if (!quiet && room === "all") { state.desk.facts = open; save(); }
    if (open) known();
  }
  let turn = 0;
  let citedAt = null;
  const cited = h("div.cited-now", { "aria-live": "off" });
  function known() {
    const id = chosen.id ?? work.id;
    const line = (name, value) => (value ? h("div", {}, h("dt", {}, name), h("dd", { dir: "auto" }, value)) : null);
    facts.replaceChildren(
      h("header", {}, h("h2", {}, t.desk.info), button("close", t.close, () => details(false))),
      h("div.inside", {},
        work.original ? h("p.original", inLanguage(work.original_language), work.original) : null,
        h("p.who", { dir: "auto" }, h("a", { href: `#/w/${work.id}` }, work.title), h("br"), work.author),
        h("div.number", { dir: "ltr" }, h("b", {}, id), button("copy", t.cite.copy, () => copy(id)), address(work) ? button("link", t.share.copy, () => copy(chosen.id ? address(work).replace(work.id, id) : address(work))) : null),
        h("dl", {},
          line(t.adv.imprint, chosen.note && chosen.note.replace(/https?:\/\/\S+\s*\|?\s*/g, "")),
          line(t.license, chosen.license),
          line(t.src, [chosen.source_name.replace(/^.*\((.+)\)$/, "$1"), chosen.upstream].filter(Boolean).join(t.comma))),
        h("h3", {}, t.cite.cite),
        h("select", { "aria-label": t.cite.cite, onchange: (e) => { state.cite = e.target.value; save(); citedAt = null; cite(); } },
          Object.entries(STYLES).slice(0, 4).map(([key, name]) => h("option", { value: key, selected: key === shownStyle() }, name))),
        cited,
        h("div.actions", {}, h("button.plain.small", { type: "button", onclick: () => choosing(work, edition) }, icon("compare"), h("span", {}, t.desk.compare)),
          h("button.plain.small", { type: "button", onclick: copied }, icon("pen"), h("span", {}, t.desk.copy_doc)),
          address(work) ? h("button.plain.small", { type: "button", onclick: () => sharing(work) }, icon("share"), h("span", {}, t.share.share)) : null)));
    citedAt = null;
    cite();
  }
  const shownStyle = () => (["bibtex", "ris"].includes(styleOf(state)) ? "chicago" : styleOf(state));
  async function cite() {
    if (facts.hidden || !count || citedAt === place) return;
    const now = ++turn;
    const at = place;
    const spot = await spotAt(at);
    const { note, entry } = await call("cite", { id: work.id, edition, style: shownStyle(), ui, spot, day: today() });
    if (now !== turn) return;
    citedAt = at;
    const box = (name, said) => h("section", {}, h("header", {}, h("strong", {}, name), button("copy", t.cite.copy, () => copy(plainLine(said)))), h("p", { dir: "auto" }, said.before, h("i", {}, said.title), said.after));
    cited.replaceChildren(box(t.cite.foot, note), box(t.cite.list, entry));
  }

  /** The words that are selected go into a document, with their footnote. */
  async function intoDocument() {
    const place = selected();
    if (!place) return;
    const quote = words(place);
    try {
      await quoteInto({ state, quote, language: chosen.language, cite: pointer(work, chosen, await spotAt(place.at)) });
      getSelection().removeAllRanges();
    } catch (error) {
      report(error);
    }
  }

  async function copied() {
    if (!count) return;
    // From the heading above the reader's place to the next one of its rank.
    let first = { at: 0, level: 9 };
    for (const c of contents) if (c.at <= place) first = c;
    const next = contents.find((c) => c.at > first.at && c.level <= first.level);
    await copySection({ work, edition: chosen, text, from: first.at, to: Math.min(next?.at ?? count, first.at + 400) }).catch(report);
  }

  /** Shows the contents or the notes in the panel at the side. */
  function page(name) {
    [...tabs.children].forEach((b, i) => b.setAttribute("aria-pressed", String((i === 1) === (name === "notes"))));
    list.hidden = name === "notes";
    own.hidden = name !== "notes";
  }

  function listNotes() {
    own.replaceChildren(...(notes.length
      ? [...notes.map((n) => noteLine(n, chosen.language, () => { show(n.at); if (narrow()) side(false); })),
        h("div.actions", {}, h("button.plain", { type: "button", onclick: () => writing({ state, save, work: work.id }) }, icon("out"), h("span", {}, t.notes.out)))]
      : [h("p.empty", {}, t.notes.empty)]));
  }

  /** Volume, page and number of a passage. */
  async function spotAt(at) {
    if (!count) return {};
    const [p] = await call("passages", { text, from: at, count: 1 });
    return { volume: p.v, page: p.p, label: p.n };
  }

  // ---- What the reader selects ----

  /** The selected words as places in passages. The small page and number marks do not count. */
  function selected() {
    const s = getSelection();
    if (!s.rangeCount || s.isCollapsed) return null;
    const range = s.getRangeAt(0);
    if (!paper.contains(range.commonAncestorContainer)) return null;
    const found = [];
    for (const span of paper.querySelectorAll("[data-from]")) {
      if (!range.intersectsNode(span)) continue;
      const until = (node, offset) => {
        const r = document.createRange();
        r.selectNodeContents(span);
        r.setEnd(node, offset);
        return r.toString().length;
      };
      const begin = span.contains(range.startContainer) ? until(range.startContainer, range.startOffset) : 0;
      const end = span.contains(range.endContainer) ? until(range.endContainer, range.endOffset) : span.textContent.length;
      const from = Number(span.dataset.from);
      if (end > begin) found.push({ at: Number(span.parentElement.dataset.at), from: from + begin, to: from + end });
    }
    if (!found.length) return null;
    const last = found[found.length - 1];
    return { at: found[0].at, from: found[0].from, to_at: last.at, to: last.to };
  }

  let waiting;
  function picking() {
    clearTimeout(waiting);
    waiting = setTimeout(() => {
      const place = !closed && selected();
      pick.hidden = !place;
      if (!place) return;
      // Beside the words with a mouse; at the foot with a finger, where the menu of the phone is not.
      const box = pick.parentElement.getBoundingClientRect();
      const words = getSelection().getRangeAt(0).getBoundingClientRect();
      const touch = matchMedia("(pointer:coarse)").matches || narrow();
      const under = words.bottom + pick.offsetHeight + 16 < box.bottom - foot.offsetHeight;
      const top = under ? words.bottom + 10 : Math.max(words.top - pick.offsetHeight - 10, box.top + bar.offsetHeight + 8);
      const left = Math.min(Math.max(words.left + words.width / 2 - pick.offsetWidth / 2, box.left + 8), box.right - pick.offsetWidth - 8);
      pick.style.top = touch ? "" : `${top - box.top}px`;
      pick.style.left = touch ? "" : `${left - box.left}px`;
      pick.classList.toggle("low", touch);
    }, 160);
  }
  document.addEventListener("selectionchange", picking);

  async function mark(color, write) {
    const place = selected();
    if (!place) return;
    try {
      const note = { ...(await call("note_add", { text, ...place, color })), index: edition };
      getSelection().removeAllRanges();
      pick.hidden = true;
      changed(null, note);
      if (write) change(note, true);
    } catch (error) {
      report(error);
    }
  }

  async function taken() {
    const place = selected();
    if (!place) return;
    const said = words(place);
    // Asked for now, as a browser lets a page copy only while the click is fresh.
    copy(await quoted(state, work, edition, said, await spotAt(place.at)).catch(() => said));
    getSelection().removeAllRanges();
  }

  /** The words as they stand on the page, without its marks. */
  function words(place) {
    return [...paper.querySelectorAll("[data-from]")].filter((x) => { const at = Number(x.parentElement.dataset.at); return at >= place.at && at <= place.to_at; }).map((x) => {
      const at = Number(x.parentElement.dataset.at);
      const from = Number(x.dataset.from);
      return x.textContent.slice(at === place.at ? Math.max(place.from - from, 0) : 0, at === place.to_at ? Math.max(place.to - from, 0) : undefined);
    }).filter(Boolean).join("\n");
  }

  const change = (note, write) => noting(note, { state, work, write, done: (now) => changed(note, now && { ...now, index: edition }) });

  /** Draws again what a new, changed or removed note touches. */
  function changed(before, now) {
    notes = notes.filter((n) => n !== before && n.id !== now?.id);
    if (now) notes.push(now);
    notes.sort((a, b) => a.at - b.at || a.from - b.from);
    for (const n of [before, now]) {
      if (n) for (let at = n.at; at <= n.to_at; at++) {
        const old = paper.querySelector(`[data-at="${at}"]`);
        old?.replaceWith(passage(old.given.p, at, old.given.before));
      }
    }
    listNotes();
  }

  function finding(open) {
    finder.hidden = !open;
    if (open) field.select();
    else if (found) {
      found = null;
      asked = field.value = "";
      hits.textContent = "";
      show(place);
    }
  }

  async function search() {
    asked = field.value;
    hits.textContent = "…";
    const result = await call("find", { text, query: asked });
    found = { ...result, now: -1 };
    if (!result.total) {
      hits.textContent = t.nohit;
      return;
    }
    // From the reader's place on, not from the start of the book.
    const next = result.places.findIndex((p) => p.at >= place);
    found.now = (next < 0 ? 0 : next) - 1;
    await step(1);
  }

  async function step(by) {
    if (!found?.places.length) return;
    found.now = (found.now + by + found.places.length) % found.places.length;
    hits.textContent = `${number(found.now + 1)} / ${number(found.total)}`;
    await show(found.places[found.now].at);
  }

  function passage(p, at, before) {
    const plainly = found ? (text) => marked(text, asked) : (text) => [text];
    const here = notes.filter((n) => n.at <= at && n.to_at >= at).map((n) => ({ n, from: n.at === at ? n.from : 0, to: n.to_at === at ? n.to : Infinity }));
    // The text in pieces, each under the note that was made last over it.
    const words = (text, start) => {
      const end = start + text.length;
      const cuts = [...new Set([start, end, ...here.flatMap((x) => [x.from, x.to])])].filter((x) => x >= start && x <= end).sort((a, b) => a - b);
      const pieces = cuts.slice(1).map((to, i) => {
        const part = plainly(text.slice(cuts[i] - start, to - start));
        const over = here.filter((x) => x.from <= cuts[i] && x.to >= to);
        const top = over.reduce((a, b) => (b.n.time >= a.n.time ? b : a), over[0])?.n;
        return top ? h(`mark.noted${top.note ? ".worded" : ""}`, { "data-color": top.color, onclick: () => { if (getSelection().isCollapsed) change(top); } }, part) : part;
      });
      return h("span", { "data-from": start }, here.length ? pieces : plainly(text));
    };
    const tag = p.k === "heading" ? `h${Math.min(p.l + 1, 5)}` : "p";
    let start = 0;
    const body = p.s
      ? p.s.map((half) => { const span = words(half, start); start += half.length + GAP; return span; })
      : words(p.t, 0);
    const turned = p.p !== null && (p.p !== before?.p || p.v !== before?.v);
    // Lines of verse are counted by fives, as in print.
    const line = p.k === "verse" && /(\d+)[a-z]?$/.exec(p.n ?? "")?.[1];
    const label = line ? at === 0 || line % 5 === 0 || line === "1" : p.n;
    const element = h(`${tag}.${p.k}${p.a ? ".aside" : ""}${p.s ? ".halves" : ""}`, { "data-at": at, dir: p.s ? undefined : "auto" },
      turned ? h("small.leaf", { dir: "ltr" }, p.v ? `${p.v}/${p.p}` : `${p.p}`) : null,
      label ? h("small.label", { dir: "ltr" }, p.n) : null,
      body);
    element.given = { p, before };
    return element;
  }

  async function chunk(index) {
    const from = index * CHUNK;
    // One more before, to know whether the page turns at the first passage.
    const lead = Math.min(from, 1);
    const got = await call("passages", { text, from: from - lead, count: CHUNK + lead });
    return h("div.chunk", { "data-chunk": index }, got.slice(lead).map((p, i) => passage(p, from + i, got[i + lead - 1])));
  }

  async function show(at) {
    at = Math.max(0, Math.min(at, count - 1));
    while (busy) await new Promise(requestAnimationFrame);
    busy = true;
    try {
      const middle = Math.floor(at / CHUNK);
      first = Math.max(0, middle - 1);
      last = Math.min(Math.floor((count - 1) / CHUNK), middle + 1);
      const chunks = await Promise.all(Array.from({ length: last - first + 1 }, (_, i) => chunk(first + i)));
      if (closed) return;
      paper.replaceChildren(...chunks);
      const target = paper.querySelector(`[data-at="${at}"]`);
      scroller.scrollTop = at === 0 ? 0 : target.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop - 28;
      place = at;
      tell(at);
    } finally {
      busy = false;
    }
    moved();
  }

  const element = (at) => paper.querySelector(`[data-at="${at}"]`);
  // A passage of a Chinese text can be a whole chapter, so its beginning alone says too little.
  const long = (item) => item && item.offsetHeight > scroller.clientHeight * 0.6;
  /** How far the reader is into a long passage, from 0 to 1. */
  function share() {
    const item = element(place);
    if (!long(item)) return 0;
    const box = item.getBoundingClientRect();
    return Math.min(Math.max((scroller.getBoundingClientRect().top - box.top) / box.height, 0), 1);
  }
  /** Goes where the other of two texts read together is. */
  async function join(at, far) {
    if (!element(at) || (at !== place && !far)) await show(at);
    const item = element(at);
    if (!long(item) || closed) return;
    scroller.scrollTop += item.getBoundingClientRect().top - scroller.getBoundingClientRect().top + far * item.offsetHeight;
  }

  let here = { title: "", part: 0 };
  let later;
  function tell(at) {
    slider.value = at;
    let title = "";
    for (const c of contents) {
      if (c.at > at) break;
      title = c.text;
    }
    here = { title, part: Math.round((at / Math.max(count - 1, 1)) * 100) };
    clearTimeout(later);
    later = setTimeout(() => cite().catch(() => {}), 500);
    told();
    where.replaceChildren(h("span", { dir: "auto" }, title), h("span", {}, `${number(Math.round((at / Math.max(count - 1, 1)) * 100))}%`));
  }

  async function moved() {
    if (busy || closed || !count || !scroller.clientHeight) return;
    const top = scroller.getBoundingClientRect().top + 60;
    for (const box of paper.children) {
      if (box.getBoundingClientRect().bottom < top) continue;
      for (const item of box.children) {
        if (item.getBoundingClientRect().bottom < top) continue;
        place = Number(item.dataset.at);
        break;
      }
      break;
    }
    if (document.activeElement !== slider) tell(place);
    save({ id: work.id, edition, at: place, of: count });
    const below = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
    if (below < NEAR && (last + 1) * CHUNK < count) await grow(1);
    else if (scroller.scrollTop < NEAR && first > 0) await grow(-1);
  }

  async function grow(by) {
    busy = true;
    try {
      const box = await chunk(by > 0 ? last + 1 : first - 1);
      if (closed) return;
      if (by > 0) {
        paper.append(box);
        last += 1;
        if (last - first >= KEPT) {
          const height = paper.firstChild.getBoundingClientRect().height;
          paper.firstChild.remove();
          scroller.scrollTop -= height;
          first += 1;
        }
      } else {
        paper.prepend(box);
        scroller.scrollTop += box.getBoundingClientRect().height;
        first -= 1;
        if (last - first >= KEPT) {
          paper.lastChild.remove();
          last -= 1;
        }
      }
    } finally {
      busy = false;
    }
    requestAnimationFrame(moved);
  }

  (async () => {
    try {
      const [, bar2, part] = loading.children;
      const got = await call("open", { id: work.id, edition }, (done) => {
        bar2.value = done;
        part.textContent = `${megabytes(done)} / ${megabytes(chosen.size)}`;
      });
      if (closed) return;
      count = got.passages;
      contents = got.contents;
      slider.max = count - 1;
      notes = (await call("notes_here", { text })).map((n) => ({ ...n, index: edition }));
      listNotes();
      if (!contents.length) {
        tabs.firstChild.disabled = true;
        page("notes");
      }
      const lowest = Math.min(...contents.map((c) => c.level));
      list.append(...contents.map((c) =>
        h("button", { type: "button", dir: "auto", lang: chosen.language, "data-at": c.at, style: { "--deep": Math.min(c.level - lowest, 4) },
          onclick: () => { show(c.at); if (narrow()) side(false); } }, c.text)));
      loading.remove();
      delete section.dataset.busy;
      if (room) arrange(room);
      await show(start);
      scroller.focus({ preventScroll: true });
      if (query) {
        field.value = query;
        finding(true);
        await search();
      }
    } catch (error) {
      if (closed) return;
      report(error);
      leave(true);
    }
  })();

  return {
    text,
    contents: () => contents,
    place: () => place,
    show: (at) => show(at),
    share,
    join,
    actions: { find: () => finding(true), side: () => side(panel.hidden), facts: () => details(facts.hidden), copied, compare: () => choosing(work, edition), cite: async () => citing(work, edition, { state, save, spot: await spotAt(place) }) },
    async status() {
      const spot = count ? await spotAt(place) : {};
      const page = spot.page && (spot.volume ? `${spot.volume}/${spot.page}` : `${spot.page}`);
      return { id: chosen.id ?? work.id, parts: [spot.label, page && `${t.page} ${page}`, `${number(here.part)}%`, here.title].filter(Boolean) };
    },
    /** Drawn again where it stood, after its tab was hidden or moved. */
    shown() { if (count && !busy) show(place); },
    redress() { dress(); if (count) show(place); },
    close() {
      closed = true;
      sized.disconnect();
      document.removeEventListener("selectionchange", picking);
    },
    key(event) {
      if ((event.ctrlKey || event.metaKey) && event.key === "f") {
        event.preventDefault();
        finding(true);
      } else if (event.key === "Escape") {
        if (!finder.hidden) finding(false);
        else if (!look.hidden) look.hidden = true;
        else if (narrow() && !facts.hidden) details(false);
        else if (narrow() && !panel.hidden) side(false);
        else if (narrow()) leave();
      }
    },
  };
}
