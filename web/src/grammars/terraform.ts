import type { LanguageFn } from "highlight.js";

const terraform: LanguageFn = (hljs) => ({
  name: "Terraform / HCL",
  keywords: {
    keyword:
      "terraform provider resource variable output locals module data backend lifecycle provisioner dynamic required_providers for in if",
    literal: "true false null",
    type: "string number bool list set map object tuple any"
  },
  contains: [
    hljs.HASH_COMMENT_MODE,
    hljs.C_LINE_COMMENT_MODE,
    hljs.C_BLOCK_COMMENT_MODE,
    {
      scope: "string",
      begin: /"/,
      end: /"/,
      contains: [hljs.BACKSLASH_ESCAPE, { scope: "variable", begin: /\$\{/, end: /\}/ }]
    },
    { scope: "attr", match: /\b[\w-]+(?=[ \t]*=(?!=|>))/ },
    { scope: "variable", match: /\b(?:var|local|module|data|each|path|count)\.[\w.-]+/ },
    hljs.NUMBER_MODE
  ]
});
export default terraform;
