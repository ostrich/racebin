import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import type { Plugin } from "vite";

type Entry = {
  id: string;
  grammar?: string;
  module?: string;
  autoDetect?: boolean;
};

// Emit literal imports for Vite. Never construct a module path from paste content.
export function grammarPlugin(): Plugin {
  const catalog = resolve(import.meta.dirname, "src/languages.json");
  const moduleId = resolve(import.meta.dirname, "src/virtual-grammars.js");
  return {
    name: "racebin-grammars",
    resolveId(id) {
      if (id === "virtual:grammars") return moduleId;
    },
    load(id) {
      if (id !== moduleId) return;
      this.addWatchFile(catalog);
      const entries: Entry[] = JSON.parse(readFileSync(catalog, "utf8"));
      const imports: string[] = [];
      const common: string[] = [];
      const lazy: string[] = [];
      for (const entry of entries) {
        if (entry.id === "plaintext" || entry.id === "auto") continue;
        const grammar = entry.grammar ?? entry.id;
        if (grammar !== entry.id && entries.some((other) => other.id === grammar)) continue;
        const path = JSON.stringify(entry.module ?? "highlight.js/lib/languages/" + grammar);
        const name = JSON.stringify(grammar);
        if (entry.autoDetect) {
          const symbol = "grammar" + imports.length;
          imports.push(`import ${symbol} from ${path};`);
          common.push(`${name}: ${symbol}`);
        } else {
          lazy.push(`${name}: () => import(${path})`);
        }
      }
      return [
        ...imports,
        `export const common = {${common.join(",")}};`,
        `export const lazy = {${lazy.join(",")}};`
      ].join("\n");
    }
  };
}
