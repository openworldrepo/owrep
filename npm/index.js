"use strict";

const { spawnSync } = require("node:child_process");
const path = require("node:path");

/** Path of the owr program for this computer. */
function binary() {
  if (process.env.OWREP_BINARY) return process.env.OWREP_BINARY;
  // Windows on ARM runs the x64 build.
  const arch = process.platform === "win32" ? "x64" : process.arch;
  const name = process.platform === "win32" ? "owr.exe" : "owr";
  return path.join(__dirname, "bin", `${process.platform}-${arch}`, name);
}

function run(args) {
  const result = spawnSync(binary(), args, { encoding: "utf8", maxBuffer: 1024 ** 3, windowsHide: true });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(result.stderr.trim().replace(/^error: /, ""));
  return result.stdout;
}

const json = (args) => JSON.parse(run(["--json", ...args]));
const option = (name, value) => (value === undefined || value === null ? [] : [`--${name}=${value}`]);
const filter = (o) => [...option("category", o.category), ...option("region", o.region), ...option("language", o.language), ...option("author", o.author), ...option("source", o.source),
  ...option("title", o.title), ...option("imprint", o.imprint), ...option("century", o.century), ...option("sort", o.sort),
  ...(o.saved ? ["--saved"] : [])];

function search(query = "", options = {}) {
  if (!String(query).trim()) return json(["list", ...filter(options)]);
  return json(["search", ...filter(options), `--limit=${options.limit ?? 1000000}`, "--", String(query)]);
}

function work(key) {
  return json(["show", "--", String(key)]);
}

function sources() {
  return json(["sources"]);
}

function get(key, options = {}) {
  const args = [...option("edition", options.edition), ...option("language", options.language), ...option("output", options.output)];
  return json(["get", ...args, ...(options.force ? ["--force"] : []), "--", String(key)]).path;
}

function exportText(key, format, options = {}) {
  const args = [`--format=${format}`, "--output=-", ...option("edition", options.edition), ...option("language", options.language)];
  if (options.links === false) args.push("--no-links");
  if (options.ids === false) args.push("--no-ids");
  if (options.notes === false) args.push("--no-notes");
  if (options.pages) args.push("--pages");
  return run(["export", ...args, "--", String(key)]);
}

function cite(key, style = "apa", options = {}) {
  const args = [`--style=${style}`, ...option("page", options.page), ...option("number", options.number), ...option("names", options.names), ...option("edition", options.edition)];
  const [{ note, entry }] = json(["cite", ...args, "--", String(key)]);
  return { note, entry };
}

function update() {
  return json(["update"]);
}

module.exports = { search, work, sources, get, exportText, cite, update, binary };
