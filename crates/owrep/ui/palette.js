// One field for everything: open tabs, headings of the text, commands, documents and works.
import { h, call, t, ui, icon, plain, report } from "./lib.js";
import { titled } from "./docs.js";
import { hub } from "./hub.js";

export async function palette({ commands, tabs, contents, show, beside }) {
  const dialog = document.getElementById("dialog");
  if (dialog.open) return;
  const field = h("input", { type: "search", placeholder: t.desk.cmd_ph, "aria-label": t.desk.commands, dir: "auto", autocomplete: "off", spellcheck: "false", role: "combobox", "aria-expanded": "true", "aria-controls": "found", oninput: () => find() });
  const list = h("div.found", { id: "found", role: "listbox" });
  let turn = 0;
  let now = 0;
  const go = (address) => hub.open(address, { beside });
  const docs = await call("docs").catch(() => []);
  const line = (mark, name, more, act, keys) => ({ mark, name, more, act, keys });

  function choose(i) {
    const all = list.querySelectorAll("button");
    if (!all.length) return;
    now = (i + all.length) % all.length;
    all.forEach((b, n) => b.setAttribute("aria-selected", String(n === now)));
    all[now].scrollIntoView({ block: "nearest" });
  }
  function draw(groups) {
    list.replaceChildren(...groups.filter(([, lines]) => lines.length).flatMap(([title, lines]) => [h("h3", {}, title),
      ...lines.map((l) => h("button", { type: "button", role: "option", onclick: () => { dialog.close(); Promise.resolve(l.act()).catch(report); } }, icon(l.mark),
        h("span", { dir: "auto" }, l.name, l.more ? h("small", { dir: "auto" }, l.more) : null), l.keys ? h("kbd", { dir: "ltr" }, l.keys) : null))]));
    choose(0);
  }
  async function find() {
    const mine = ++turn;
    const words = field.value.trim();
    const wanted = plain(words).split(/\s+/).filter(Boolean);
    const fits = (...said) => { const all = plain(said.filter(Boolean).join(" ")); return wanted.every((w) => all.includes(w)); };
    const own = [
      [t.desk.tabs, tabs().filter((x) => fits(x.name)).map((x) => line(x.mark, x.name, x.more, x.act))],
      [t.desk.commands, commands().filter((c) => fits(c.name)).map((c) => line(c.mark, c.name, "", c.act, c.keys))],
      [t.contents, words ? contents().filter((c) => fits(c.text)).slice(0, 6).map((c) => line("contents", c.text, "", () => show(c.at))) : []],
      [t.desk.docs, docs.filter((d) => fits(d.title, words ? d.start : "")).slice(0, words ? 6 : 3).map((d) => line("docs", titled(d), "", () => go(`#/d/${d.id}`)))],
    ];
    draw(own);
    if (!words) return;
    await new Promise((done) => setTimeout(done, 140));
    if (mine !== turn) return;
    const number = words.toLowerCase().match(/^(?:owr-?)?0*(\d{1,6})(?:\.([a-z]+\.\d+))?$/);
    const query = { text: number ? `owr-${number[1]}` : words };
    const { rows } = await call("works", { query, from: 0, count: 8, ui }).catch(() => ({ rows: [] }));
    const works = rows.map((w) => line("library", w.title, [w.author, w.id].filter(Boolean).join(t.comma), () => go(beside ? `#/r/${w.id}/0` : `#/w/${w.id}`)));
    if (number?.[2] && rows[0]) {
      const work = await call("work", { id: rows[0].id, ui }).catch(() => null);
      const e = work?.editions_list.find((x) => x.id === `${work.id}.${number[2]}`);
      if (e) works.unshift(line("text", e.id, `${t.read}: ${work.title}`, () => go(`#/r/${work.id}/${e.index}`)));
    }
    if (mine !== turn) return;
    // An ID means the work and nothing else.
    draw(number ? [[t.lib, works], ...own] : [...own.slice(0, 1), [t.lib, works], ...own.slice(1)]);
  }
  dialog.replaceChildren(h("form.palette", { onsubmit: (e) => { e.preventDefault(); list.querySelectorAll("button")[now]?.click(); }, onkeydown: (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); choose(now + 1); }
    if (e.key === "ArrowUp") { e.preventDefault(); choose(now - 1); }
  } }, h("label.search", {}, icon("search"), field), list));
  dialog.classList.add("top");
  dialog.addEventListener("close", () => dialog.classList.remove("top"), { once: true });
  dialog.showModal();
  field.focus();
  find();
}
