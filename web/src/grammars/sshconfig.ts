import type { LanguageFn } from "highlight.js";

const sshconfig: LanguageFn = (hljs) => ({
  name: "SSH configuration",
  case_insensitive: true,
  keywords: { literal: "yes no true false" },
  contains: [
    hljs.HASH_COMMENT_MODE,
    { scope: "keyword", match: /^[ \t]*(?:Host|Match)\b/ },
    { scope: "attr", match: /^[ \t]*[a-z]\w*(?=[ \t=])/ },
    hljs.QUOTE_STRING_MODE,
    hljs.NUMBER_MODE
  ]
});
export default sshconfig;
