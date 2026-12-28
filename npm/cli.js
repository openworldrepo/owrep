#!/usr/bin/env node
"use strict";

const { spawnSync } = require("node:child_process");
const { binary } = require("./index.js");

const result = spawnSync(binary(), process.argv.slice(2), { stdio: "inherit" });
if (result.error) {
  const missing = result.error.code === "ENOENT";
  console.error(missing ? `error: owrep has no build for ${process.platform}-${process.arch}` : `error: ${result.error.message}`);
}
process.exitCode = result.status ?? 1;
