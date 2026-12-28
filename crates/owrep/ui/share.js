// The lasting address of a work: shown, copied and passed on.
import { h, button, t, icon, report, toast } from "./lib.js";
import { visit } from "./bridge.js";

const HOME = "https://openworldrepo.com/";

export const address = (work) => HOME + work.id;

const named = (work) => `${[work.title, work.author].filter(Boolean).join(t.comma)}\n${address(work)}`;

/** `from` is the button in a dialog, which covers the usual message and so says it itself. */
export async function copy(text, from) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // Some windows do not let a page use the clipboard, but still copy what is selected.
    const field = h("textarea", { value: text, readonly: true, style: { position: "fixed", opacity: "0" } });
    const place = document.querySelector("dialog[open]") ?? document.body;
    const before = document.activeElement;
    place.append(field);
    field.select();
    const done = document.execCommand("copy");
    field.remove();
    before?.focus();
    if (!done) return report("failed");
  }
  if (!from) return toast(t.share.copied);
  const [mark, label] = from.children;
  const before = label.dataset.name ?? label.textContent;
  label.dataset.name = before;
  label.textContent = t.share.copied;
  mark.replaceWith(icon("check"));
  clearTimeout(from.back);
  from.back = setTimeout(() => {
    label.textContent = before;
    from.firstElementChild.replaceWith(icon("copy"));
  }, 2000);
}

/** The address of a work in a line, with the ways to take it along. */
export function lasting(work, place) {
  const url = address(work);
  return h(`div.lasting.${place}`, {},
    h("span", {}, t.share.link),
    h("a", { href: url, dir: "ltr" }, url.replace(/^https:\/\/(www\.)?/, "")),
    button("open", t.share.open, () => Promise.resolve(visit(url)).catch(report)),
    button("copy", t.share.copy, () => copy(url)),
    button("share", t.share.share, () => sharing(work)));
}

export function sharing(work) {
  const url = address(work);
  const dialog = document.getElementById("dialog");
  const text = named(work);
  const way = (label, action, name) => h("button.plain", { type: "button", onclick: action }, name ? icon(name) : null, h("span", {}, label));
  const send = (target) => () => Promise.resolve(visit(target)).catch(report);
  const system = async () => {
    try {
      await navigator.share({ title: work.title, text: [work.title, work.author].filter(Boolean).join(t.comma), url });
    } catch (error) {
      if (error.name !== "AbortError") report("failed");
    }
  };
  dialog.replaceChildren(h("form", { method: "dialog" },
    h("h2", {}, t.share.share),
    h("p", { dir: "auto" }, work.title),
    h("div.address", { dir: "ltr" }, url),
    h("div.ways", { "aria-live": "polite" },
      way(t.share.open, send(url), "open"),
      way(t.share.copy, (e) => copy(url, e.currentTarget), "copy"),
      way(t.share.named, (e) => copy(text, e.currentTarget), "copy"),
      way("WhatsApp", send(`https://wa.me/?text=${encodeURIComponent(text)}`)),
      way("Telegram", send(`https://t.me/share/url?url=${encodeURIComponent(url)}&text=${encodeURIComponent(text.split("\n")[0])}`)),
      way("X", send(`https://x.com/intent/post?text=${encodeURIComponent(text)}`)),
      navigator.share ? way(t.share.others, system, "share") : null),
    h("div.actions", {}, h("button.plain", {}, t.close))));
  dialog.showModal();
}
