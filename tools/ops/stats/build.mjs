// One command: fetch fresh data (unless --offline), then build out/stats/mod-manager-stats.html
import { execFileSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../../..");
const raw = join(root, "out/stats/raw"), out = join(root, "out/stats/mod-manager-stats.html");
const run = (script, args = []) => execFileSync(process.execPath, [join(here, script), ...args], { stdio: "inherit" });
if (!process.argv.includes("--offline")) run("fetch.mjs");
run("prep.mjs", [raw, join(here, "tpl.html"), out]);
console.log(out);
