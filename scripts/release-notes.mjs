// Genera las notas de una release a partir de CHANGELOG.md.
// Uso: node scripts/release-notes.mjs [versión]  (por defecto, la de tauri.conf.json)
import { readFileSync } from "node:fs";

const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const version = process.argv[2] ?? conf.version;
const repo = "davamudev/streamfab-limiter";

const lines = readFileSync("CHANGELOG.md", "utf8").split(/\r?\n/);
const start = lines.findIndex((l) => l.startsWith(`## [${version}]`));
if (start === -1) {
  console.error(`CHANGELOG.md no tiene sección para la versión ${version}`);
  process.exit(1);
}
let end = lines.findIndex((l, i) => i > start && /^## \[|^\[[^\]]+\]: /.test(l));
if (end === -1) end = lines.length;
const body = lines.slice(start + 1, end).join("\n").trim();

const prev = lines.slice(end).find((l) => l.startsWith("## ["))?.match(/^## \[([^\]]+)\]/)?.[1];
const compare = prev
  ? `\n\n**Full changelog:** https://github.com/${repo}/compare/v${prev}...v${version}`
  : "";

const asset = `StreamFab.Limiter_${version}_x64-setup.exe`;
console.log(`${body}

## Installation

1. Download **${asset}** from the assets below.
2. If a previous version is running, close it with **Exit** from the tray icon.
3. Run the installer and accept the administrator prompt.

Requires Windows 10 or 11 (x64). Administrator rights are needed for the WinDivert driver.${compare}`);
