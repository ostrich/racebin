import type { Language, Mode } from "highlight.js";

// Delegate markup, script and style bodies to the existing common grammars.
export function component(name: string, expressions: Mode[]): Language {
  return {
    name,
    subLanguage: "xml",
    contains: [
      { scope: "comment", begin: /<!--/, end: /-->/ },
      {
        begin: /<script\b(?=[^>]*\blang\s*=\s*["']ts["'])[^>]*>/,
        end: /<\/script\s*>/,
        subLanguage: "typescript",
        excludeBegin: true,
        excludeEnd: true
      },
      {
        begin: /<script\b[^>]*>/,
        end: /<\/script\s*>/,
        subLanguage: "javascript",
        excludeBegin: true,
        excludeEnd: true
      },
      {
        begin: /<style\b[^>]*>/,
        end: /<\/style\s*>/,
        subLanguage: "css",
        excludeBegin: true,
        excludeEnd: true
      },
      ...expressions
    ]
  };
}
