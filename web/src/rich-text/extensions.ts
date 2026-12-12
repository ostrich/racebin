import { Marked, type marked } from "marked";
import { Extension } from "@tiptap/core";
import { Markdown } from "@tiptap/markdown";
import { TableKit, TableCell, TableHeader } from "@tiptap/extension-table";
import TaskList from "@tiptap/extension-task-list";
import TaskItem from "@tiptap/extension-task-item";
import StarterKit from "@tiptap/starter-kit";
import { RichTextPasteNormalization } from "./pasteNormalization";
import { OrderedList } from "@tiptap/extension-list";
export function safeLink(href: string): boolean {
  try {
    return ["http:", "https:", "mailto:"].includes(new URL(href, location.origin).protocol);
  } catch {
    return false;
  }
}
// Numeric whitespace from text conversion prevents leading tabs and spaces
// from becoming indented code. Decode it only in prose, never code spans.
const indentation = Extension.create({
  name: "indentation",
  markdownTokenName: "indentation",
  markdownTokenizer: {
    name: "indentation",
    level: "inline",
    start: "&#",
    tokenize(source) {
      const raw = /^(?:&#(?:32|9);)+/.exec(source)?.[0];
      if (raw)
        return {
          type: "indentation",
          raw,
          text: raw.replaceAll("&#32;", " ").replaceAll("&#9;", "\t")
        };
    }
  },
  parseMarkdown(token, helpers) {
    return helpers.createTextNode(token.text ?? "");
  }
});

// The upstream ordered-list parser uses a truthy fallback for start.
const orderedList = OrderedList.extend({
  parseMarkdown(token, helpers) {
    const result = OrderedList.config.parseMarkdown?.call(this, token, helpers) ?? [];
    if (
      !Array.isArray(result) &&
      "type" in result &&
      result.type === "orderedList" &&
      /^\s*0+[.)]\s/.test(token.raw ?? "")
    ) {
      return { ...result, attrs: { ...result.attrs, start: 0 } };
    }
    return result;
  }
});
// Tiptap registers tokenizers via marked.use(). Never mutate the global
// lexer used for clipboard inspection or accumulate handlers across remounts.
export function editorExtensions() {
  const parser = new Marked();
  return [
    StarterKit.configure({
      heading: { levels: [1, 2, 3, 4, 5, 6] },
      orderedList: false,
      trailingNode: false,
      dropcursor: false,
      gapcursor: false,
      underline: false,
      link: {
        openOnClick: false,
        autolink: true,
        protocols: ["http", "https", "mailto"],
        isAllowedUri: safeLink,
        HTMLAttributes: { rel: "noopener noreferrer nofollow", target: "_blank" }
      }
    }),
    RichTextPasteNormalization,
    orderedList,
    indentation,
    TableKit.configure({ tableCell: false, tableHeader: false }),
    TableCell.extend({ content: "paragraph+" }),
    TableHeader.extend({ content: "paragraph+" }),
    TaskList,
    TaskItem.configure({ nested: true }),
    Markdown.configure({ marked: parser as unknown as typeof marked, markedOptions: { gfm: true } })
  ];
}
