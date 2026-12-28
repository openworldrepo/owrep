// Reading a text. Only the passages around the reader's place are in the page: some texts
// have a hundred thousand.
import { h, button, call, t, icon, dressText, inLanguage, marked, SIZES, megabytes, number, plain, report } from "./lib.js";
import { copy, sharing } from "./share.js";
import { citing, quoted } from "./cite.js";
import { noteLine, noting, palette, writing } from "./notes.js";

const CHUNK = 60;
const KEPT = 8;
const NEAR = 1600;
// Between the halves of a line of verse, as the program joins them.
const GAP = 2;

export function reader(section, { state, save, work, edition, start, query }) {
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
  const bar = h("header.bar", {},
    button("back", t.back, () => history.back()),
    h("div.name", {}, h("strong", { dir: "auto" }, work.title), h("small", { dir: "auto" }, work.author)),
    button("search", t.find, () => finding(finder.hidden)),
    button("contents", `${t.contents}, ${t.notes.notes}`, () => side(panel.hidden)),
    button("cite", t.cite.cite, async () => citing(work, edition, { state, save, spot: await spotAt(place) })),
    button("share", t.share.share, () => sharing(work), { class: "icon wide" }),
    button("text", t.size, () => { look.hidden = !look.hidden; }));
  const foot = h("footer.foot", {}, slider, where);
  const pick = h("div.pick", { hidden: true, role: "toolbar", "aria-label": t.notes.note, onpointerdown: (e) => e.preventDefault() },
    palette(null, (color) => mark(color)),
    h("button.plain", { type: "button", onclick: () => mark(0, true) }, icon("notes"), h("span", {}, t.notes.note)),
    h("button.plain", { type: "button", onclick: taken }, icon("copy"), h("span", {}, t.notes.quote)));
  section.replaceChildren(h("div.desk", {}, panel, h("div.page", {}, bar, finder, look, scroller, foot, pick)));
  section.dataset.busy = "";

  const loading = h("div.loading", {}, h("p", {}, t.loading), h("progress", { max: chosen.size || 1, value: 0 }), h("span"),
    h("button.plain", { type: "button", onclick: () => { call("stop", { id: work.id, edition }); history.back(); } }, t.cancel));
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
    if (!open) return;
    let now = null;
    for (const item of list.children) {
      item.removeAttribute("aria-current");
      if (Number(item.dataset.at) <= place) now = item;
    }
    now?.setAttribute("aria-current", "true");
    now?.scrollIntoView({ block: "center" });
  }

  /** Shows the contents or the notes in the panel at the side. */
  function page(name) {
    [...tabs.children].forEach((b, i) => b.setAttribute("aria-pressed", String((i === 1) === (name === "notes"))));
    list.hidden = name === "notes";
    own.hidden = name !== "notes";
  }

  function listNotes() {
    own.replaceChildren(...(notes.length
      ? [...notes.map((n) => noteLine(n, chosen.language, () => { show(n.at); if (innerWidth < 1000) side(false); })),
        h("div.actions", {}, h("button.plain", { type: "button", onclick: () => writing({ state, save, work: work.id }) }, icon("out"), h("span", {}, t.notes.out)))]
      : [h("p.empty", {}, t.notes.empty)]));
  }

  /** Volume, page and number of a passage. */
  async function spotAt(at) {
    if (!count) return {};
    const [p] = await call("passages", { from: at, count: 1 });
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
      const touch = matchMedia("(pointer:coarse)").matches || innerWidth < 761;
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
      const note = { ...(await call("note_add", { ...place, color })), index: edition };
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
    // The words as they stand on the page, without its marks.
    const words = [...paper.querySelectorAll("[data-from]")].filter((x) => { const at = Number(x.parentElement.dataset.at); return at >= place.at && at <= place.to_at; }).map((x) => {
      const at = Number(x.parentElement.dataset.at);
      const from = Number(x.dataset.from);
      return x.textContent.slice(at === place.at ? Math.max(place.from - from, 0) : 0, at === place.to_at ? Math.max(place.to - from, 0) : undefined);
    }).filter(Boolean).join("\n");
    // Asked for now, as a browser lets a page copy only while the click is fresh.
    copy(await quoted(state, work, edition, words, await spotAt(place.at)).catch(() => words));
    getSelection().removeAllRanges();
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
    const result = await call("find", { query: asked });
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
    const got = await call("passages", { from: from - lead, count: CHUNK + lead });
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

  function tell(at) {
    slider.value = at;
    let title = "";
    for (const c of contents) {
      if (c.at > at) break;
      title = c.text;
    }
    where.replaceChildren(h("span", { dir: "auto" }, title), h("span", {}, `${number(Math.round((at / Math.max(count - 1, 1)) * 100))}%`));
  }

  async function moved() {
    if (busy || closed || !count) return;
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
      notes = (await call("notes_here")).map((n) => ({ ...n, index: edition }));
      listNotes();
      if (!contents.length) {
        tabs.firstChild.disabled = true;
        page("notes");
      }
      const lowest = Math.min(...contents.map((c) => c.level));
      list.append(...contents.map((c) =>
        h("button", { type: "button", dir: "auto", lang: chosen.language, "data-at": c.at, style: { "--deep": Math.min(c.level - lowest, 4) },
          onclick: () => { show(c.at); if (innerWidth < 1000) side(false); } }, c.text)));
      loading.remove();
      delete section.dataset.busy;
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
      history.back();
    }
  })();

  return {
    close() {
      closed = true;
      document.removeEventListener("selectionchange", picking);
    },
    key(event) {
      if ((event.ctrlKey || event.metaKey) && event.key === "f") {
        event.preventDefault();
        finding(true);
      } else if (event.key === "Escape") {
        if (!finder.hidden) finding(false);
        else if (!look.hidden) look.hidden = true;
        else if (!panel.hidden) side(false);
        else history.back();
      }
    },
  };
}
