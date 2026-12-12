<script lang="ts">
  import {
    createFolder as createFolderRequest,
    deleteFolder as deleteFolderRequest,
    listFolders,
    movePastes,
    renameFolder as renameFolderRequest
  } from "../api";
  import TextInputDialog from "../components/TextInputDialog.svelte";
  import FolderPicker from "../components/FolderPicker.svelte";
  import Icon from "../components/Icon.svelte";
  import Link from "../components/Link.svelte";
  import Pagination from "../components/Pagination.svelte";
  import PasteFilters from "../components/PasteFilters.svelte";
  import PasteRows from "../components/PasteRows.svelte";
  import { confirmAction } from "../app/confirmations";
  import { showNotice } from "../app/notices";
  import { selectRange } from "../app/selection";
  import { correctPage } from "../app/pagination";
  import { createPageLoader } from "../app/pageLoader";
  import { pasteQuery } from "../app/pasteQuery";
  import { cachedQuery, loadQuery } from "../app/queryCache";
  import { navigate } from "../navigation";
  import type { FolderOverview, Page, Paste } from "../types";
  import { setPasteListView, uiPreferences } from "../app/uiPreferences";

  let { mine, query }: { mine: boolean; query: URLSearchParams } = $props();
  function request() {
    const pastes = pasteQuery(query, mine ? "mine" : "public");
    const folders = mine ? cachedQuery<FolderOverview>("/folders") : null;
    const complete = pastes.cached && (!mine || folders);
    return {
      pastes,
      page: complete ? pastes.cached! : null,
      folders: complete ? (folders ?? null) : null,
      query: new URLSearchParams(query)
    };
  }
  const initial = request();
  let page = $state<Page<Paste> | null>(initial.page);
  let error = $state("");
  let folders = $state<FolderOverview | null>(initial.folders);
  let appliedQuery = $state(initial.page ? initial.query : new URLSearchParams());
  let loading = $state(false);
  let reloadToken = $state(0);
  let selected = $state(new Set<string>());
  let anchor: string | undefined;
  let folderNameDialog: TextInputDialog;
  let currentFolderId = $derived(
    appliedQuery.get("folder_id") ? Number(appliedQuery.get("folder_id")) : null
  );
  let unfiled = $derived(appliedQuery.get("unfiled") === "true");
  let folderNames = $derived(
    new Map((folders?.items ?? []).map((folder) => [folder.id, folder.name]))
  );
  let currentFolderName = $derived(
    unfiled
      ? "Uncategorized"
      : currentFolderId
        ? (folderNames.get(currentFolderId) ?? "Folder")
        : "My pastes"
  );
  const pageLoader = createPageLoader();

  function selectPaste(id: string, checked: boolean, extend: boolean) {
    if (!page) return;
    selected = selectRange(page.items, selected, extend ? anchor : undefined, id, checked);
    if (!extend || !anchor) anchor = id;
  }

  $effect(() => {
    reloadToken;
    anchor = undefined;
    const pending = request();
    const requestedQuery = pending.query;
    loading = true;
    if (pending.page || pending.pastes.invalid) {
      page = pending.page;
      folders = pending.folders;
      appliedQuery = requestedQuery;
      selected = new Set();
      error = "";
    }
    return pageLoader.load(
      () =>
        Promise.all([
          pending.pastes.load(),
          mine && !pending.pastes.invalid
            ? loadQuery("/folders", listFolders)
            : Promise.resolve(null)
        ]),
      {
        success: ([result, loadedFolders]) => {
          if (correctPage(result, requestedQuery)) return;
          anchor = undefined;
          const sameQuery = appliedQuery.toString() === requestedQuery.toString();
          selected = new Set(
            sameQuery
              ? result.items.filter((item) => selected.has(item.id)).map((item) => item.id)
              : []
          );
          page = result;
          folders = loadedFolders;
          appliedQuery = requestedQuery;
          error = "";
        },
        failure: (reason) => {
          const message = reason instanceof Error ? reason.message : "Unable to load pastes";
          if (!page) error = message;
          showNotice(message, "error");
        },
        settled: () => {
          loading = false;
        }
      }
    );
  });

  async function createFolder(): Promise<void> {
    const name = await folderNameDialog.ask({
      title: "Create folder",
      label: "Folder name",
      maximumLength: 64,
      submitLabel: "Create folder"
    });
    if (!name) return;
    try {
      const folder = await createFolderRequest(name);
      await navigate(`/pastes?folder_id=${folder.id}`);
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to create folder", "error");
    }
  }

  async function renameFolder(id: number, current: string): Promise<void> {
    const name = await folderNameDialog.ask({
      title: "Rename folder",
      label: "Folder name",
      value: current,
      maximumLength: 64,
      submitLabel: "Rename"
    });
    if (!name || name === current) return;
    try {
      await renameFolderRequest(id, name);
      if (folders)
        folders = {
          ...folders,
          items: folders.items.map((folder) => (folder.id === id ? { ...folder, name } : folder))
        };
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to rename folder", "error");
    }
  }

  async function deleteFolder(id: number, name: string): Promise<void> {
    if (
      !(await confirmAction({
        title: `Delete “${name}”?`,
        message: "The folder will be deleted and its pastes will move to Uncategorized.",
        confirmLabel: "Delete folder",
        dangerous: true
      }))
    )
      return;
    try {
      await deleteFolderRequest(id);
      if (currentFolderId === id) await navigate("/pastes?unfiled=true");
      else reloadToken += 1;
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to delete folder", "error");
    }
  }

  function folderUrl(id?: number, uncategorized = false): string {
    const params = new URLSearchParams(appliedQuery);
    params.delete("page");
    params.delete("folder_id");
    params.delete("unfiled");
    if (id) params.set("folder_id", String(id));
    if (uncategorized) params.set("unfiled", "true");
    return `/pastes${params.size ? `?${params}` : ""}`;
  }

  function browseFolder(folderId: number | null, browseUnfiled: boolean): void {
    void navigate(folderId ? folderUrl(folderId) : folderUrl(undefined, browseUnfiled));
  }

  async function moveSelected(folderId: number | null): Promise<void> {
    if (!selected.size) return;
    try {
      await movePastes({
        ids: [...selected],
        folder_id: folderId
      });
      selected = new Set();
      reloadToken += 1;
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to move pastes", "error");
    }
  }

  function pasteRemoved(paste: Paste) {
    if (page?.items.some((item) => item.id === paste.id)) {
      page = {
        ...page,
        items: page.items.filter((item) => item.id !== paste.id),
        total_items: page.total_items - 1
      };
      const remaining = new Set(selected);
      remaining.delete(paste.id);
      selected = remaining;
    }
    reloadToken++;
  }
</script>

<TextInputDialog bind:this={folderNameDialog} />

<section class:paste-workspace={mine} aria-busy={loading}>
  <div class="paste-workspace-main">
    <div class="page-layout">
      <div class="page-heading">
        <div>
          <h1>{mine ? currentFolderName : "Explore"}</h1>
        </div>
        {#if mine}<div class="page-heading-actions">
            <Link
              class="button primary"
              href={`/pastes/new${currentFolderId ? `?folder_id=${currentFolderId}` : ""}`}
              ><Icon name="plus" /> New paste</Link
            >
          </div>{/if}
      </div>
      <PasteFilters params={appliedQuery} mode={mine ? "mine" : "explore"} />
    </div>
    {#if page}
      {#if mine && folders}
        <div class="paste-selection-bar">
          <div class="paste-folder-controls">
            <FolderPicker
              overview={folders}
              mode="browse"
              label={currentFolderName}
              {currentFolderId}
              {unfiled}
              onselect={browseFolder}
              oncreate={createFolder}
              onrename={renameFolder}
              ondelete={deleteFolder}
            />
            <FolderPicker
              overview={folders}
              mode="move"
              label={selected.size ? `Move ${selected.size}` : "Move"}
              disabled={!selected.size}
              onselect={(folderId) => {
                void moveSelected(folderId);
              }}
            />
          </div>
          <div class="paste-view-switch segmented-control" role="group" aria-label="Paste view">
            <button
              type="button"
              aria-pressed={$uiPreferences.pasteListView === "normal"}
              onclick={() => setPasteListView("normal")}>Normal</button
            >
            <button
              type="button"
              aria-pressed={$uiPreferences.pasteListView === "compact"}
              onclick={() => setPasteListView("compact")}>Compact</button
            >
          </div>
          <label class="select-all-pastes"
            ><input
              indeterminate={selected.size > 0 && selected.size < page.items.length}
              type="checkbox"
              disabled={!page.items.length}
              checked={page.items.length > 0 && selected.size === page.items.length}
              onchange={(event) => {
                anchor = undefined;
                selected = event.currentTarget.checked
                  ? new Set(page?.items.map((item) => item.id))
                  : new Set();
              }}
            /> Select all on page</label
          >
          <span class="result-count"
            >{page.total_items} paste{page.total_items === 1 ? "" : "s"}</span
          >
        </div>
      {:else if !mine}
        <div class="paste-display-bar">
          <span class="result-count"
            >{page.total_items} paste{page.total_items === 1 ? "" : "s"}</span
          >
          <div class="paste-view-switch segmented-control" role="group" aria-label="Paste view">
            <button
              type="button"
              aria-pressed={$uiPreferences.pasteListView === "normal"}
              onclick={() => setPasteListView("normal")}>Normal</button
            >
            <button
              type="button"
              aria-pressed={$uiPreferences.pasteListView === "compact"}
              onclick={() => setPasteListView("compact")}>Compact</button
            >
          </div>
        </div>
      {/if}
      <PasteRows
        items={page.items}
        manage={mine}
        filterable
        selectable={mine}
        context={mine ? "workspace" : "public"}
        view={$uiPreferences.pasteListView}
        {selected}
        onselect={selectPaste}
        folderNames={mine ? folderNames : undefined}
        onremoved={mine ? pasteRemoved : undefined}
      />
      <Pagination {page} params={appliedQuery} />
    {:else if error}
      <div class="empty compact"><p>{error}</p></div>
    {:else}
      <p class="muted">Loading pastes…</p>
    {/if}
  </div>
</section>
