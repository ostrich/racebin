<script lang="ts">
  import { libraryLocation } from "../app/library";
  import { selectRange, countBatchFailures } from "../app/selection";
  import LibraryToolbar from "../components/LibraryToolbar.svelte";
  import type { FolderOverview } from "../types";
  import { loadQuery } from "../app/queryCache";
  import { getUploads, deleteUpload, listUploadFolders } from "../api";
  import { appState } from "../app/state";
  import { refreshSession } from "../app/session";
  import { correctPage } from "../app/pagination";
  import { createPageLoader } from "../app/pageLoader";
  import { confirmAction } from "../app/confirmations";
  import { showNotice } from "../app/notices";
  import { navigate } from "../navigation";
  import { formatByteSize, formatDate } from "../format";
  import type { Snippet } from "svelte";
  import UploadSelection from "../components/UploadSelection.svelte";
  import Icon from "../components/Icon.svelte";
  import Link from "../components/Link.svelte";
  import Pagination from "../components/Pagination.svelte";
  import AdminFilters from "../components/AdminFilters.svelte";
  let adminView = $state("list");
  import AdminLayout from "../components/AdminLayout.svelte";
  import { uploadView, setUploadView } from "../app/uiPreferences";

  let { query, admin }: { query: URLSearchParams; admin: boolean } = $props();
  let hosting = $derived($appState.session.user ? $appState.session.hosting : undefined);
  let path = $derived(admin ? "/admin/uploads" : "/uploads");
  let folders = $state<FolderOverview>();
  let appliedQuery = $state(new URLSearchParams());
  let location = $derived(libraryLocation("uploads", appliedQuery, folders));
  let folderParam = $derived(location.id ? "&folder_id=" + location.id : "");
  let data = $state<Awaited<ReturnType<typeof getUploads>>>(),
    error = $state(""),
    busy = $state(false);
  const loader = createPageLoader();
  let selected = $state(new Set<string>());
  let anchor: string | undefined;
  let chosen = $derived(data?.items.filter((i) => selected.has(i.id)) ?? []);
  let reload = $state(0);
  $effect(() => {
    const params = new URLSearchParams(query);
    const all = admin;
    void reload;
    selected = new Set();
    anchor = undefined;
    error = "";
    return loader.load(
      () =>
        Promise.all([
          getUploads(params, all),
          all ? undefined : loadQuery("/upload-folders", listUploadFolders)
        ]),
      {
        success: ([result, overview]) => {
          if (correctPage(result.pagination, params)) return;
          data = result;
          folders = overview;
          appliedQuery = params;
        },
        failure: (e) => {
          data = undefined;
          error = e instanceof Error ? e.message : "Unable to load uploads";
        }
      }
    );
  });
  function apply(event: SubmitEvent) {
    const fields = new FormData(event.currentTarget as HTMLFormElement);
    const params = new URLSearchParams();
    if (!admin)
      for (const key of ["folder_id", "unfiled"]) {
        const current = query.get(key);
        if (current) params.set(key, current);
      }
    for (const [name, value] of fields) {
      if (!value) continue;
      params.set(
        name,
        name.startsWith("created_")
          ? new Date(String(value) + "T00:00:00").toISOString()
          : String(value)
      );
    }
    void navigate(path + (params.size ? "?" + params : ""));
  }
  function toggle(id: string, event: MouseEvent) {
    if (!data) return;
    selected = selectRange(
      data.items,
      selected,
      event.shiftKey ? anchor : undefined,
      id,
      !selected.has(id)
    );
    anchor = id;
  }
  function selectModified(id: string, event: MouseEvent) {
    if (event.ctrlKey || event.metaKey || event.shiftKey) {
      event.preventDefault();
      toggle(id, event);
    }
  }
  function escapeSelection(event: KeyboardEvent) {
    if (
      event.key !== "Escape" ||
      !selected.size ||
      event.defaultPrevented ||
      document.querySelector(":popover-open, dialog[open]")
    )
      return;
    selectAll(false);
  }
  async function remove() {
    const items = chosen;
    if (
      !(await confirmAction({
        title: "Delete selected uploads?",
        message:
          items.length === 1
            ? "Permanently remove this upload and invalidate its links."
            : `Permanently remove ${items.length} uploads and invalidate their links.`,
        dangerous: true,
        confirmLabel: "Delete"
      }))
    )
      return;
    busy = true;
    const failed = await countBatchFailures(items, deleteUpload);
    if (failed) showNotice("Could not delete " + failed + " uploads. Check for changes.", "error");
    busy = false;
    reload++;
    void refreshSession().catch(() => {});
  }
  function dateValue(key: string) {
    const date = query.get(key);
    return date ? new Date(date).toLocaleDateString("sv-SE") : "";
  }
  function selectAll(checked: boolean) {
    selected = new Set(checked ? data?.items.map((i) => i.id) : []);
    anchor = undefined;
  }
</script>

<svelte:window onkeydown={escapeSelection} />
{#snippet viewSwitch()}
  <select
    class="library-view-switch"
    aria-label="View"
    value={admin ? adminView : $uploadView}
    onchange={(e) =>
      admin
        ? (adminView = e.currentTarget.value)
        : setUploadView(e.currentTarget.value === "list" ? "list" : "grid")}
    ><option value="grid">Grid</option><option value="list">List</option></select
  >
{/snippet}
{#snippet selectionActions(move?: Snippet, moving = false)}
  <UploadSelection
    items={chosen}
    {move}
    busy={busy || moving}
    clear={() => selectAll(false)}
    {remove}
  />
{/snippet}

{#if admin}<AdminLayout title="All uploads">{@render library()}</AdminLayout>{:else}<section
    class="page-layout"
  >
    <div class="page-heading">
      <h1>{location.label}</h1>
      {#if !admin}<div class="actions">
          {#if hosting?.image_hosting}<Link
              class="button"
              href={"/uploads/new?kind=image" + folderParam}>Upload images</Link
            >{/if}
          {#if hosting?.file_hosting}<Link
              class="button"
              href={"/uploads/new?kind=file" + folderParam}>Upload files</Link
            >{/if}
        </div>{/if}
    </div>
    <div class="section-content">{@render library()}</div>
  </section>{/if}
{#snippet library()}
  {#if admin}<AdminFilters
      {query}
      searchKey="q"
      placeholder="Filename, title or ID"
      owners={new Map(data?.items.map((i) => [i.owner_id, i.owner_username ?? String(i.owner_id)]))}
      filters={[
        {
          key: "kind",
          label: "Type",
          options: [
            ["image", "Images"],
            ["file", "Files"]
          ]
        },
        { key: "owner_id", label: "Owner" },
        {
          key: "visibility",
          label: "Visibility",
          options: [
            ["private", "Private"],
            ["unlisted", "Unlisted"]
          ]
        },
        {
          key: "expiration",
          label: "Expiration",
          options: [
            ["never", "Never"],
            ["scheduled", "Scheduled"]
          ]
        },
        { key: "created_after", label: "Created from", type: "date" },
        { key: "created_before", label: "Created before", type: "date" },
        { key: "min_size_bytes", label: "Min bytes", type: "number" },
        { key: "max_size_bytes", label: "Max bytes", type: "number" }
      ]}
      sorts={[
        ["newest", "Newest"],
        ["oldest", "Oldest"],
        ["largest", "Largest"],
        ["smallest", "Smallest"],
        ["name", "Filename"]
      ]}
    />
  {:else}
    {#key query.toString()}
      <form
        class="stack"
        onsubmit={(event) => {
          event.preventDefault();
          apply(event);
        }}
      >
        <div class="upload-options">
          <label class="field"
            ><span>Search</span><input
              name="q"
              placeholder="Filename, title or ID"
              value={query.get("q") ?? ""}
            /></label
          >
          <label class="field"
            ><span>Type</span><select name="kind" value={query.get("kind") ?? ""}
              ><option value="">All</option><option value="image">Images</option><option
                value="file">Files</option
              ></select
            ></label
          >
          <label class="field"
            ><span>Sort</span><select name="sort" value={query.get("sort") ?? ""}
              ><option value="">Newest</option><option value="oldest">Oldest</option><option
                value="largest">Largest</option
              ><option value="smallest">Smallest</option><option value="name">Filename</option
              ></select
            ></label
          >
          <button class="button primary">Apply</button>
          <Link
            href={location.id
              ? path + "?folder_id=" + location.id
              : location.unfiled
                ? path + "?unfiled=true"
                : path}>Clear</Link
          >
        </div>
        <details
          open={[
            "owner_id",
            "visibility",
            "expiration",
            "created_after",
            "created_before",
            "min_size_bytes",
            "max_size_bytes"
          ].some((k) => query.has(k))}
        >
          <summary>More filters</summary>
          <div class="upload-options">
            <label class="field"
              ><span>Visibility</span><select
                name="visibility"
                value={query.get("visibility") ?? ""}
                ><option value="">Any</option><option value="unlisted">Unlisted</option><option
                  value="private">Private</option
                ></select
              ></label
            >
            <label class="field"
              ><span>Expiration</span><select
                name="expiration"
                value={query.get("expiration") ?? ""}
                ><option value="">Any</option><option value="never">Never</option><option
                  value="scheduled">Scheduled</option
                ></select
              ></label
            >
            <label class="field"
              ><span>Created from</span><input
                type="date"
                name="created_after"
                value={dateValue("created_after")}
              /></label
            >
            <label class="field"
              ><span>Created before</span><input
                type="date"
                name="created_before"
                value={dateValue("created_before")}
              /></label
            >
            <label class="field"
              ><span>Min bytes</span><input
                type="number"
                min="0"
                name="min_size_bytes"
                value={query.get("min_size_bytes")}
              /></label
            >
            <label class="field"
              ><span>Max bytes</span><input
                type="number"
                min="0"
                name="max_size_bytes"
                value={query.get("max_size_bytes")}
              /></label
            >
          </div>
        </details>
      </form>
    {/key}{/if}
  {#if error}<p role="alert">{error}</p>{:else if data}
    {#if !admin && folders}
      <LibraryToolbar
        library="uploads"
        {folders}
        query={appliedQuery}
        {selected}
        itemCount={data.items.length}
        total={data.pagination.total_items}
        {selectAll}
        reload={() => reload++}
        view={viewSwitch}
        {selectionActions}
        disabled={busy}
      />
    {:else}
      <div class="admin-upload-controls" class:selection-active={chosen.length > 0}>
        {#if chosen.length}{@render selectionActions()}{:else}<span
            >{data.pagination.total_items} uploads</span
          >{/if}
        <label class="check"
          ><input
            type="checkbox"
            disabled={!data.items.length}
            indeterminate={chosen.length > 0 && chosen.length < data.items.length}
            checked={!!data.items.length && chosen.length === data.items.length}
            onchange={(e) => selectAll(e.currentTarget.checked)}
          /> Select all on page</label
        >
        {@render viewSwitch()}
      </div>
    {/if}
    <div
      class="upload-library"
      class:selecting={chosen.length > 0}
      class:tiles={(admin ? adminView : $uploadView) === "grid"}
      class:admin-upload-list={admin && adminView === "list"}
    >
      {#each data.items as item (item.id)}
        {@const kind = item.kind === "image" ? "image" : "file"}
        <article class="panel upload-card" class:selected={selected.has(item.id)}>
          <input
            class="upload-hit"
            type="checkbox"
            aria-label={"Select " + item.filename}
            checked={selected.has(item.id)}
            onclick={(event) => toggle(item.id, event)}
          />
          <span class="upload-mark" aria-hidden="true"><Icon name="check" /></span>
          <Link
            class="upload-open"
            inert={chosen.length > 0}
            onclickcapture={(event: MouseEvent) => selectModified(item.id, event)}
            href={"/uploads/" + item.id}
          >
            {#if item.thumbnail_url}<img
                loading="lazy"
                alt=""
                src={item.thumbnail_url}
              />{:else}<span class="upload-placeholder"><Icon name={kind} /></span>{/if}
            <div class="upload-info">
              <strong>{item.title || item.filename}</strong>{#if admin && item.title}<span
                  >{item.filename}</span
                >{/if}
              <div class="upload-meta">
                <span class="meta-badge"
                  ><Icon name={kind} />{kind === "image" ? "Image" : "File"}</span
                >
                <span>{item.visibility} · {formatByteSize(item.size_bytes)}</span>
              </div>
              <span>{formatDate(item.created_at)}</span>
            </div>
          </Link>
          {#if admin}<Link
              inert={chosen.length > 0}
              href={"/admin/uploads?owner_id=" + item.owner_id}
              >{item.owner_username ?? item.owner_id}</Link
            >{/if}
        </article>
      {:else}<p>No uploads found.</p>{/each}
    </div>
    <Pagination page={{ ...data.pagination, items: data.items }} params={appliedQuery} />
    {#if !admin && hosting}<p class="muted">
        {formatByteSize(hosting.upload_bytes)} of {formatByteSize(hosting.upload_quota_bytes)} used
      </p>{/if}
  {/if}
{/snippet}
