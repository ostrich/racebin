<script lang="ts">
  import { libraryLocation } from "../app/library";
  import { listFolders } from "../api";
  import LibraryToolbar from "../components/LibraryToolbar.svelte";
  import Icon from "../components/Icon.svelte";
  import Link from "../components/Link.svelte";
  import Pagination from "../components/Pagination.svelte";
  import PasteFilters from "../components/PasteFilters.svelte";
  import PasteRows from "../components/PasteRows.svelte";
  import { showNotice } from "../app/notices";
  import { selectRange } from "../app/selection";
  import { correctPage } from "../app/pagination";
  import { createPageLoader } from "../app/pageLoader";
  import { pasteQuery } from "../app/pasteQuery";
  import { cachedQuery, loadQuery } from "../app/queryCache";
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

  let location = $derived(libraryLocation("pastes", appliedQuery, folders));
  let folderNames = $derived(
    new Map((folders?.items ?? []).map((folder) => [folder.id, folder.name]))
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

{#snippet viewSwitch()}<div
    class="library-view-switch segmented-control"
    role="group"
    aria-label="Paste view"
  >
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
  </div>{/snippet}

<section class:paste-workspace={mine} aria-busy={loading}>
  <div class="paste-workspace-main">
    <div class="page-layout">
      <div class="page-heading">
        <div>
          <h1>{mine ? location.label : "Explore"}</h1>
        </div>
        {#if mine}<div class="page-heading-actions">
            <Link
              class="button primary"
              href={`/pastes/new${location.id ? `?folder_id=${location.id}` : ""}`}
              ><Icon name="plus" /> New paste</Link
            >
          </div>{/if}
      </div>
      <PasteFilters params={appliedQuery} mode={mine ? "mine" : "explore"} />
    </div>
    {#if page}
      {#if mine && folders}
        <LibraryToolbar
          library="pastes"
          {folders}
          query={appliedQuery}
          {selected}
          itemCount={page.items.length}
          total={page.total_items}
          view={viewSwitch}
          reload={() => reloadToken++}
          selectAll={(checked) => {
            anchor = undefined;
            selected = new Set(checked ? page?.items.map((item) => item.id) : []);
          }}
        />
      {:else if !mine}
        <div class="paste-display-bar">
          <span class="result-count"
            >{page.total_items} paste{page.total_items === 1 ? "" : "s"}</span
          >
          {@render viewSwitch()}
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
