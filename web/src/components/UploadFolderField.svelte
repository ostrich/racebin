<script lang="ts">
  import { listUploadFolders } from "../api";
  import { loadQuery, cachedQuery } from "../app/queryCache";
  import { createPageLoader } from "../app/pageLoader";
  import type { FolderOverview } from "../types";
  import FolderSelect from "./FolderSelect.svelte";
  let { value = $bindable() }: { value: string } = $props();
  let folders = $state(cachedQuery<FolderOverview>("/upload-folders")?.items);
  let error = $state(false);
  const loader = createPageLoader();
  $effect(() =>
    loader.load(() => loadQuery("/upload-folders", listUploadFolders), {
      success: (result) => (folders = result.items),
      failure: () => (error = true)
    })
  );
</script>

{#if error}<span role="alert">Unable to load upload folders.</span>
{:else if folders}<FolderSelect {folders} bind:value />
{:else}<label class="field"
    ><span>Folder</span><select disabled><option>Loading…</option></select></label
  >{/if}
