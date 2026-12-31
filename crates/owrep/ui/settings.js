// The settings: a list of topics at the side, one topic at a time beside it.
import { save as saveFile } from "./bridge.js";
import { THEMES, themes } from "./themes.js";
import { h, icon, call, t, ui, speak, MENU, dressText, languageName, megabytes, number, report, toast, FACES, LINES, SCALES, SIZES, WIDTHS } from "./lib.js";

export const FIRST = {
  language: null, theme: "auto", scale: 1, start: "library", opens: "shelves",
  size: 1, lines: 1, width: 1, face: "alegreya", paper: "auto", justify: false, pages: true,
  export: { format: "txt", links: true, ids: true, pages: false, notes: true }, cite: null,
  // The workspace: open tabs, the width of its parts, and what is shown of them.
  desk: { side: true, facts: true, side_w: 300, facts_w: 300, split: 0.5, together: false, paper: "docx", tabs: [], active: [] },
};

/** What a saved state or a backup holds, without anything this program does not know. */
export function known(saved) {
  const state = { ...FIRST, desk: { ...FIRST.desk }, favourites: [], recent: [] };
  if (!saved || typeof saved !== "object") return state;
  const among = (key, values) => { if (values.includes(saved[key])) state[key] = saved[key]; };
  const flag = (key) => { if (typeof saved[key] === "boolean") state[key] = saved[key]; };
  if (saved.language in MENU) state.language = saved.language;
  among("theme", THEMES);
  among("cite", ["apa", "chicago", "mla", "isnad", "bibtex", "ris"]);
  among("start", ["library", "mine", "last"]);
  among("opens", ["shelves", "list"]);
  among("paper", ["auto", "white", "cream", "night"]);
  among("face", Object.keys(FACES));
  for (const [key, steps] of [["scale", SCALES], ["size", SIZES], ["lines", LINES], ["width", WIDTHS]]) among(key, [...steps.keys()]);
  ["justify", "pages"].forEach(flag);
  const out = saved.export ?? {};
  state.export = { format: ["txt", "md", "json", "csv"].includes(out.format) ? out.format : "txt", links: out.links !== false, ids: out.ids !== false, pages: out.pages === true, notes: out.notes !== false };
  const desk = saved.desk ?? {};
  for (const key of ["side", "facts", "together"]) if (typeof desk[key] === "boolean") state.desk[key] = desk[key];
  for (const [key, least, most] of [["side_w", 220, 560], ["facts_w", 220, 560], ["split", 0.22, 0.78]]) if (desk[key] >= least && desk[key] <= most) state.desk[key] = desk[key];
  if (["docx", "pdf", "html", "md"].includes(desk.paper)) state.desk.paper = desk.paper;
  if (Array.isArray(desk.tabs)) state.desk.tabs = desk.tabs.slice(0, 2).map((g) => (Array.isArray(g) ? g.filter((x) => /^[rdc]\/./.test(x?.key)).map((x) => ({ key: x.key, name: String(x.name ?? ""), part: typeof x.part === "string" ? x.part : undefined })) : []));
  if (Array.isArray(desk.active)) state.desk.active = desk.active.map(String);
  if (Array.isArray(saved.favourites)) state.favourites = saved.favourites.filter((f) => typeof f === "string");
  if (Array.isArray(saved.recent)) state.recent = saved.recent.filter((r) => typeof r?.id === "string" && Number.isInteger(r.edition) && Number.isInteger(r.at) && Number.isInteger(r.of));
  return state;
}

/** Asks before something is lost. */
export function sure(question, label) {
  const dialog = document.getElementById("dialog");
  return new Promise((done) => {
    let yes = false;
    dialog.replaceChildren(h("form", { onsubmit: (e) => { e.preventDefault(); yes = true; dialog.close(); } },
      h("p", {}, question),
      h("div.actions", {}, h("button.main", { type: "submit" }, label), h("button.plain", { type: "button", onclick: () => dialog.close() }, t.cancel))));
    dialog.addEventListener("close", () => done(yes), { once: true });
    dialog.showModal();
  });
}

let ids = 0;
/** One setting: its name, a word about it, and what changes it. */
function line(name, about, control) {
  const id = `s${++ids}`;
  if (control?.matches?.("input, select")) control.setAttribute("aria-labelledby", id);
  else if (control?.matches?.("[role=group]")) control.setAttribute("aria-labelledby", id);
  return h("div.line-set", {}, h("div", {}, h("strong", { id }, name), about ? h("p", {}, about) : null), control);
}

export function settings(section, topic, { state, info, save, refresh }) {
  const s = t.set;
  const topics = [
    ["look", t.theme, "sun"], ["read", s.read, "text"], ["language", t.language, "globe"], ["export", t.export, "out"], ["store", s.store, "disk"],
    ...(info.mobile ? [] : [["short", s.short, "link"], ["keys", s.keys, "keys"]]), ["about", s.about, "info"],
  ];
  if (!topics.some(([id]) => id === topic)) topic = "look";
  const again = () => settings(section, topic, { state, info, save, refresh });

  const set = (key, value) => { state[key] = value; save(); refresh("dress"); };
  const pick = (key, options, after = again) => h("div.segments", { role: "group" }, options.map(([value, label]) =>
    h("button", { type: "button", "aria-pressed": String(state[key] === value), onclick: () => { set(key, value); after(); } }, label)));
  const toggle = (on, change) => h("input.toggle", { type: "checkbox", role: "switch", checked: on, onchange: (e) => change(e.target.checked, e.target) });
  const slide = (key, steps, tell) => {
    const said = h("output", {}, tell(steps[state[key]]));
    const range = h("input", { type: "range", min: 0, max: steps.length - 1, step: 1, value: state[key], oninput: () => { set(key, Number(range.value)); said.textContent = tell(steps[state[key]]); look(); } });
    const box = h("div.slide", { role: "group" }, range, said);
    return box;
  };
  const percent = (n) => `${number(Math.round(n * 100))}%`;
  const act = (label, onclick, kind = "plain") => h(`button.${kind}`, { type: "button", onclick: async (e) => {
    e.currentTarget.disabled = true;
    try {
      await onclick();
    } catch (error) {
      report(error);
    }
    e.target.closest("button").disabled = false;
  } }, label);

  // How a text will look, shown while it is being set.
  const sheet = h("div.sample", {},
    h("p", { lang: "grc" }, "μῆνιν ἄειδε θεὰ Πηληϊάδεω Ἀχιλῆος"),
    h("p", { dir: "auto" }, t.sayings[1][0]),
    h("p.by", { dir: "auto" }, t.sayings[1][1]));
  const look = () => dressText(sheet, state);

  const views = {
    look: () => [
      themes(state.theme, (id) => { set("theme", id); again(); }),
      h("div.group", {},
        line(s.scale, null, slide("scale", SCALES, percent)),
        line(s.start, null, h("select", { onchange: (e) => set("start", e.target.value) }, [["library", t.lib], ["mine", t.mine], ["last", s.start_last]].map(([v, n]) => h("option", { value: v, selected: v === state.start }, n)))),
        line(t.lib, null, pick("opens", [["shelves", t.v_shelf], ["list", t.v_list]], () => { refresh("opens"); again(); }))),
      h("div.end-set", {}, act(s.reset, async () => {
        if (!(await sure(s.reset_q, s.reset))) return;
        Object.assign(state, FIRST, { export: { ...FIRST.export }, desk: { ...FIRST.desk, tabs: state.desk.tabs, active: state.desk.active }, language: state.language });
        save();
        refresh("dress");
        refresh("library");
        again();
      })),
    ],
    read: () => [
      sheet,
      h("div.group", {},
        line(t.size, null, slide("size", SIZES, percent)),
        line(s.lines, null, slide("lines", LINES, percent)),
        line(s.width, null, slide("width", WIDTHS, percent)),
        line(s.face, null, h("div.faces", { role: "group" }, Object.entries(FACES).map(([id, family]) =>
          h("button", { type: "button", "aria-pressed": String(state.face === id), onclick: () => { set("face", id); again(); } }, h("span", { dir: "ltr", style: { "font-family": family } }, "Ἰλιάς Qq"), h("small", { dir: "ltr" }, family))))),
        line(s.paper, null, h("div.papers", { role: "group" }, [["auto", s.p_auto], ["white", s.p_white], ["cream", s.p_cream], ["night", s.p_night]].map(([id, label]) =>
          h("button", { type: "button", "data-paper": id, "aria-pressed": String(state.paper === id), onclick: () => { set("paper", id); again(); } }, h("i", { "aria-hidden": "true" }, "Ω"), h("span", {}, label))))),
        line(s.justify, null, toggle(state.justify, (on) => { set("justify", on); look(); })),
        line(s.pages, null, toggle(state.pages, (on) => set("pages", on)))),
    ],
    language: () => [h("div.tongues", { dir: "ltr" }, Object.entries(MENU).map(([id, name]) =>
      h("button", { type: "button", lang: id, "aria-pressed": String(id === ui), onclick: async () => { state.language = id; save(); await speak(id); refresh("names"); await refresh("library"); again(); refresh("words"); } }, h("bdi", {}, name), h("small", { lang: ui }, languageName(id)))))],
    export: () => {
      const change = (key, value) => { state.export = { ...state.export, [key]: value }; save(); };
      return [h("p.lead", {}, s.exp_d), h("div.group", {},
        line(t.export, null, h("div.segments", { role: "group" }, ["txt", "md", "json", "csv"].map((f) => h("button", { type: "button", dir: "ltr", "aria-pressed": String(state.export.format === f), onclick: () => { change("format", f); again(); } }, f)))),
        line(t.o_pages, null, toggle(state.export.pages, (on) => change("pages", on))),
        line(t.o_notes, null, toggle(state.export.notes, (on) => change("notes", on))),
        line(t.o_links, null, toggle(state.export.links, (on) => change("links", on))),
        line(t.o_ids, null, toggle(state.export.ids, (on) => change("ids", on))))];
    },
    store: () => {
      const room = h("p", {}, "…");
      const wipe = act(s.clear, async () => {
        if (await sure(s.clear_q, s.clear)) { await call("clear"); again(); }
      });
      call("shelf").then((kept) => {
        room.textContent = kept.editions.length ? `${megabytes(kept.bytes)} (${number(kept.editions.length)})` : number(0);
        wipe.disabled = !kept.editions.length;
      }).catch(report);
      const texts = line(s.texts, null, wipe);
      texts.firstChild.append(room);
      const folder = line(s.folder, null, act(s.folder_open, () => call("folder")));
      folder.firstChild.append(h("p.path", { dir: "ltr" }, info.folder));
      const file = h("input", { type: "file", accept: ".json,application/json", hidden: true, onchange: async () => {
        try {
          const saved = JSON.parse(await file.files[0].text());
          if (!Array.isArray(saved?.favourites) || !Array.isArray(saved.recent)) throw 0;
          await call("save_state", { state: known(saved) });
          if (Array.isArray(saved.documents)) await call("docs_load", { docs: saved.documents });
          if (Array.isArray(saved.notes)) await call("notes_load", { notes: saved.notes });
          location.replace("#/settings/store");
          location.reload();
        } catch {
          toast(s.backup_bad);
        }
        file.value = "";
      } });
      const catalog = line(s.catalog, `Open World Repo ${info.catalog} (${number(info.works)})`, act(s.cat_check, async () => {
        const { updated, version } = await call("update");
        toast(updated ? s.cat_new.replace("{v}", version) : s.cat_same);
        if (updated) { await refresh("catalog"); again(); }
      }));
      return [
        h("div.group", {}, texts, info.mobile ? null : folder, catalog),
        h("div.group", {},
          line(s.history, s.history_d, act(s.history_clear, async () => {
            if (await sure(s.history_q, s.history_clear)) { state.recent = []; save(); refresh("library"); }
          })),
          line(s.backup, s.backup_d, h("div.pair", {}, act(s.backup_save, async () => {
            await call("save_state", { state });
            if (await saveFile({ backup: true }, () => {})) toast(t.saved);
          }), act(s.backup_load, () => file.click()), file))),
      ];
    },
    short: () => {
      const box = h("div.group");
      const draw = (there) => box.replaceChildren(...[["desktop", s.sc_desktop], ["menu", s.sc_menu]].filter(([place]) => there[place] !== null).map(([place, name]) =>
        line(name, null, toggle(there[place], async (on, input) => {
          input.disabled = true;
          try {
            draw(await call("shortcut", { place, on }));
            toast(on ? s.sc_made : s.sc_gone);
          } catch (error) {
            input.checked = !on;
            input.disabled = false;
            report(error);
          }
        }))));
      call("shortcuts").then(draw).catch(report);
      return [h("p.lead", {}, s.sc_d), box];
    },
    keys: () => {
      const command = /Mac|iPhone|iPad/.test(navigator.userAgent) ? "⌘" : "Ctrl";
      return [h("dl.keys", {}, [[[command, "K"], t.desk.commands], [["/"], s.k_search], [[command, "F"], t.find], [["Enter"], t.next], [["Alt", "N"], t.desk.new], [["Alt", "S"], t.desk.beside], [["Alt", "W"], t.close], [["Alt", "1…9"], t.desk.tabs], [["Alt", "C"], t.contents], [["Alt", "I"], t.desk.info], [[command, "Alt", "F"], t.pen.note], [[command, "Alt", "C"], t.pen.source], [[command, "Alt", "1…3"], t.pen.heading.replace("{n}", "1…3")]].map(([keys, what]) =>
        h("div", {}, h("dt", { dir: "ltr" }, keys.map((k) => h("kbd", {}, k))), h("dd", {}, what))))];
    },
    about: () => [
      h("div.mark", {}, h("img", { src: "icon.svg", alt: "", width: 72, height: 72 }), h("div", {}, h("strong", {}, "owrep ", h("small", {}, info.version)), h("a", { href: "https://openworldrepo.com" }, "openworldrepo.com"), h("a", { href: "https://github.com/openworldrepo/owrep" }, "GitHub"))),
      ...t.about.map((p) => h("p", {}, p)), h("p", {}, t.lic),
      h("details.archives", {}, h("summary", {}, t.archives), h("div.group.sources", {}, [...info.sources].sort((a, b) => a.name.localeCompare(b.name)).map((x) => h("div.line-set", {}, h("div", {}, h("a", { href: x.url }, x.name), x.license ? h("p", {}, x.license) : null), h("span", {}, number(x.editions)))))),
      h("p.dua", {}, t.dua),
    ],
  };

  const title = topics.find(([id]) => id === topic)[1];
  section.replaceChildren(
    h("header.head", {}, h("div.strip", { "aria-hidden": "true" }), h("h1", {}, t.settings)),
    h("div.body.set", {},
      h("nav.topics", { "aria-label": t.settings }, topics.map(([id, name, sign]) => h("a", { href: `#/settings/${id}`, "aria-current": id === topic ? "page" : null }, icon(sign), h("span", {}, name)))),
      h("section.topic", { "data-topic": topic }, h("h2", {}, title), topic === "look" ? h("p.lead", {}, s.theme_d) : null, views[topic]())));
  look();
  section.querySelector(".topics [aria-current]")?.scrollIntoView({ block: "nearest", inline: "center" });
}
