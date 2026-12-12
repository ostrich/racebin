import type { Node } from "@tiptap/pm/model";
import { MarkdownSerializer, defaultMarkdownSerializer as base } from "prosemirror-markdown";

// Use CommonMark's escaping and mark nesting, with Tiptap node names and GFM extensions.
const serializer: MarkdownSerializer = new MarkdownSerializer(
  {
    ...base.nodes,
    text(state, node, parent, index) {
      const text = node.text!;
      const atStart = index === 0 || parent.child(index - 1).type.name === "hardBreak";
      if (!atStart) {
        state.text(text);
        return;
      }
      const indent = /^[ \t]+/.exec(text)?.[0];
      if (indent) {
        state.text(indent.replaceAll(" ", "&#32;").replaceAll("\t", "&#9;"), false);
        state.text(text.slice(indent.length));
      } else {
        state.text(
          state
            .esc(text, true)
            .replace(/^(:-|\d+[.)]$)/, (token) =>
              token.startsWith(":") ? "\\:-" : token.slice(0, -1) + "\\" + token.at(-1)
            ),
          false
        );
      }
    },
    horizontalRule: base.nodes.horizontal_rule!,
    hardBreak: base.nodes.hard_break!,
    listItem: base.nodes.list_item!,
    taskItem: base.nodes.list_item!,
    bulletList(state, node) {
      state.renderList(node, "  ", () => "- ");
    },
    taskList(state, node) {
      state.renderList(node, "  ", (i) => (node.child(i).attrs.checked ? "- [x] " : "- [ ] "));
    },
    orderedList(state, node) {
      const start = node.attrs.start;
      state.renderList(
        node,
        " ".repeat(String(start + node.childCount - 1).length + 2),
        (i) => start + i + ". "
      );
    },
    codeBlock(state, node) {
      const language = node.attrs.language ?? "";
      const fenceChar = language.includes("`") ? "~" : "`";
      const runs = node.textContent.match(fenceChar === "~" ? /~+/g : /`+/g) ?? [];
      const fence = fenceChar.repeat(runs.reduce((n, run) => Math.max(n, run.length + 1), 3));
      state.write(fence + language + "\n");
      state.text(node.textContent, false);
      state.write("\n" + fence);
      state.closeBlock(node);
    },
    table(state, node) {
      node.forEach((row, _, index) => {
        const cells: string[] = [];
        const alignment: string[] = [];
        row.forEach((cell) => {
          // Escape the pipe even inside code spans. The GFM table parser runs first.
          cells.push(
            serializeMarkdown(cell)
              .replace(/\\?\n+/g, "<br>")
              .replaceAll("|", "\\|")
          );
          const align = cell.attrs.align;
          alignment.push(
            (align === "left" || align === "center" ? ":" : "") +
              "---" +
              (align === "right" || align === "center" ? ":" : "")
          );
        });
        state.write("| " + cells.join(" | ") + " |\n");
        if (index === 0) state.write("| " + alignment.join(" | ") + " |\n");
      });
      state.closeBlock(node);
    }
  },
  {
    bold: base.marks.strong!,
    italic: base.marks.em!,
    code: base.marks.code!,
    strike: { open: "~~", close: "~~", mixable: true, expelEnclosingWhitespace: true },
    link: {
      open: "[",
      close(_, mark) {
        const href = String(mark.attrs.href).replace(/[\s()<>"\\]/gu, (c) =>
          c === "(" ? "%28" : c === ")" ? "%29" : encodeURIComponent(c)
        );
        const title = mark.attrs.title
          ? ' "' + String(mark.attrs.title).replace(/["\\]/g, "\\$&") + '"'
          : "";
        return "](" + href + title + ")";
      },
      mixable: true
    }
  },
  { hardBreakNodeName: "hardBreak", escapeExtraCharacters: /[<&=]|(?<=\d)\)(?=\s)/g }
);

export function serializeMarkdown(node: Node): string {
  return serializer.serialize(node, { tightLists: true });
}
