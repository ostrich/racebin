import type { LanguageFn } from "highlight.js";

const dotenv: LanguageFn = (hljs) => ({
  name: "Environment file",
  keywords: "export",
  contains: [
    hljs.HASH_COMMENT_MODE,
    { scope: "attr", match: /[a-zA-Z_]\w*(?=[ \t]*=)/ },
    hljs.APOS_STRING_MODE,
    hljs.QUOTE_STRING_MODE,
    { scope: "variable", match: /\$(?:\w+|\{[^}\n]+\})/ }
  ]
});
export default dotenv;
