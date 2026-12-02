/**
 * App language. The word list (src/i18n/words.csv, made from Snow's Excel list by
 * tools/words.mjs) maps each English UI text to Arabic. Instead of wrapping every string in code,
 * the translator swaps the text on screen: every text piece and the title / placeholder /
 * aria-label of each element. Texts with {0} {1} match changing parts ("Freed {0} MB").
 *
 * Not translated: anything inside [data-no-translate] (chat messages, your own names), inputs the
 * user types in, and texts that aren't in the list (they stay English).
 */
import wordsCsv from "./words.csv?raw";

export type Language = "en" | "ar";

type Pattern = { re: RegExp; ar: string };
let exact: Map<string, string> | null = null;
let patterns: Pattern[] = [];

function parseCsv(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [],
    field = "",
    quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') {
        field += '"';
        i++;
      } else if (c === '"') quoted = false;
      else field += c;
    } else if (c === '"') quoted = true;
    else if (c === ",") {
      row.push(field);
      field = "";
    } else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
    } else field += c;
  }
  if (field || row.length) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

function load() {
  if (exact) return;
  exact = new Map();
  patterns = [];
  for (const [en, ar] of parseCsv(wordsCsv.replace(/^﻿/, "")).slice(1)) {
    if (!en || !ar?.trim()) continue;
    if (/\{\d\}/.test(en)) {
      const re = new RegExp(
        "^" + escapeRe(en).replace(/\\\{(\d)\\\}/g, (_, n) => `(?<p${n}>.*?)`) + "$",
        "s",
      );
      patterns.push({ re, ar });
    } else exact.set(en, ar);
  }
  // Longer patterns first, so "{0} · {1}" doesn't swallow a more specific one.
  patterns.sort((a, b) => b.re.source.length - a.re.source.length);
}

/** Arabic for one English text (keeps the spaces around it), or null when it isn't in the list. */
export function translateText(text: string): string | null {
  load();
  const core = text.trim();
  if (!core) return null;
  let ar = exact!.get(core) ?? null;
  if (!ar) {
    for (const p of patterns) {
      const m = p.re.exec(core);
      if (m) {
        ar = p.ar.replace(/\{(\d)\}/g, (_, n) => m.groups?.[`p${n}`] ?? "");
        break;
      }
    }
  }
  if (!ar) return null;
  const lead = text.slice(0, text.indexOf(core[0]));
  const trail = text.slice(text.lastIndexOf(core[core.length - 1]) + 1);
  return lead + ar + trail;
}

const ATTRS = ["title", "placeholder", "aria-label"] as const;
const originalText = new WeakMap<Text, string>();
const originalAttr = new WeakMap<Element, Map<string, string>>();
let observer: MutationObserver | null = null;
let applying = false;

const skip = (el: Element | null) =>
  !!el?.closest("[data-no-translate], script, style, textarea, code, [contenteditable=true]");

function translateNode(node: Node) {
  if (node.nodeType === Node.TEXT_NODE) {
    const t = node as Text;
    if (skip(t.parentElement)) return;
    const current = t.data;
    // Already ours (we set it): keep. A new English text: translate and remember the English.
    const before = originalText.get(t);
    if (before !== undefined && translateText(before) === current) return;
    const ar = translateText(current);
    if (ar !== null && ar !== current) {
      originalText.set(t, current);
      t.data = ar;
    }
    return;
  }
  if (node.nodeType !== Node.ELEMENT_NODE) return;
  const el = node as Element;
  if (skip(el)) return;
  for (const a of ATTRS) {
    const v = el.getAttribute(a);
    if (!v) continue;
    const saved = originalAttr.get(el)?.get(a);
    if (saved !== undefined && translateText(saved) === v) continue;
    const ar = translateText(v);
    if (ar !== null && ar !== v) {
      if (!originalAttr.has(el)) originalAttr.set(el, new Map());
      originalAttr.get(el)!.set(a, v);
      el.setAttribute(a, ar);
    }
  }
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.nodeType === Node.ELEMENT_NODE) {
      if (skip(n as Element)) continue;
      for (const a of ATTRS) {
        const v = (n as Element).getAttribute(a);
        if (!v) continue;
        const ar = translateText(v);
        if (ar !== null && ar !== v) {
          if (!originalAttr.has(n as Element)) originalAttr.set(n as Element, new Map());
          originalAttr.get(n as Element)!.set(a, v);
          (n as Element).setAttribute(a, ar);
        }
      }
    } else translateNode(n);
  }
}

/** Put every translated text back to English (switching the language off). */
function restore(root: Node) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
  for (let n: Node | null = root; n; n = walker.nextNode()) {
    if (n.nodeType === Node.TEXT_NODE) {
      const en = originalText.get(n as Text);
      if (en !== undefined) (n as Text).data = en;
    } else if (n.nodeType === Node.ELEMENT_NODE) {
      const saved = originalAttr.get(n as Element);
      saved?.forEach((v, a) => (n as Element).setAttribute(a, v));
    }
  }
}

/**
 * Switch this window's language. `rtl` = flip the layout right-to-left (not for the taskbar bar,
 * whose order should match the taskbar).
 */
export function setLanguage(lang: Language, rtl = true) {
  const root = document.documentElement;
  root.lang = lang;
  root.dir = lang === "ar" && rtl ? "rtl" : "ltr";
  if (lang === "ar") {
    if (observer) return;
    applying = true;
    translateNode(document.body);
    applying = false;
    observer = new MutationObserver((records) => {
      if (applying) return;
      applying = true;
      for (const r of records) {
        if (r.type === "characterData") translateNode(r.target);
        else if (r.type === "attributes") translateNode(r.target);
        else r.addedNodes.forEach(translateNode);
      }
      applying = false;
    });
    observer.observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
      attributeFilter: [...ATTRS],
    });
  } else if (observer) {
    observer.disconnect();
    observer = null;
    restore(document.body);
  }
}
