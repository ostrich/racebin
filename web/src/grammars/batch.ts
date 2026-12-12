import type { LanguageFn } from "highlight.js";

import dos from "highlight.js/lib/languages/dos";

// Keep the upstream command vocabulary, augment cmd.exe-specific constructs.
const batch: LanguageFn = (hljs) => {
  const base = dos(hljs);
  return {
    ...base,
    name: "Windows Batch",
    contains: [
      hljs.COMMENT(/^[ \t]*@?::/, /$/),
      { scope: "symbol", match: /^[ \t]*:[\w.-]+/ },
      { scope: "variable", match: /%%?~[fdpnxsatz]*(?:\$\w+:)?[\w]|%[0-9*]/ },
      ...base.contains
    ]
  };
};
export default batch;
