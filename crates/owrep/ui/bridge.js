// How the page talks to the program: inside the installed app, or served by `owr app` to a browser.
const tauri = window.__TAURI__;

let key;
if (!tauri) {
  const address = new URL(location);
  key = address.searchParams.get("key") ?? sessionStorage.getItem("key");
  sessionStorage.setItem("key", key);
  address.searchParams.delete("key");
  history.replaceState(null, "", address);
  stay();
}

/** Tells the program that the window is still open. */
async function stay() {
  try {
    const { body } = await fetch("alive", { headers: { "X-Owrep-Key": key } });
    const reader = body.getReader();
    while (!(await reader.read()).done);
  } catch {
    // The program has ended; the page says so at the next command.
  }
}

async function ask(command, args, progress) {
  let response;
  try {
    response = await fetch(`call/${command}`, { method: "POST", headers: { "X-Owrep-Key": key }, body: JSON.stringify(args) });
  } catch {
    throw "failed";
  }
  if (!response.ok) throw "failed";
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = "";
  for (;;) {
    const { done, value } = await reader.read();
    if (done) throw "failed";
    const lines = (rest + value).split("\n");
    rest = lines.pop();
    for (const line of lines) {
      const said = JSON.parse(line);
      if ("error" in said) throw said.error;
      if ("ok" in said) return said.ok;
      progress?.(said.done);
    }
  }
}

/** Calls the program. `progress` gets the bytes downloaded so far. */
export function call(command, args = {}, progress) {
  if (!tauri) return ask(command, args, progress);
  const on = new tauri.core.Channel();
  if (progress) on.onmessage = progress;
  return tauri.core.invoke("call", { command, args, on });
}

/** Converts a text and saves it. `false` if the reader chose no place for it. */
export async function save(args, progress) {
  if (tauri) {
    const on = new tauri.core.Channel();
    on.onmessage = progress;
    return tauri.core.invoke("export", { args, on });
  }
  const link = document.createElement("a");
  link.href = await ask("export", args, progress);
  link.download = "";
  link.click();
  return true;
}

export const visit = (url) => (tauri ? tauri.opener.openUrl(url) : ask("visit", { url }));
