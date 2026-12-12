import { marked, type Tokens, type Token } from "marked";
import { Extension } from "@tiptap/core";
import { Fragment, type Node as ProseMirrorNode, Slice } from "@tiptap/pm/model";
import { Plugin } from "@tiptap/pm/state";

const blockElementNames = new Set([
  "ADDRESS",
  "ARTICLE",
  "ASIDE",
  "BLOCKQUOTE",
  "DIV",
  "DL",
  "FIELDSET",
  "FIGURE",
  "FOOTER",
  "FORM",
  "H1",
  "H2",
  "H3",
  "H4",
  "H5",
  "H6",
  "HEADER",
  "HR",
  "MAIN",
  "NAV",
  "OL",
  "P",
  "PRE",
  "SECTION",
  "TABLE",
  "UL"
]);

function normalizeTableCells(document: Document): void {
  for (const cell of document.querySelectorAll("td, th")) {
    const hasBlockContent = [...cell.children].some((child) =>
      blockElementNames.has(child.tagName)
    );
    if (hasBlockContent || !cell.childNodes.length) continue;

    const paragraph = document.createElement("p");
    paragraph.append(...cell.childNodes);
    cell.append(paragraph);
  }
}

function normalizeTaskLists(document: Document): void {
  for (const item of document.querySelectorAll<HTMLElement>("li")) {
    const checkbox = [...item.querySelectorAll<HTMLInputElement>("input[type=checkbox]")].find(
      (candidate) => candidate.closest("li") === item
    );
    if (!item.hasAttribute("data-task-list-item") && !checkbox) continue;
    const checked = item.dataset.checked === "true" || checkbox?.checked === true;
    item.dataset.type = "taskItem";
    item.dataset.checked = String(checked);

    const list = item.parentElement;
    if (list?.tagName === "UL") list.dataset.type = "taskList";

    const wrapper = checkbox?.closest("label, [contenteditable=false], .task-list-item-checkbox");
    checkbox?.remove();
    if (wrapper && !wrapper.textContent?.trim()) wrapper.remove();
  }
}

export function normalizeClipboardHtml(html: string): string {
  const document = new DOMParser().parseFromString(html, "text/html");
  for (const list of document.querySelectorAll<HTMLOListElement>("ol[start]")) {
    if (list.start < 0 || list.start > 999999999) list.start = 1;
  }
  normalizeTableCells(document);
  normalizeTaskLists(document);
  return document.body.innerHTML;
}

// Only recover breaks backed by matching clipboard text. A literal <br>
// in a code span is content, not evidence of a missing line break.
function visibleText(tokens: Token[], document: Document): string {
  return tokens
    .map((token) => {
      if (token.type === "html") return /^<br\s*\/?>$/i.test(token.raw) ? "\n" : "";
      if (token.type === "codespan" || token.type === "escape") return token.text;
      if ("tokens" in token && token.tokens) return visibleText(token.tokens, document);
      const textarea = document.createElement("textarea");
      textarea.innerHTML = token.raw;
      return textarea.value;
    })
    .join("");
}

function insertBreakAtTextOffset(cell: Element, offset: number, document: Document): boolean {
  const walker = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
  let consumed = 0;
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    const end = consumed + node.data.length;
    if (offset > end) {
      consumed = end;
      continue;
    }

    const localOffset = offset - consumed;
    const br = document.createElement("br");
    if (localOffset > 0 && localOffset < node.data.length) {
      node.parentNode?.insertBefore(br, node.splitText(localOffset));
      return true;
    }

    let boundary: Node = node;
    while (
      boundary.parentElement &&
      boundary.parentElement !== cell &&
      !blockElementNames.has(boundary.parentElement.tagName) &&
      !(localOffset === 0 ? boundary.previousSibling : boundary.nextSibling)
    )
      boundary = boundary.parentElement;
    boundary.parentNode?.insertBefore(br, localOffset === 0 ? boundary : boundary.nextSibling);
    return true;
  }
  return false;
}

export function recoverMarkdownTableBreaks(html: string, text: string): string | null {
  if (!/<br\s*\/?>/i.test(text) || !/<table[\s>]/i.test(html)) return null;
  const sourceTables = marked
    .lexer(text, { gfm: true })
    .filter((token): token is Tokens.Table => token.type === "table")
    .map((table) => [table.header, ...table.rows]);
  if (!sourceTables.length) return null;

  const document = new DOMParser().parseFromString(html, "text/html");
  const htmlTables = [...document.querySelectorAll("table")];
  if (htmlTables.length !== sourceTables.length) return null;
  let changed = false;

  for (let tableIndex = 0; tableIndex < htmlTables.length; tableIndex += 1) {
    const cells = [...htmlTables[tableIndex]!.querySelectorAll("th, td")];
    const sourceCells = sourceTables[tableIndex]!.flat();
    if (cells.length !== sourceCells.length) return null;

    for (let cellIndex = 0; cellIndex < cells.length; cellIndex += 1) {
      const cell = cells[cellIndex]!;
      const visibleSegments = visibleText(sourceCells[cellIndex]!.tokens, document).split("\n");
      if (visibleSegments.length < 2) continue;
      if (visibleSegments.join("") !== cell.textContent) continue;

      const existing = new Map<number, number>();
      let offset = 0;
      const walker = document.createTreeWalker(
        cell,
        NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT
      );
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        if (node.nodeName === "BR") existing.set(offset, (existing.get(offset) ?? 0) + 1);
        else if (node.nodeType === Node.TEXT_NODE) offset += node.textContent!.length;
      }
      const missing: number[] = [];
      offset = 0;
      for (const part of visibleSegments.slice(0, -1)) {
        offset += part.length;
        const count = existing.get(offset) ?? 0;
        if (count) existing.set(offset, count - 1);
        else missing.push(offset);
      }
      if (!missing.length || [...existing.values()].some(Boolean)) continue;
      for (const offset of missing.reverse()) {
        if (!insertBreakAtTextOffset(cell, offset, document)) return null;
      }
      changed = true;
    }
  }
  return changed ? document.body.innerHTML : null;
}

function normalizeNode(node: ProseMirrorNode): ProseMirrorNode {
  if (node.type.name === "codeBlock" && node.textContent.endsWith("\n")) {
    const content = node.textContent.slice(0, -1);
    return node.type.create(
      node.attrs,
      content ? node.type.schema.text(content) : undefined,
      node.marks
    );
  }
  if (!node.content.size) return node;
  return node.copy(Fragment.fromArray(node.content.content.map(normalizeNode)));
}

// Clipboard HTML commonly terminates <pre><code> content with a structural
// newline. It is not an editable blank line: Markdown fencing supplies that
// separator itself. Normalize pasted slices only, leaving typed and Markdown
// source whitespace exactly as the author entered it.
export const RichTextPasteNormalization = Extension.create({
  name: "richTextPasteNormalization",
  addProseMirrorPlugins() {
    let replayingNormalizedPaste = false;
    return [
      new Plugin({
        props: {
          handlePaste: (view, event) => {
            if (replayingNormalizedPaste) return false;
            const html = event.clipboardData?.getData("text/html");
            const text = event.clipboardData?.getData("text/plain");
            if (!html || !text) return false;
            const recovered = recoverMarkdownTableBreaks(html, text);
            if (!recovered) return false;
            replayingNormalizedPaste = true;
            try {
              return view.pasteHTML(recovered);
            } finally {
              replayingNormalizedPaste = false;
            }
          },
          transformPastedHTML: normalizeClipboardHtml,
          transformPasted: (slice) =>
            new Slice(
              Fragment.fromArray(slice.content.content.map(normalizeNode)),
              slice.openStart,
              slice.openEnd
            )
        }
      })
    ];
  }
});
