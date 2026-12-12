<script lang="ts">
  import { onMount } from "svelte";
  import { Editor } from "@tiptap/core";
  import { editorExtensions } from "./extensions";
  import { serializeMarkdown } from "./serializeMarkdown";
  import Toolbar from "./Toolbar.svelte";
  let { markdown = $bindable() }: { markdown: string } = $props();
  let editor = $state.raw<Editor>();
  let element: HTMLDivElement;
  onMount(() => {
    const original = markdown;
    const instance: Editor = new Editor({
      element,
      extensions: editorExtensions(),
      content: markdown,
      contentType: "markdown",
      editorProps: {
        attributes: { class: "rich-text-content", "aria-label": "Rich-text paste content" }
      },
      onUpdate: ({ editor: updated }) => {
        markdown = updated.state.doc.eq(initialDocument)
          ? original
          : serializeMarkdown(updated.state.doc);
      }
    });
    const initialDocument = instance.state.doc;
    editor = instance;
    return () => instance.destroy();
  });
</script>

{#if editor}<Toolbar {editor} />{/if}
<div bind:this={element} class="rich-text-editor" data-editor-ready={!!editor}></div>
