import type { LanguageFn } from "highlight.js";

const registry: LanguageFn = (hljs) => ({
  name: "Windows Registry",
  case_insensitive: true,
  contains: [
    { scope: "meta", match: /^(?:Windows Registry Editor Version [\d.]+|REGEDIT4)$/ },
    hljs.COMMENT(/^[ \t]*;/, /$/),
    { scope: "section", match: /^\[[^\n]+\]/ },
    { scope: "keyword", match: /\b(?:dword|hex(?:\([\da-f]+\))?):/ },
    hljs.QUOTE_STRING_MODE
  ]
});
export default registry;
