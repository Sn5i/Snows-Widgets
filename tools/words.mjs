// Keeps the translation word list up to date.
//
//   node tools/words.mjs            update the list + the app's copy (run before every build)
//
// 1. Collects every UI text in src/ (tools/extract-words.mjs).
// 2. Merges it into Snow's Excel list (Snow's Widgets\Translations\Snow's Widgets - words.csv):
//    Snow's Arabic is never overwritten; new texts are added (Arabic from tools/arabic-draft.json the
//    first time, else empty = English in the app); texts the app no longer uses are marked "(not used)".
// 3. Copies the list into src/i18n/words.csv, which the app reads.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const listFile =
  process.env.SNOW_WORDS ?? path.resolve(repo, "..", "..", "Translations", "Snow's Widgets - words.csv");
const appCopy = path.join(repo, "src", "i18n", "words.csv");
const HEADER = ["English", "Arabic", "Where it shows"];

/** Minimal CSV (Excel style): quotes around fields with , " or new lines; "" inside quotes. */
export function parseCsv(text) {
  const rows = [];
  let row = [], field = "", quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') { field += '"'; i++; }
      else if (c === '"') quoted = false;
      else field += c;
    } else if (c === '"') quoted = true;
    else if (c === ",") { row.push(field); field = ""; }
    else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      row.push(field); rows.push(row); row = []; field = "";
    } else field += c;
  }
  if (field || row.length) { row.push(field); rows.push(row); }
  return rows.filter((r) => r.some((f) => f.trim()));
}
const cell = (v) => (/[",\r\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);
const toCsv = (rows) => rows.map((r) => r.map(cell).join(",")).join("\r\n") + "\r\n";

const words = JSON.parse(execFileSync(process.execPath, [path.join(repo, "tools", "extract-words.mjs")], { encoding: "utf8" }));
const draftFile = path.join(repo, "tools", "arabic-draft.json");
const draft = fs.existsSync(draftFile) ? JSON.parse(fs.readFileSync(draftFile, "utf8")) : {};

const existing = new Map();
if (fs.existsSync(listFile)) {
  const rows = parseCsv(fs.readFileSync(listFile, "utf8").replace(/^﻿/, ""));
  for (const r of rows.slice(1)) if (r[0]) existing.set(r[0], { ar: r[1] ?? "", where: r[2] ?? "" });
}

/** "widgets/recorder/VideoOutput.tsx:12" -> "Clipping · widgets/recorder/VideoOutput.tsx:12" */
const AREAS = [
  ["chat/", "Snow's Chat"], ["widgets/chat", "Snow's Chat"], ["hub/settings", "Settings"],
  ["hub/Clips", "Clips library"], ["hub/TrimBar", "Clips library"], ["hub/", "Home page"],
  ["widgets/recorder", "Clipping"], ["widgets/folder", "App Folder"], ["widgets/metrics", "Metrics"],
  ["widgets/ram", "RAM Optimizer"], ["widgets/running", "Running apps"], ["widgets/twitch", "Twitch"],
  ["widgets/obs", "OBS"], ["widgets/common", "All widgets"], ["popup/", "Start Companion"], ["lib/", "Themes"],
];
const area = (where) => {
  const a = AREAS.find(([prefix]) => where.startsWith(prefix));
  return a ? `${a[1]} · ${where}` : where;
};
const now = new Set(words.map((w) => w.text));
const rows = [HEADER];
let added = 0;
for (const w of words) {
  const old = existing.get(w.text);
  if (!old) added++;
  // An empty Arabic cell takes the draft too (a text added before its draft existed).
  rows.push([w.text, old?.ar?.trim() ? old.ar : (draft[w.text] ?? old?.ar ?? ""), area(w.where)]);
}
let unused = 0;
for (const [en, v] of existing) {
  if (now.has(en)) continue;
  unused++;
  rows.push([en, v.ar, "(not used)"]);
}

fs.mkdirSync(path.dirname(listFile), { recursive: true });
fs.mkdirSync(path.dirname(appCopy), { recursive: true });
const csv = toCsv(rows);
try {
  fs.writeFileSync(listFile, "﻿" + csv, "utf8"); // BOM: Excel shows Arabic correctly
} catch (e) {
  // Excel keeps the file locked while it's open: build with the merged list, update the file next time.
  console.warn(`Word list is open in another program (${e.code}); it will be updated next build.`);
}
fs.writeFileSync(appCopy, csv, "utf8");
const filled = rows.slice(1).filter((r) => r[1]).length;
console.log(`Word list: ${rows.length - 1} texts (${added} new, ${unused} not used), ${filled} with Arabic.`);
console.log(`  ${listFile}`);
