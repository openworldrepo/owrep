#!/usr/bin/env node
"use strict";

const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const { binary } = require("./index.js");
const { version } = require("./package.json");

const NAME = "owrep";
/** The program says so when `owr upgrade` found a newer version. It has ended by then, so Windows lets npm replace it. */
const GO_ON = 75;
const ENV = { ...process.env, OWREP_NPM: "1" };
/** This package where it was installed, for pnpm keeps the files themselves in a store of its own. */
const HERE = (() => {
  const started = path.resolve(process.argv[1]);
  const own = path.basename(started) === "cli.js" ? path.dirname(started) : __dirname;
  const [top, inside] = own.split(`${path.sep}.pnpm${path.sep}`);
  if (!inside) return own;
  return path.join(path.basename(top) === "node_modules" ? top : path.join(top, "node_modules"), NAME);
})();

/** The command that upgrades this copy, and the folder to run it in. */
function upgrading(latest) {
  const modules = path.dirname(HERE);
  const place = modules.split(path.sep).join("/");
  const has = (part) => `${place}/`.toLowerCase().includes(part);
  const pnpm = fs.existsSync(path.join(modules, ".modules.yaml"));
  if (has("/_npx/") || (pnpm && has("/dlx"))) return null;
  if (pnpm && has("/global/")) return { command: `pnpm add -g ${latest}` };
  if (has("/yarn/") && has("/global/")) return { command: `yarn global add ${latest}` };
  if (has("/.bun/install/global/")) return { command: `bun add -g ${latest}` };
  const project = place.split("/node_modules")[0];
  if (fs.existsSync(path.join(project, "package.json"))) {
    const tool = pnpm ? "pnpm add" : "npm install";
    return { command: `${tool} ${latest}`, folder: project };
  }
  // The same place again, whichever Node this npm belongs to.
  const prefix = process.platform === "win32" ? project : path.dirname(project);
  return { command: `npm install -g --prefix "${prefix}" ${latest}` };
}

/** The version that starts from now on. */
function installed() {
  try {
    return JSON.parse(fs.readFileSync(path.join(HERE, "package.json"), "utf8")).version;
  } catch {
    return version;
  }
}

function upgrade(quiet) {
  // By its number, as some tools take an older version for the latest one while it is new.
  const found = spawnSync(binary(), ["--json", "upgrade", "--check"], { encoding: "utf8", env: ENV });
  const how = upgrading(`${NAME}@${JSON.parse(found.stdout || "{}").latest || "latest"}`);
  if (!how) {
    console.error(`error: this copy is not kept, so there is nothing to upgrade: npx ${NAME}@latest`);
    return 1;
  }
  if (!quiet) console.log(`Running ${how.command}`);
  const done = spawnSync(how.command, { shell: true, cwd: how.folder, stdio: ["inherit", quiet ? "ignore" : "inherit", "inherit"] });
  if (done.status !== 0) {
    console.error(`error: the new version was not installed. Close the app if it is open, or run it yourself: ${how.command}`);
    return 1;
  }
  const said = installed();
  if (said === version) {
    console.error(`error: owrep is still ${said}. Run it yourself: ${how.command}`);
    return 1;
  }
  console.log(quiet ? JSON.stringify({ installed: said, upgraded: true, installer: "npm", command: how.command }) : `owrep is now ${said}`);
  return 0;
}

const args = process.argv.slice(2);
const result = spawnSync(binary(), args, { stdio: "inherit", env: ENV });
if (result.error) {
  const missing = result.error.code === "ENOENT";
  console.error(missing ? `error: owrep has no build for ${process.platform}-${process.arch}` : `error: ${result.error.message}`);
}
process.exitCode = result.status === GO_ON && args.includes("upgrade") ? upgrade(args.includes("--json")) : result.status ?? 1;
