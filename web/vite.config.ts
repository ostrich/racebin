import { grammarPlugin } from "./grammarPlugin.ts";
import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [svelte(), grammarPlugin()],
  resolve: {
    conditions: ["browser"]
  },
  // RichTextEditor is loaded on demand, so Vite cannot discover these dependencies
  // during its initial source scan. Pre-bundle them to prevent a first-use reload.
  optimizeDeps: {
    exclude: ["virtual:grammars"],
    include: [
      "highlight.js/lib/core",
      "highlight.js/lib/languages/*",
      "highlightjs-zig",
      "@tiptap/core",
      "@tiptap/extension-list",
      "prosemirror-markdown",
      "marked",
      "@tiptap/extension-table",
      "@tiptap/extension-task-item",
      "@tiptap/extension-task-list",
      "@tiptap/markdown",
      "@tiptap/pm/model",
      "@tiptap/pm/state",
      "@tiptap/starter-kit"
    ]
  },
  build: {
    rollupOptions: {
      output: {
        entryFileNames: "assets/[name]-[hash].js",
        chunkFileNames: "assets/[name]-[hash].js",
        assetFileNames: "assets/[name]-[hash][extname]"
      }
    }
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    include: ["src/**/*.test.ts"],
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,svelte}"],
      exclude: ["src/**/*.test.ts", "src/api/generated.ts", "src/test/**"],
      reporter: ["text", "html", "lcov"],
      reportsDirectory: "../target/coverage/frontend"
    }
  }
});
