<script lang="ts">
  import type { Upload } from "../api";
  import { formats, uploadLink } from "../app/uploadLinks";
  import { showNotice } from "../app/notices";
  let { items }: { items: Upload[] } = $props();
  let format = $state<(typeof formats)[number]>("Share page");
  let restricted = $derived(items.some((x) => x.visibility === "private"));
  let links = $derived(
    items.map((item) => uploadLink(item, restricted ? "Share page" : format)).join("\n")
  );
  async function copy() {
    try {
      await navigator.clipboard.writeText(links);
      showNotice("Copied to clipboard.");
    } catch {
      showNotice("Select the links and copy manually.", "error");
    }
  }
</script>

<div class="upload-links">
  {#if restricted}<span>Private links require sign-in.</span>{:else}
    <select aria-label="Link format" bind:value={format}
      >{#each formats as name}<option>{name}</option>{/each}</select
    >{/if}
  {#if items.length === 1}<input
      readonly
      aria-label="Share link"
      value={links}
      onclick={(e) => e.currentTarget.select()}
    />{:else}
    <textarea
      readonly
      aria-label="Share links"
      rows={Math.min(4, items.length)}
      value={links}
      onclick={(e) => e.currentTarget.select()}></textarea>{/if}
  <button type="button" class="button" onclick={copy}
    >{items.length === 1 ? "Copy link" : "Copy all (" + items.length + ")"}</button
  >
</div>
