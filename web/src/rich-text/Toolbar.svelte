<script lang="ts">
  import { onMount } from "svelte";
  import type { Editor } from "@tiptap/core";
  import { showNotice } from "../app/notices";
  import { confirmAction } from "../app/confirmations";
  import Icon from "../components/Icon.svelte";
  import TextInputDialog from "../components/TextInputDialog.svelte";
  import type { IconName } from "../components/icons";
  import TablePicker from "./TablePicker.svelte";
  import { safeLink } from "./extensions";
  let { editor }: { editor: Editor } = $props();
  let linkDialog: TextInputDialog;
  let insideTable = $state(false);
  let activeCommands = $state(new Set<string>());
  const tableIncompatibleCommands = new Set([
    "heading-1",
    "heading-2",
    "heading-3",
    "bullet-list",
    "ordered-list",
    "task-list",
    "table",
    "blockquote",
    "code-block",
    "horizontal-rule"
  ]);
  const commandDisabled = (command: string) =>
    insideTable && tableIncompatibleCommands.has(command);
  const commandTitle = (command: string, label: string) =>
    commandDisabled(command) ? `${label} is not supported inside Markdown table cells` : label;
  const toggleCommands = new Set([
    "paragraph",
    "heading-1",
    "heading-2",
    "heading-3",
    "bold",
    "italic",
    "strike",
    "link",
    "bullet-list",
    "ordered-list",
    "task-list",
    "blockquote",
    "code",
    "code-block"
  ]);
  const commands: Array<{
    command: string;
    label: string;
    icon?: IconName;
    symbol?: string;
    symbolClass?: string;
  }> = [
    { command: "paragraph", label: "Paragraph", symbol: "¶", symbolClass: "paragraph" },
    { command: "heading-1", label: "Heading 1", symbol: "H1" },
    { command: "heading-2", label: "Heading 2", symbol: "H2" },
    { command: "heading-3", label: "Heading 3", symbol: "H3" },
    { command: "bold", label: "Bold", symbol: "B", symbolClass: "bold" },
    { command: "italic", label: "Italic", symbol: "I", symbolClass: "italic" },
    { command: "strike", label: "Strikethrough", symbol: "S", symbolClass: "strike" },
    { command: "link", label: "Link", icon: "link" },
    { command: "bullet-list", label: "Bulleted list", icon: "list" },
    { command: "ordered-list", label: "Numbered list", icon: "list-ordered" },
    { command: "task-list", label: "Task list", icon: "list-checks" },
    { command: "table", label: "Insert table", icon: "table-2" },
    { command: "blockquote", label: "Block quote", icon: "quote" },
    { command: "code", label: "Inline code", icon: "code" },
    { command: "code-block", label: "Code block", icon: "square-code" },
    { command: "horizontal-rule", label: "Horizontal rule", icon: "minus" },
    { command: "clear-formatting", label: "Clear all formatting", icon: "eraser" },
    { command: "undo", label: "Undo", icon: "undo-2" },
    { command: "redo", label: "Redo", icon: "redo-2" }
  ];
  async function run(command: string): Promise<void> {
    if (commandDisabled(command)) return;
    const chain = () => editor.chain().focus();
    switch (command) {
      case "paragraph":
        chain().setParagraph().run();
        break;
      case "heading-1":
        chain().toggleHeading({ level: 1 }).run();
        break;
      case "heading-2":
        chain().toggleHeading({ level: 2 }).run();
        break;
      case "heading-3":
        chain().toggleHeading({ level: 3 }).run();
        break;
      case "bold":
        chain().toggleBold().run();
        break;
      case "italic":
        chain().toggleItalic().run();
        break;
      case "strike":
        chain().toggleStrike().run();
        break;
      case "code":
        chain().toggleCode().run();
        break;
      case "bullet-list":
        chain().toggleBulletList().run();
        break;
      case "ordered-list":
        chain().toggleOrderedList().run();
        break;
      case "task-list":
        chain().toggleTaskList().run();
        break;

      case "blockquote":
        chain().toggleBlockquote().run();
        break;
      case "code-block":
        chain().toggleCodeBlock().run();
        break;
      case "horizontal-rule":
        chain().setHorizontalRule().run();
        break;
      case "undo":
        chain().undo().run();
        break;
      case "redo":
        chain().redo().run();
        break;
      case "clear-formatting":
        if (
          await confirmAction({
            title: "Clear all formatting?",
            message: "All rich-text formatting will be removed from this paste.",
            confirmLabel: "Clear formatting",
            dangerous: true
          })
        ) {
          if (editor.isDestroyed) return;
          const lines = editor.getText({ blockSeparator: "\n" }).split("\n");
          chain()
            .setContent({
              type: "doc",
              content: lines.map((text) => ({
                type: "paragraph",
                content: text ? [{ type: "text", text }] : []
              }))
            })
            .run();
        }
        break;
      case "link": {
        const current = editor.getAttributes("link").href as string | undefined;
        const href = await linkDialog.ask({
          title: current ? "Edit link" : "Add link",
          label: "Link URL",
          value: current ?? "https://",
          submitLabel: "Apply",
          allowEmpty: true
        });
        if (editor.isDestroyed || href === null) break;
        if (!href.trim()) chain().unsetLink().run();
        else if (!safeLink(href.trim()))
          showNotice("Links support only HTTP, HTTPS, email, and relative URLs.", "error");
        else chain().extendMarkRange("link").setLink({ href: href.trim() }).run();
      }
    }
  }
  function tableCommand(
    command:
      | "addRowBefore"
      | "addRowAfter"
      | "deleteRow"
      | "addColumnBefore"
      | "addColumnAfter"
      | "deleteColumn"
      | "deleteTable"
  ): void {
    editor
      .chain()
      .focus()
      [command]()
      .command(({ tr }) => {
        // GFM has exactly one header row, even after inserting or deleting the first row.
        const from = tr.selection.$from;
        for (let depth = from.depth; depth > 0; depth--) {
          const table = from.node(depth);
          if (table.type.name !== "table") continue;
          table.forEach((row, offset, index) => {
            const type = editor.schema.nodes[index === 0 ? "tableHeader" : "tableCell"]!;
            row.forEach((cell, cellOffset) => {
              if (cell.type !== type)
                tr.setNodeMarkup(from.start(depth) + offset + 1 + cellOffset, type, cell.attrs);
            });
          });
          break;
        }
        return true;
      })
      .run();
    insideTable = editor.isActive("table");
  }
  function updateCommandState(updated: Editor): void {
    insideTable = updated.isActive("table");
    activeCommands = new Set(
      [
        updated.isActive("paragraph") && "paragraph",
        updated.isActive("heading", { level: 1 }) && "heading-1",
        updated.isActive("heading", { level: 2 }) && "heading-2",
        updated.isActive("heading", { level: 3 }) && "heading-3",
        updated.isActive("bold") && "bold",
        updated.isActive("italic") && "italic",
        updated.isActive("strike") && "strike",
        updated.isActive("link") && "link",
        updated.isActive("bulletList") && "bullet-list",
        updated.isActive("orderedList") && "ordered-list",
        updated.isActive("taskList") && "task-list",
        updated.isActive("blockquote") && "blockquote",
        updated.isActive("code") && "code",
        updated.isActive("codeBlock") && "code-block"
      ].filter((command): command is string => Boolean(command))
    );
  }
  onMount(() => {
    const refresh = () => updateCommandState(editor);
    refresh();
    editor.on("transaction", refresh);
    return () => {
      editor.off("transaction", refresh);
    };
  });
</script>

<TextInputDialog bind:this={linkDialog} />

<div class="rich-text-toolbar" role="toolbar" aria-label="Rich-text formatting">
  {#each commands as item}
    {#if item.command === "table"}
      <TablePicker
        {editor}
        disabled={commandDisabled(item.command)}
        label={item.label}
        title={commandTitle(item.command, item.label)}
      />
    {:else}
      <button
        type="button"
        title={commandTitle(item.command, item.label)}
        aria-label={item.label}
        class:active={activeCommands.has(item.command)}
        aria-pressed={toggleCommands.has(item.command)
          ? activeCommands.has(item.command)
          : undefined}
        disabled={commandDisabled(item.command)}
        onclick={() => run(item.command)}
      >
        {#if item.icon}<Icon name={item.icon} />{:else}<span
            class:paragraph={item.symbolClass === "paragraph"}
            class:bold={item.symbolClass === "bold"}
            class:italic={item.symbolClass === "italic"}
            class:strike={item.symbolClass === "strike"}
            aria-hidden="true">{item.symbol}</span
          >{/if}
      </button>
    {/if}
  {/each}
  {#if insideTable}
    <div class="table-edit-controls" role="group" aria-label="Edit table">
      <button
        type="button"
        title="Add row above"
        aria-label="Add row above"
        onclick={() => tableCommand("addRowBefore")}>+R↑</button
      >
      <button
        type="button"
        title="Add row below"
        aria-label="Add row below"
        onclick={() => tableCommand("addRowAfter")}>+R↓</button
      >
      <button
        type="button"
        title="Delete row"
        aria-label="Delete row"
        onclick={() => tableCommand("deleteRow")}>−R</button
      >
      <button
        type="button"
        title="Add column left"
        aria-label="Add column left"
        onclick={() => tableCommand("addColumnBefore")}>+C←</button
      >
      <button
        type="button"
        title="Add column right"
        aria-label="Add column right"
        onclick={() => tableCommand("addColumnAfter")}>+C→</button
      >
      <button
        type="button"
        title="Delete column"
        aria-label="Delete column"
        onclick={() => tableCommand("deleteColumn")}>−C</button
      >
      <button
        type="button"
        title="Delete table"
        aria-label="Delete table"
        onclick={() => tableCommand("deleteTable")}><Icon name="trash-2" /></button
      >
    </div>
  {/if}
</div>
