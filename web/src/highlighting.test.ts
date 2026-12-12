import { describe, expect, it } from "vitest";
import { common, lazy } from "virtual:grammars";
import { highlightedCode } from "./highlighting";
import { normalizeLanguage } from "./languages";
import catalog from "./languages.json";
import hljs from "highlight.js/lib/core";

function plain(html: string) {
  const element = document.createElement("pre");
  element.innerHTML = html;
  return element.textContent;
}

describe("language catalog", () => {
  it("resolves every name and alias unambiguously", () => {
    const seen = new Set<string>();
    for (const entry of catalog) {
      for (const name of [entry.id, ...(entry.aliases ?? [])]) {
        expect(seen.has(name), name).toBe(false);
        seen.add(name);
        expect(normalizeLanguage(" " + name.toUpperCase() + " ")).toBe(entry.id);
      }
    }
    expect(normalizeLanguage("shell")).toBe("bash");
    expect(normalizeLanguage("htm")).toBe("html");
  });
  it("keeps uncommon syntax out of general detection", async () => {
    expect(Object.keys(common)).toHaveLength(22);
    for (const name of ["dos", "mathematica", "zig", "terraform", "pgsql"]) {
      expect(common[name]).toBeUndefined();
      expect(lazy[name]).toBeTypeOf("function");
    }
    expect((await highlightedCode("const a = () => console.log('hello');", "auto")).language).toBe(
      "javascript"
    );
    expect((await highlightedCode("@ECHO OFF\r\necho hello", "auto")).language).toBe("batch");
  });
  it("compiles every grammar and preserves the source", async () => {
    const sample = 'word <tag> & "quotes"\nvalue = 123; // comment';
    for (const entry of catalog) {
      if (["auto", "plaintext"].includes(entry.id)) continue;
      const result = await highlightedCode(sample, entry.id);
      expect(result.language, entry.id).toBe(entry.id);
      expect(plain(result.html), entry.id).toBe(sample);
      expect(hljs.getLanguage(entry.grammar ?? entry.id)?.name, entry.id).not.toBe("Plain text");
    }
  }, 30000);
  it.each([
    ["bat", ":: comment", "comment"],
    ["cmd", ":loop", "symbol"],
    ["dos", "echo %~dp0", "variable"],
    ["batch", "echo %1", "variable"],
    ["batch", "echo !name!", "variable"],
    ["ps1", "$value = 4", "variable"],
    ["systemd", "[Service]", "section"],
    ["console", "$ echo hello", "built_in"],
    ["terraform", 'resource "example" "item" {}', "keyword"],
    ["hcl", "value = var.region", "variable"],
    ["vue", '<script setup lang="ts">const a: number = 1;</script>', "keyword"],
    ["svelte", "{#if ok}<span>{value}</span>{/if}", "keyword"],
    ["svelte", '<script lang="ts">let n: number = 1;</script>', "keyword"],
    ["zig", "pub fn main() void {}", "keyword"],
    ["reg", "[HKEY_CURRENT_USER\\Software]", "section"],
    ["env", "SITE=localhost", "attr"],
    ["ssh_config", "Host example", "keyword"],
    ["postgres", "SELECT 1", "keyword"],
    ["ahk", "; note", "comment"]
  ])("highlights %s: %s", async (language, code, scope) => {
    const { html } = await highlightedCode(code, language);
    expect(html).toContain("hljs-" + scope);
    expect(plain(html)).toBe(code);
  });
  it("falls back to escaped text for unsupported and oversized input", async () => {
    for (const [code, language] of [
      ["<tag>", "custom"],
      ["<tag>", "plaintext"],
      ["<".repeat(250001), "batch"]
    ] as const) {
      expect((await highlightedCode(code, language)).html).toBe(
        code.replaceAll("<", "&lt;").replaceAll(">", "&gt;")
      );
    }
  });
});
