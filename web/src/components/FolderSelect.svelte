<script lang="ts">
  import type { Folder } from "../types";
  let { folders, value = $bindable() }: { folders: Folder[]; value: string } = $props();
</script>

<label class="field folder-field">
  <span>Folder</span>
  <select bind:value>
    <option value="">Uncategorized</option>
    {#if value && !folders.some((folder) => String(folder.id) === value)}
      <option {value} disabled>Folder unavailable</option>
    {/if}
    {#each folders as folder}<option value={String(folder.id)}>{folder.name}</option>{/each}
  </select>
</label>
