<script lang="ts">
  import { libraryLocation } from "../app/library";
  import type { Snippet } from "svelte";
  import type { FolderOverview } from "../types";
  import {
    createFolder as createPasteFolder,
    renameFolder as renamePasteFolder,
    deleteFolder as deletePasteFolder,
    movePastes,
    createUploadFolder,
    renameUploadFolder,
    deleteUploadFolder,
    moveUploads
  } from "../api";
  import TextInputDialog from "./TextInputDialog.svelte";
  import FolderPicker from "./FolderPicker.svelte";
  import { confirmAction } from "../app/confirmations";
  import { showNotice } from "../app/notices";
  import { navigate } from "../navigation";

  let {
    library,
    folders,
    query,
    selected,
    itemCount,
    total,
    selectAll,
    reload,
    view,
    selectionActions,
    disabled = false
  }: {
    library: "pastes" | "uploads";
    folders: FolderOverview;
    query: URLSearchParams;
    selected: ReadonlySet<string>;
    itemCount: number;
    total: number;
    selectAll: (checked: boolean) => void;
    reload: () => void;
    view: Snippet;
    selectionActions?: Snippet<[Snippet, boolean]>;
    disabled?: boolean;
  } = $props();
  let api = $derived(
    library === "pastes"
      ? {
          create: createPasteFolder,
          rename: renamePasteFolder,
          remove: deletePasteFolder,
          move: movePastes
        }
      : {
          create: createUploadFolder,
          rename: renameUploadFolder,
          remove: deleteUploadFolder,
          move: moveUploads
        }
  );
  let moving = $state(false);
  let folderNameDialog: TextInputDialog;
  let location = $derived(libraryLocation(library, query, folders));
  async function createFolder(): Promise<void> {
    const name = await folderNameDialog.ask({
      title: "Create folder",
      label: "Folder name",
      maximumLength: 100,
      submitLabel: "Create folder"
    });
    if (!name) return;
    try {
      const folder = await api.create(name);
      await navigate(folderUrl(folder.id));
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to create folder", "error");
    }
  }

  async function renameFolder(id: number, current: string): Promise<void> {
    const name = await folderNameDialog.ask({
      title: "Rename folder",
      label: "Folder name",
      value: current,
      maximumLength: 100,
      submitLabel: "Rename"
    });
    if (!name || name === current) return;
    try {
      await api.rename(id, name);
      reload();
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to rename folder", "error");
    }
  }

  async function deleteFolder(id: number, name: string): Promise<void> {
    if (
      !(await confirmAction({
        title: `Delete “${name}”?`,
        message: `The folder will be deleted and its ${library} will move to Uncategorized.`,
        confirmLabel: "Delete folder",
        dangerous: true
      }))
    )
      return;
    try {
      await api.remove(id);
      if (location.id === id) await navigate(folderUrl(undefined, true));
      else reload();
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to delete folder", "error");
    }
  }

  function folderUrl(id?: number, uncategorized = false): string {
    const params = new URLSearchParams(query);
    params.delete("page");
    params.delete("folder_id");
    params.delete("unfiled");
    if (id) params.set("folder_id", String(id));
    if (uncategorized) params.set("unfiled", "true");
    return `/${library}${params.size ? `?${params}` : ""}`;
  }

  function browseFolder(folderId: number | null, browseUnfiled: boolean): void {
    void navigate(folderId ? folderUrl(folderId) : folderUrl(undefined, browseUnfiled));
  }

  async function moveSelected(folderId: number | null): Promise<void> {
    if (!selected.size || moving) return;
    moving = true;
    try {
      await api.move({
        ids: [...selected],
        folder_id: folderId
      });
      selectAll(false);
      reload();
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : `Unable to move ${library}`, "error");
    } finally {
      moving = false;
    }
  }
</script>

{#snippet movePicker()}
  <FolderPicker
    {library}
    overview={folders}
    mode="move"
    label={!selectionActions && selected.size ? `Move ${selected.size}` : "Move"}
    disabled={!selected.size || moving || disabled}
    onselect={(folderId) => {
      void moveSelected(folderId);
    }}
  />
{/snippet}
<TextInputDialog bind:this={folderNameDialog} />
<div class="library-selection-bar" class:selection-active={selectionActions && selected.size > 0}>
  {#if selectionActions && selected.size}
    {@render selectionActions(movePicker, moving)}
  {:else}
    <div class="library-folder-controls">
      <FolderPicker
        {library}
        overview={folders}
        mode="browse"
        label={location.label}
        currentFolderId={location.id}
        unfiled={location.unfiled}
        onselect={browseFolder}
        oncreate={createFolder}
        onrename={renameFolder}
        ondelete={deleteFolder}
      />
      {@render movePicker()}
    </div>
  {/if}
  {@render view()}
  <label class="library-select-all"
    ><input
      indeterminate={selected.size > 0 && selected.size < itemCount}
      type="checkbox"
      disabled={!itemCount || disabled || moving}
      checked={itemCount > 0 && selected.size === itemCount}
      onchange={(event) => selectAll(event.currentTarget.checked)}
    /> Select all on page</label
  >
  <span class="result-count">{total} {total === 1 ? library.slice(0, -1) : library}</span>
</div>
