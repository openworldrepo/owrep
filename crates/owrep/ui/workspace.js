// The workspace: tabs, two halves side by side, and the line at the foot. The library and the other
// pages of the app stand in the first tab; every text and document has a tab of its own.
import { h, button, call, t, ui, icon, report, toast } from "./lib.js";
import { copy } from "./share.js";
import { reader } from "./reader.js";
import { editor } from "./editor.js";
import { comparison } from "./compare.js";
import { fresh, titled } from "./docs.js";
import { palette } from "./palette.js";
import { theming } from "./themes.js";
import { hub } from "./hub.js";

const HOME = "home";
const MARKS = { r: "text", d: "docs", c: "compare" };

export function workspace({ state, save, dress, pages, info }) {
  const desk = state.desk;
  const dialog = document.getElementById("dialog");
  const views = pages.parentElement;
  const root = document.getElementById("groups");
  const foot = document.getElementById("status");
  const home = { key: HOME, address: "#/", name: "", el: pages, view: null, group: 0 };
  const strip = () => h("div.tabs", { role: "tablist" });
  const halves = [{ el: views.parentElement, strip: strip(), views, tabs: [home], active: home }];
  let focus = 0;
  let wrote = null;
  let beside = null;
  let spot = null;
  halves[0].el.prepend(halves[0].strip);

  const roomy = () => innerWidth >= 900;
  const all = () => halves.flatMap((g) => g.tabs);
  const active = () => halves[focus].active;
  const find = (key) => all().find((x) => x.key === key);

  function keepDesk() {
    desk.tabs = halves.map((g) => g.tabs.filter((x) => x !== home).map(({ key, name, part }) => ({ key, name, part })));
    desk.active = halves.map((g) => g.active.key);
    save();
  }

  // ---- Halves ----

  function second() {
    if (halves[1]) return halves[1];
    const g = { el: h("div.half"), strip: strip(), views: h("div.views"), tabs: [], active: null };
    g.el.append(g.strip, g.views);
    const line = h("div.divide-halves", { "aria-hidden": "true", onpointerdown: (down) => {
      line.setPointerCapture(down.pointerId);
      const box = root.getBoundingClientRect();
      line.onpointermove = (e) => { const x = (e.clientX - box.left) / box.width; desk.split = Math.min(Math.max(t.dir === "rtl" ? 1 - x : x, 0.22), 0.78); share(); };
      line.onpointerup = () => { line.onpointermove = null; save(); };
    } });
    g.line = line;
    root.append(line, g.el);
    halves.push(g);
    g.el.addEventListener("pointerdown", () => turnTo(1), true);
    g.el.addEventListener("focusin", () => turnTo(1));
    g.el.addEventListener("wheel", () => turnTo(1), { capture: true, passive: true });
    share();
    return g;
  }
  const share = () => root.style.setProperty("--split", String(halves[1] ? desk.split : 1));
  function single() {
    const g = halves[1];
    if (!g || g.tabs.length) return;
    g.line.remove();
    g.el.remove();
    halves.pop();
    if (focus === 1) focus = 0;
    share();
  }
  halves[0].el.addEventListener("pointerdown", () => turnTo(0), true);
  halves[0].el.addEventListener("focusin", () => turnTo(0));
  halves[0].el.addEventListener("wheel", () => turnTo(0), { capture: true, passive: true });

  /** The half where the reader works; the address is the one of its tab. */
  function turnTo(n) {
    if (focus === n || !halves[n]) return;
    focus = n;
    shown();
    if (location.hash !== active().address) history.replaceState(null, "", active().address);
  }

  // ---- Tabs ----

  /** Two editions of a work have the same name, so their numbers tell them apart. */
  const twin = (tab) => tab.part && all().some((x) => x !== tab && x.part && x.name === tab.name);

  function draw() {
    halves.forEach((g, n) => {
      g.el.classList.toggle("focus", n === focus);
      g.strip.replaceChildren(...g.tabs.map((tab) => {
        const on = tab === g.active;
        const b = h("div.tab", { role: "tab", "aria-selected": String(on), tabindex: on ? "0" : "-1", title: tab.name, draggable: tab === home ? null : "true",
          onclick: () => go(tab, n), onkeydown: (e) => { if (e.key === "Enter") go(tab, n); }, onauxclick: (e) => { if (e.button === 1 && tab !== home) shut(tab); },
          ondragstart: (e) => { e.dataTransfer.setData("text/plain", tab.key); e.dataTransfer.effectAllowed = "move"; document.body.classList.add("dragging"); }, ondragend: () => document.body.classList.remove("dragging") },
          icon(tab === home ? (tab.mark ?? "library") : MARKS[tab.key[0]]), h("span", { dir: "auto" }, tab === home ? tab.name || t.lib : tab.name || "…"), twin(tab) ? h("small", { dir: "ltr" }, tab.part) : null,
          tab === home ? null : h("button", { type: "button", "aria-label": `${t.close}: ${tab.name}`, tabindex: "-1", onclick: (e) => { e.stopPropagation(); shut(tab); } }, icon("close")));
        return b;
      }), button("plus", t.desk.new, () => { turnTo(n); fresh().catch(report); }),
        h("span.rest"), n === halves.length - 1 && roomy() ? h("button.icon", { type: "button", title: t.desk.beside, "aria-label": t.desk.beside, onclick: split }, icon("split")) : "");
      g.strip.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
    });
    const count = all().length - 1;
    for (const b of document.querySelectorAll(".switcher b")) b.textContent = String(count);
  }
  function drops(g, n) {
    g.el.addEventListener("dragover", (e) => { if (document.body.classList.contains("dragging")) { e.preventDefault(); g.el.classList.add("over"); } });
    g.el.addEventListener("dragleave", (e) => { if (!g.el.contains(e.relatedTarget)) g.el.classList.remove("over"); });
    g.el.addEventListener("drop", (e) => {
      g.el.classList.remove("over");
      const tab = find(e.dataTransfer.getData("text/plain"));
      if (!tab) return;
      e.preventDefault();
      const target = e.target.closest?.(".tab");
      const box = g.el.getBoundingClientRect();
      // Dropped at the far side of the only half, a tab opens the second one.
      const far = t.dir === "rtl" ? e.clientX < box.left + box.width * 0.3 : e.clientX > box.right - box.width * 0.3;
      if (!halves[1] && !target && far && roomy()) return move(tab, second());
      move(tab, halves[n] ?? halves[0], target ? [...g.strip.children].indexOf(target) : undefined);
    });
  }
  drops(halves[0], 0);

  function transfer(tab, to, at = to.tabs.length) {
    const from = halves[tab.group];
    from.tabs = from.tabs.filter((x) => x !== tab);
    if (from.active === tab) from.active = from.tabs.at(-1) ?? null;
    at = Math.max(to === halves[0] ? 1 : 0, Math.min(at, to.tabs.length));
    to.tabs.splice(at, 0, tab);
    tab.group = halves.indexOf(to);
    to.views.append(tab.el);
    if (from.active && from !== to) show(from.active);
  }

  function move(tab, to, at) {
    if (tab === home) return;
    transfer(tab, to, at);
    single();
    focus = Math.max(halves.indexOf(to), 0);
    show(tab);
    location.replace(tab.address);
  }

  /** Puts the open text into the other half, or asks for something to put there. */
  function split() {
    const tab = active();
    if (tab === home) return open_palette(true);
    if (halves[1]) return move(tab, halves[1 - tab.group]);
    drops(second(), 1);
    move(tab, halves[1]);
  }

  function go(tab, n = tab.group) {
    focus = n;
    if (location.hash === tab.address) { show(tab); shown(); } else location.hash = tab.address;
  }

  /** Brings a tab to the front of its half. */
  function show(tab) {
    const g = halves[tab.group];
    g.active = tab;
    for (const x of g.tabs) x.el.hidden = x !== tab;
    if (tab !== home && !tab.view && !tab.coming) load(tab);
    else tab.view?.shown();
    draw();
  }

  async function load(tab) {
    tab.coming = true;
    const [kind, a, b, at] = tab.key.split("/").map(decodeURIComponent);
    // Closing a tab of its own accord, as after a failed download, also takes it off the shelf of tabs.
    const leave = (gone) => (gone === true ? shut(tab) : (location.hash = home.address));
    const told = () => { if (active() === tab) line(); follow(tab); };
    const common = { state, save, leave, told, switcher: switcher(tab) };
    try {
      if (kind === "r") {
        const work = await call("work", { id: a, ui });
        const edition = Number(b);
        if (!work.editions_list.some((e) => e.index === edition)) throw "failed";
        tab.part = work.editions_list.find((e) => e.index === edition).id?.split(".").slice(1).join(".") ?? String(edition + 1);
        name(tab, work.title);
        const start = tab.at ?? state.recent.find((r) => r.id === a && r.edition === edition)?.at ?? 0;
        tab.view = reader(tab.el, { ...common, work, edition, start });
      } else if (kind === "d") {
        tab.view = await editor(tab.el, { ...common, id: a });
        name(tab, tab.view.name());
      } else {
        tab.view = await comparison(tab.el, { ...common, a, b });
        name(tab, tab.view.name());
      }
      if (tab.shut) tab.view.close();
    } catch (error) {
      report(error);
      if (!tab.shut) shut(tab);
    }
    tab.coming = false;
    if (active() === tab) line();
  }
  function name(tab, said) { tab.name = said; draw(); keepDesk(); }

  function add(key, n) {
    const tab = { key, address: `#/${key}`, name: "", el: h("section.work-tab", { hidden: true }), view: null, group: n };
    halves[n].tabs.push(tab);
    halves[n].views.append(tab.el);
    return tab;
  }

  function shut(tab) {
    if (tab === home || tab.shut) return;
    tab.shut = true;
    const g = halves[tab.group];
    const place = g.tabs.indexOf(tab);
    const was = active() === tab;
    g.tabs.splice(place, 1);
    Promise.resolve(tab.view?.close()).finally(() => tab.el.remove());
    tab.el.hidden = true;
    if (wrote === tab) wrote = null;
    if (g.active === tab) g.active = g.tabs[place] ?? g.tabs[place - 1] ?? null;
    if (g.active) show(g.active);
    single();
    if (was) { location.replace(active().address); shown(); }
    draw();
    keepDesk();
  }

  // ---- Addresses ----

  /** Follows an address of a text, a document or a comparison. `false` if it is none of these. */
  function follow_address(hash) {
    const [, kind, a, b, at] = hash.split("/");
    if (!MARKS[kind]) { if (active() !== home) { focus = 0; } show(home); shown(); return false; }
    const key = kind === "d" ? `d/${a}` : `${kind}/${a}/${b}`;
    let tab = find(key);
    const place = at === undefined ? undefined : Number(at);
    const wanted = beside !== null && roomy() ? 1 - beside : null;
    beside = null;
    if (!tab) {
      if (wanted === 1 && !halves[1]) drops(second(), 1);
      const n = wanted ?? focus;
      tab = add(key, halves[n] ? n : 0);
    } else if (wanted !== null && tab.group !== wanted) {
      // Open in this half already, where it would hide what it is to stand beside.
      if (wanted === 1 && !halves[1]) drops(second(), 1);
      transfer(tab, halves[wanted]);
    }
    focus = tab.group;
    if (place !== undefined) { if (tab.view) tab.view.show(place); else tab.at = place; }
    show(tab);
    if (spot) { const s = spot; spot = null; toSpot(tab, s); }
    shown();
    keepDesk();
    return true;
  }
  /** Turns to a printed page once the text is there. */
  async function toSpot(tab, s) {
    const [, id, edition] = tab.key.split("/").map(decodeURIComponent);
    try {
      await call("open", { id, edition: Number(edition) });
      const at = await call("spot", { text: `${id}/${edition}`, spot: s });
      if (at !== null) { if (tab.view?.contents().length !== undefined && tab.view.status) { tab.at = at; for (let i = 0; i < 100 && tab.el.dataset.busy !== undefined; i++) await new Promise((done) => setTimeout(done, 60)); tab.view.show(at); } else tab.at = at; }
    } catch { /* The text opens where it was read last. */ }
  }

  hub.open = (address, { beside: other = false, spot: place = null } = {}) => {
    beside = other ? focus : null;
    spot = place;
    if (location.hash === address) follow_address(address);
    else location.hash = address;
  };
  hub.roomy = roomy;
  hub.document = () => (wrote && !wrote.shut ? wrote.view : null);
  hub.wrote = (id) => { wrote = find(`d/${id}`) ?? null; };
  hub.renamed = (key, said) => { const tab = find(key); if (tab) { tab.name = said; draw(); clearTimeout(tab.later); tab.later = setTimeout(keepDesk, 800); } };
  hub.closed = (key) => { const tab = find(key); if (tab) shut(tab); };

  // ---- Reading two texts together ----

  let leading = 0;
  let told_at = 0;
  async function follow(tab) {
    if (!desk.together || !halves[1] || active() !== tab || !tab.view?.text) return;
    const other = halves[1 - tab.group].active;
    if (!other?.view?.text) return;
    const mine = ++leading;
    clearTimeout(told_at);
    told_at = setTimeout(async () => {
      try {
        const same = other.view.text === tab.view.text;
        const at = same ? tab.view.place() : await call("align", { a: tab.view.text, b: other.view.text, at: tab.view.place() });
        if (mine !== leading) return;
        if (at === null) { desk.together = false; line(); toast(t.desk.apart); } else if (at !== other.view.place() || tab.view.share()) other.view.join(at, tab.view.share());
      } catch (error) {
        report(error);
      }
    }, 220);
  }

  // ---- The line at the foot, and the commands ----

  let lines = 0;
  async function line() {
    const mine = ++lines;
    const tab = active();
    const { id, parts } = (await tab.view?.status?.().catch(() => null)) ?? { id: null, parts: [] };
    if (mine !== lines) return;
    const two = halves[1] && halves.every((g) => g.active?.view?.text);
    const act = (label, onclick, mark, more) => h("button", { type: "button", onclick, title: label, ...more }, mark ? icon(mark) : null, h("span", {}, label));
    foot.replaceChildren(id ? h("button.id", { type: "button", dir: "ltr", title: t.cite.copy, onclick: () => copy(id) }, id) : "", ...parts.map((x) => h("span", { dir: "auto" }, x)), h("i"),
      two ? act(t.desk.together, () => { desk.together = !desk.together; save(); line(); follow(active()); }, "link", { "aria-pressed": String(!!desk.together) }) : "",
      act(t.theme, () => theming({ state, save, dress }), "theme"),
      act(t.desk.commands, () => open_palette(), "search"), h("kbd", { dir: "ltr" }, "Ctrl K"));
  }
  function shown() { draw(); line(); document.body.dataset.view = active() === home ? home.view_name ?? "library" : { r: "reader", d: "document", c: "compare" }[active().key[0]]; }

  function commands() {
    const tab = active();
    const a = tab.view?.actions ?? {};
    const one = (mark, name, act, keys) => (act ? { mark, name, act, keys } : null);
    return [
      one("plus", t.desk.new, () => fresh(), "Alt N"),
      one("search", t.find, a.find, "Ctrl F"),
      one("contents", t.contents, a.side, "Alt C"),
      one("info", t.desk.info, a.facts, "Alt I"),
      one("cite", t.cite.cite, a.cite),
      one("compare", t.desk.compare, a.compare),
      one("compare", t.desk.changes, a.changes),
      one("pen", t.desk.copy_doc, a.copied),
      one("out", t.export, a.export),
      one("notes", t.pen.note, a.note, "Ctrl Alt F"),
      one("library", t.pen.source, a.source, "Ctrl Alt C"),
      roomy() && tab !== home ? one("split", t.desk.beside, split, "Alt S") : null,
      halves[1] ? one("link", t.desk.together, () => { desk.together = !desk.together; save(); line(); follow(active()); }) : null,
      tab !== home ? one("close", t.close, () => shut(tab), "Alt W") : null,
      all().length > 2 ? one("close", t.desk.close_others, () => all().filter((x) => x !== home && x !== tab).forEach(shut)) : null,
      one("theme", t.theme, () => theming({ state, save, dress })),
      ...[["library", t.lib, "#/"], ["mine", t.mine, "#/mine"], ["notes", t.notes.notes, "#/notes"], ["docs", t.desk.docs, "#/docs"], ["settings", t.settings, "#/settings"]].map(([mark, label, address]) => one(mark, label, () => { location.hash = address; })),
    ].filter(Boolean);
  }
  const open_palette = (other = false) => {
    return palette({ commands, beside: other, contents: () => active().view?.contents?.() ?? [], show: (at) => active().view.show(at),
      tabs: () => all().filter((x) => x !== active()).map((x) => ({ name: x === home ? home.name || t.lib : x.name, mark: x === home ? "library" : MARKS[x.key[0]], act: () => go(x) })) });
  };

  /** The button that shows how many tabs are open, where there is no room for the tabs. */
  function switcher(tab) {
    const b = h("button.icon.switcher.small-only", { type: "button", title: t.desk.tabs, "aria-label": t.desk.tabs, onclick: sheets }, h("b", {}, String(all().length - 1)));
    // A swipe over the name turns to the next tab.
    let x = null;
    tab.el.addEventListener("touchstart", (e) => { x = e.target.closest(".bar .name") ? e.touches[0].clientX : null; }, { passive: true });
    tab.el.addEventListener("touchend", (e) => {
      if (x === null) return;
      const by = e.changedTouches[0].clientX - x;
      const open = halves[tab.group].tabs.filter((y) => y !== home);
      const next = open[open.indexOf(tab) + (by < 0 ? 1 : -1) * (t.dir === "rtl" ? -1 : 1)];
      if (Math.abs(by) > 60 && next) go(next);
    }, { passive: true });
    return b;
  }
  function sheets() {
    const rows = () => all().filter((x) => x !== home).map((x) => h("div.way", { "aria-current": x === active() ? "true" : null }, h("button", { type: "button", onclick: () => { dialog.close(); go(x); } }, icon(MARKS[x.key[0]]), h("span", { dir: "auto" }, x.name)),
      button("close", `${t.close}: ${x.name}`, () => { shut(x); if (all().length > 1) draw_rows(); else dialog.close(); })));
    const list = h("div.choice");
    const draw_rows = () => list.replaceChildren(...rows());
    draw_rows();
    dialog.replaceChildren(h("form", { method: "dialog" }, h("h2", {}, t.desk.tabs), list,
      h("div.actions", {}, h("button.main", { type: "button", onclick: () => { dialog.close(); fresh().catch(report); } }, t.desk.new), h("button.plain", { type: "button", onclick: () => { dialog.close(); open_palette(); } }, icon("search")), h("button.plain", {}, t.close))));
    dialog.showModal();
  }

  addEventListener("keydown", (event) => {
    const mod = event.ctrlKey || event.metaKey;
    if (mod && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "k") { event.preventDefault(); return open_palette(); }
    if (dialog.open) {
      // Some windows leave the dialog open when a search field takes the key.
      if (event.key === "Escape") { event.preventDefault(); dialog.close(); }
      return;
    }
    if (event.altKey && !mod) {
      const act = { KeyW: () => shut(active()), KeyN: () => fresh().catch(report), KeyS: split, KeyC: active().view?.actions?.side, KeyI: active().view?.actions?.facts, ...Object.fromEntries([...Array(9).keys()].map((n) => [`Digit${n + 1}`, () => all()[n] && go(all()[n])])) }[event.code];
      if (act) { event.preventDefault(); return act(); }
    }
    if (mod && event.key === "w" && window.__TAURI__) { event.preventDefault(); return shut(active()); }
    active().view?.key?.(event);
  });
  addEventListener("resize", () => { document.body.classList.toggle("one", !roomy()); draw(); });
  document.body.classList.toggle("one", !roomy());
  addEventListener("pagehide", () => all().forEach((x) => x.view?.actions?.keep?.()));

  // ---- Where the reader was last time ----

  (desk.tabs ?? []).slice(0, roomy() ? 2 : 1).forEach((tabs, n) => tabs.forEach(({ key, name: said, part }) => {
    if (n === 1 && !halves[1]) drops(second(), 1);
    Object.assign(add(key, n), { name: said, part });
  }));
  if (!roomy()) desk.tabs?.[1]?.forEach(({ key, name: said }) => { add(key, 0).name = said; });
  if (halves[1]) show(halves[1].tabs.find((x) => x.key === desk.active?.[1]) ?? halves[1].tabs[0]);
  draw();

  return {
    follow: follow_address,
    open: () => all().filter((x) => x !== home),
    go,
    home(view, said, address) { home.view_name = view; home.name = said; home.mark = { work: "library", mine: "mine", notes: "notes", docs: "docs", settings: "settings" }[view]; home.address = address; shown(); },
    isHome: () => active() === home,
    redress() { all().forEach((x) => x.view?.redress?.()); line(); draw(); },
    /** Texts keep the language they were opened in, so they are opened again in the new one. */
    reopen() { all().forEach((x) => { if (x !== home && x.view) { Promise.resolve(x.view.close()).then(() => { x.view = null; x.el.replaceChildren(); x.el.className = "work-tab"; if (halves[x.group]?.active === x) show(x); }); } }); shown(); },
  };
}
