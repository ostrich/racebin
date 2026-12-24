<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Upload } from "../api";
  import { copyWithNotice } from "../app/clipboard";
  import { uploadLink } from "../app/uploadLinks";
  import { anchoredPopover } from "./anchoredPopover";
  import Icon from "./Icon.svelte";
  import UploadLinks from "./UploadLinks.svelte";
  let {
    items,
    move,
    busy,
    clear,
    remove
  }: {
    items: Upload[];
    move?: Snippet;
    busy: boolean;
    clear: () => void;
    remove: () => void;
  } = $props();
  const menuId = $props.id();
  let trigger: HTMLButtonElement;
  function copy() {
    const links = items.map((item) => uploadLink(item, "Share page")).join("\n");
    void copyWithNotice(links, "Share links copied.", "Open link options to copy manually.");
  }
</script>

<div class="upload-selection" role="group" aria-label="Selection actions">
  <strong role="status">{items.length} selected</strong>
  <div class="upload-copy">
    <button class="button" onclick={copy} title="Copy share links" aria-label="Copy share links">
      <Icon name="copy" /><span>Copy links</span>
    </button>
    <button
      class="button"
      bind:this={trigger}
      popovertarget={menuId}
      aria-label="Link options"
      title="Link options"><Icon name="chevron-down" /></button
    >
    <div
      id={menuId}
      class="anchored-popover upload-link-options"
      popover="auto"
      use:anchoredPopover={{ trigger: () => trigger, focus: "select, input, textarea" }}
    >
      <UploadLinks {items} />
    </div>
  </div>
  {@render move?.()}
  <button
    class="button danger"
    disabled={busy || items.some((item) => !item.can_delete)}
    onclick={remove}
    aria-label="Delete selected uploads"
    title="Delete selected uploads"
  >
    <Icon name="trash-2" /><span>Delete</span>
  </button>
  <button
    class="button"
    onclick={clear}
    disabled={busy}
    aria-label="Clear selection"
    title="Clear selection (Esc)"><Icon name="x" /></button
  >
</div>
