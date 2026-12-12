import { Editor } from "@tiptap/core";
import { describe, it, expect } from "vitest";
import { editorExtensions } from "./extensions";
import { serializeMarkdown } from "./serializeMarkdown";
import fixtures from "../../e2e/rich-text-fixtures.json";
import { normalizeClipboardHtml } from "./pasteNormalization";

function editorFor(source: string) {
  return new Editor({ extensions: editorExtensions(), content: source, contentType: "markdown" });
}

describe("visual Markdown serialization", () => {
  for (const fixture of fixtures) {
    it("imports and reopens " + fixture.name, () => {
      const editor = new Editor({
        extensions: editorExtensions(),
        content: normalizeClipboardHtml(fixture.html)
      });
      try {
        const source = serializeMarkdown(editor.state.doc);
        const reopened = editorFor(source);
        try {
          expect(reopened.state.doc.textContent, source).toBe(editor.state.doc.textContent);
          expect(reopened.getHTML(), source).toContain(
            fixture.expected
              .replace("<del>", "<s>")
              .replace("</del>", "</s>")
              .replace("%20b(c", "%20b%28c")
          );
        } finally {
          reopened.destroy();
        }
      } finally {
        editor.destroy();
      }
    });
  }
  it.each([
    "\\# heading\n\n\\- list\n\n1\\. marker\n\n\\*\\*literal\\*\\*",
    "| a | b |\n| --- | --- |\n| one\\|two | `a\\|b` |",
    "&#32;&#32;indented\\\n&#9;next",
    "0. zero\n1. one",
    "~~~~sh\nx\n```\n~~~~",
    "- [x] one\n  - [ ] nested",
    "~~*strike*~~"
  ])("round trips %s", (source) => {
    const editor = editorFor(source);
    const encoded = serializeMarkdown(editor.state.doc);
    const reopened = editorFor(encoded);
    try {
      if (source.startsWith("&#")) expect(editor.state.doc.textContent).toBe("  indented\tnext");
      if (source.startsWith("0.")) expect(encoded).toMatch(/^0\./);
      expect(reopened.getHTML(), encoded).toBe(editor.getHTML());
    } finally {
      editor.destroy();
      reopened.destroy();
    }
  });
});
