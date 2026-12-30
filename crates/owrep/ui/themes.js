// The looks of the app. Their colors are in app.css, under the same names.
import { h, t } from "./lib.js";

export const THEMES = ["auto", "light", "parchment", "emerald", "lilac", "dark", "forest", "black", "contrast"];
const night = matchMedia("(prefers-color-scheme:dark)");

export function wear(theme) {
  document.documentElement.dataset.theme = theme === "auto" ? (night.matches ? "dark" : "light") : theme;
}
export const follow = (theme) => night.addEventListener("change", () => wear(theme()));

/** Every theme as a small window in its own colors. */
export const themes = (now, choose) => h("div.themes", { role: "group", "aria-label": t.theme }, THEMES.map((id) =>
  h("button", { type: "button", "aria-pressed": String(now === id), onclick: () => choose(id) },
    h("i", { "aria-hidden": "true", "data-theme": id === "auto" ? "light" : id, class: id === "auto" ? "halves" : null }, h("b"), h("s", {}, h("u"), h("u"), h("u"))),
    h("span", {}, id === "auto" ? t.t_auto : t.looks[id]))));

export function theming({ state, save, dress }) {
  const dialog = document.getElementById("dialog");
  const draw = () => dialog.replaceChildren(h("form.wide", { method: "dialog" }, h("h2", {}, t.theme),
    themes(state.theme, (id) => { state.theme = id; save(); dress(); draw(); }), h("div.actions", {}, h("button.main", {}, t.close))));
  draw();
  dialog.showModal();
}
