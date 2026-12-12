import { normalizeLanguage } from "./languages";

export function escapeCode(code: string): string {
  return code.replace(
    /[&<>]/g,
    (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[character]!
  );
}

type Render = (code: string) => Promise<{ html: string; language?: string }>;
const literal: Render = async (code) => ({ html: escapeCode(code) });

// Load once per document, including when printing one line at a time.
export async function codeRenderer(syntax: string): Promise<Render> {
  const language = normalizeLanguage(syntax);
  if (!language || language === "plaintext") return literal;
  try {
    const { highlightedCode } = await import("./highlighting");
    return (code) => highlightedCode(code, language).catch(() => literal(code));
  } catch {
    return literal;
  }
}
