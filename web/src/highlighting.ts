import hljs from "highlight.js/lib/core";
import { common, lazy } from "virtual:grammars";
import catalog from "./languages.json";
import { normalizeLanguage } from "./languages";

const definitions = new Map(catalog.map((entry) => [entry.id, entry]));
for (const [id, definition] of Object.entries(common)) {
  hljs.registerLanguage(id, definition);
}
const commonIds = Object.keys(common);
const loading = new Map<string, Promise<void>>();
const MAX_HIGHLIGHT_LENGTH = 250_000;

async function ensureLanguage(language: string): Promise<boolean> {
  if (hljs.getLanguage(language)) return true;
  const loader = lazy[language];
  if (!loader) return false;
  let promise = loading.get(language);
  if (!promise) {
    promise = loader().then((module) => {
      hljs.registerLanguage(language, module.default);
    });
    loading.set(language, promise);
  }
  try {
    await promise;
    return true;
  } catch {
    loading.delete(language);
    return false;
  }
}

function escapeHtml(code: string): string {
  return code.replace(
    /[&<>]/g,
    (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[character]!
  );
}

export async function highlightedCode(
  code: string,
  language: string
): Promise<{ html: string; language?: string; relevance?: number }> {
  const canonicalLanguage = normalizeLanguage(language) ?? "plaintext";
  if (canonicalLanguage === "plaintext" || code.length > MAX_HIGHLIGHT_LENGTH) {
    return { html: escapeHtml(code) };
  }
  if (canonicalLanguage === "auto") {
    if (/^\s*@echo off[ \t]*(?:\r?\n|$)/i.test(code)) {
      return highlightedCode(code, "batch");
    }
    const result = hljs.highlightAuto(code, commonIds);
    return {
      html: result.value,
      language: result.language,
      relevance: result.relevance
    };
  }
  const entry = definitions.get(canonicalLanguage);
  const grammar = entry?.grammar ?? canonicalLanguage;
  const ready = entry?.requires
    ? (await Promise.all([grammar, ...entry.requires].map(ensureLanguage))).every(Boolean)
    : await ensureLanguage(grammar);
  if (!ready) {
    return { html: escapeHtml(code) };
  }
  return {
    html: hljs.highlight(code, { language: grammar, ignoreIllegals: true }).value,
    language: canonicalLanguage
  };
}
