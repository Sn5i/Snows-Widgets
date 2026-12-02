// Collects every piece of UI text in src/ for the translation list.
//   node tools/extract-words.mjs  ->  prints JSON [{ text, where }]
// Finds: JSX text, string props (title, label, hint, placeholder, aria-label, description, ...),
// and template strings in those places ("Freed {0} MB"). Text with no letters is skipped.
import ts from "typescript";
import fs from "node:fs";
import path from "node:path";

import { fileURLToPath } from "node:url";
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const PROPS = new Set([
  "title", "label", "hint", "placeholder", "aria-label", "description", "defaultName", "editLabel",
  "yes", "detail", "text", "alt",
]);
const SKIP_DIRS = ["preview", "i18n"];
const out = new Map();

const ENTITIES = { "&apos;": "'", "&quot;": '"', "&amp;": "&", "&lt;": "<", "&gt;": ">", "&nbsp;": " " };

function add(text, file, line) {
  const t = text
    .replace(/&(apos|quot|amp|lt|gt|nbsp);/g, (m) => ENTITIES[m])
    .replace(/\s+/g, " ")
    .trim();
  if (!t || !/[A-Za-z]{2,}/.test(t) || t.length > 400) return;
  if (/^[\w.-]+\.(tsx?|css|json|png|svg)$/.test(t) || /^(https?:|#|\/)/.test(t)) return;
  if (/^[a-z]+([A-Z][a-z]+)+$/.test(t) || /^[a-z0-9_.:-]+$/.test(t)) return; // ids, keys, css classes
  const where = `${path.relative(path.join(root, "src"), file).replace(/\\/g, "/")}:${line}`;
  if (!out.has(t)) out.set(t, where);
}

function template(node) {
  // `Freed ${mb} MB` -> "Freed {0} MB"
  let s = node.head.text;
  node.templateSpans.forEach((span, i) => (s += `{${i}}${span.literal.text}`));
  return s;
}

/** A string that is UI text, not code (CSS classes, ids, event names, paths…). */
function looksLikeUi(t) {
  if (!/[A-Za-z]{2,}/.test(t)) return false;
  const tokens = t.trim().split(/\s+/);
  const classLike =
    !/[A-Z]/.test(t) &&
    tokens.every((x) => /^[!-]?[a-z0-9][a-z0-9:/\-.\[\]#%()_,]*$/.test(x)) &&
    tokens.some((x) => /[-:/\[\d]/.test(x));
  if (classLike) return false;
  if (/^[a-z]+(_[a-z]+)+$/.test(t)) return false; // snake_case commands
  if (/^M\d/.test(t) || /^(var|rgba?|calc|hsla?)\(/.test(t) || /^\(/.test(t) || /^\d/.test(t)) return false; // svg / css
  if (!/\s/.test(t) && /:/.test(t) && !/^[A-Z]/.test(t)) return false; // keys like "{0}:mute:{1}"
  if (/^(CAP|PASS|NICK|JOIN|PONG|PRIVMSG|@reply)/.test(t) || /PRIVMSG/.test(t)) return false; // chat protocol
  if (/^[a-z]+(, [a-z]+)+$/.test(t)) return false; // CSS selectors
  if (/^(https?:|wss?:|\.|\/|[a-z]+:\/\/)/.test(t) || /\.(tsx?|css|json|png|svg|exe|mp4)$/.test(t)) return false;
  return /^[A-Z]/.test(t) || /\s/.test(t) || /[.!?…:]$/.test(t);
}

/** Strings in these places are code, not UI. */
const CODE_ATTRS = new Set(["className", "style", "key", "id", "href", "src", "role", "type", "value", "name", "htmlFor", "dir", "lang", "viewBox", "d", "fill", "stroke", "patternUnits", "preserveAspectRatio", "aria-hidden", "data-tauri-drag-region"]);
const CODE_CALLS = /^(invoke|listen|emit|\w+\.send|ws\.send|api\.\w+|document\.\w+|\w+\.(getElementById|querySelector|querySelectorAll|closest|setAttribute|getAttribute|removeAttribute|addEventListener|removeEventListener|startsWith|endsWith|includes|split|replace|matchMedia|setProperty|removeProperty|getItem|setItem|removeItem|indexOf|padStart|toLocaleString|toLocaleDateString|join|test|get|has|set)|new (RegExp|URL|URLSearchParams|Date|Error)|fetch|import|require|console\.\w+)$/;

function isCodeString(n) {
  const p = n.parent;
  if (!p) return true;
  if (ts.isImportDeclaration(p) || ts.isExportDeclaration(p) || ts.isLiteralTypeNode(p)) return true;
  if (ts.isPropertyAssignment(p) && p.name === n) return true;
  if (ts.isElementAccessExpression(p) || ts.isCaseClause(p)) return true;
  if (ts.isBinaryExpression(p) && [ts.SyntaxKind.EqualsEqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsEqualsToken, ts.SyntaxKind.EqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsToken, ts.SyntaxKind.InKeyword].includes(p.operatorToken.kind)) return true;
  if (ts.isJsxAttribute(p) && CODE_ATTRS.has(p.name.getText())) return true;
  if (ts.isJsxExpression(p) && p.parent && ts.isJsxAttribute(p.parent) && (CODE_ATTRS.has(p.parent.name.getText()) || p.parent.name.getText().startsWith("data-"))) return true;
  if (ts.isCallExpression(p) && CODE_CALLS.test(p.expression.getText())) return true;
  if (ts.isNewExpression(p) && /^(RegExp|URL|URLSearchParams|Date)$/.test(p.expression.getText())) return true;
  // Inside a className={`...`} or a call like cn(...) further up
  for (let a = p; a; a = a.parent) {
    if (ts.isJsxAttribute(a)) return CODE_ATTRS.has(a.name.getText()) || a.name.getText().startsWith("data-");
    if (ts.isCallExpression(a) && CODE_CALLS.test(a.expression.getText())) return true;
    if (ts.isBlock(a) || ts.isSourceFile(a)) break;
  }
  return false;
}

function walk(file) {
  const src = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const lineOf = (n) => src.getLineAndCharacterOfPosition(n.getStart()).line + 1;
  const visit = (n) => {
    if (ts.isJsxText(n)) add(n.text, file, lineOf(n));
    if (ts.isJsxAttribute(n) && n.initializer && PROPS.has(n.name.getText())) {
      const v = n.initializer;
      if (ts.isStringLiteral(v)) add(v.text, file, lineOf(n));
      if (ts.isJsxExpression(v) && v.expression) collectStrings(v.expression, file, lineOf);
    }
    if (ts.isPropertyAssignment(n) && PROPS.has(n.name.getText().replace(/["']/g, ""))) collectStrings(n.initializer, file, lineOf);
    // {"text"} / {cond ? "a" : "b"} directly inside JSX
    if (ts.isJsxExpression(n) && n.expression && n.parent && (ts.isJsxElement(n.parent) || ts.isJsxFragment(n.parent)))
      collectStrings(n.expression, file, lineOf);
    // Any other string that reads like UI text (page titles, messages, release notes…)
    if ((ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) && !isCodeString(n) && looksLikeUi(n.text))
      add(n.text, file, lineOf(n));
    if (ts.isTemplateExpression(n) && !isCodeString(n)) {
      const t = template(n);
      if (looksLikeUi(t.replace(/\{\d\}/g, ""))) add(t, file, lineOf(n));
    }
    // arrays of [id, "Label"] pairs (sections, options)
    if (ts.isArrayLiteralExpression(n) && n.elements.length === 2 && n.elements.every(ts.isStringLiteral))
      add(n.elements[1].text, file, lineOf(n));
    ts.forEachChild(n, visit);
  };
  visit(src);
}

function collectStrings(e, file, lineOf) {
  if (!e) return;
  if (ts.isStringLiteral(e) || ts.isNoSubstitutionTemplateLiteral(e)) add(e.text, file, lineOf(e));
  else if (ts.isTemplateExpression(e)) add(template(e), file, lineOf(e));
  else if (ts.isConditionalExpression(e)) {
    collectStrings(e.whenTrue, file, lineOf);
    collectStrings(e.whenFalse, file, lineOf);
  } else if (ts.isBinaryExpression(e)) {
    collectStrings(e.left, file, lineOf);
    collectStrings(e.right, file, lineOf);
  } else if (ts.isParenthesizedExpression(e)) collectStrings(e.expression, file, lineOf);
}

function files(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((d) => {
    const p = path.join(dir, d.name);
    if (d.isDirectory()) return SKIP_DIRS.includes(d.name) ? [] : files(p);
    return /\.(tsx|ts)$/.test(d.name) && !d.name.endsWith(".d.ts") ? [p] : [];
  });
}

for (const f of files(path.join(root, "src"))) walk(f);
console.log(JSON.stringify([...out].map(([text, where]) => ({ text, where })), null, 1));
