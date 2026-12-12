declare module "virtual:grammars" {
  import type { LanguageFn } from "highlight.js";
  export const common: Record<string, LanguageFn>;
  export const lazy: Record<string, () => Promise<{ default: LanguageFn }>>;
}
