<script lang="ts">
  import { getUploads, deleteUpload } from "../api";
  import { appState } from "../app/state";
  import { refreshSession } from "../app/session";
  import { createPageLoader } from "../app/pageLoader";
  import { confirmAction } from "../app/confirmations";
  import { showNotice } from "../app/notices";
  import { navigate } from "../navigation";
  import { formatByteSize, formatDate } from "../format";
  import UploadLinks from "../components/UploadLinks.svelte";
  import Link from "../components/Link.svelte";
  import Pagination from "../components/Pagination.svelte";
  import AdminFilters from "../components/AdminFilters.svelte";
  let adminView = $state("list");
  import AdminLayout from "../components/AdminLayout.svelte";
  import { uploadView, setUploadView } from "../app/uiPreferences";

  let { query, admin }: { query: URLSearchParams; admin: boolean } = $props();
  let hosting = $derived($appState.session.user ? $appState.session.hosting : undefined);
  let path = $derived(admin ? "/admin/uploads" : "/uploads");
  let data = $state<Awaited<ReturnType<typeof getUploads>>>(),
    error = $state(""),
    busy = $state(false);
  const loader = createPageLoader();
  let selected = $state<string[]>([]),
    anchor = -1;
  let chosen = $derived(data?.items.filter((i) => selected.includes(i.id)) ?? []);
  let reload = $state(0);
  $effect(() => {
    const params = new URLSearchParams(query);
    const all = admin;
    const base = path;
    void reload;
    selected = [];
    anchor = -1;
    error = "";
    return loader.load(() => getUploads(params, all), {
      success: (result) => {
        if (!result.items.length && result.pagination.page > 1) {
          params.set("page", String(Math.max(1, result.pagination.total_pages)));
          void navigate(base + "?" + params);
        } else data = result;
      },
      failure: (e) => {
        data = undefined;
        error = e instanceof Error ? e.message : "Unable to load uploads";
      }
    });
  });
  function apply(event: SubmitEvent) {
    const fields = new FormData(event.currentTarget as HTMLFormElement);
    const params = new URLSearchParams();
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
  function toggle(index: number, event: MouseEvent) {
    if (!data) return;
    const checked = (event.currentTarget as HTMLInputElement).checked;
    const from = anchor < 0 || !event.shiftKey ? index : anchor;
    const next = new Set(selected);
    for (const item of data.items.slice(Math.min(index, from), Math.max(index, from) + 1)) {
      if (checked) next.add(item.id);
      else next.delete(item.id);
    }
    selected = [...next];
    anchor = index;
  }
  async function remove() {
    const items = chosen;
    if (
      !(await confirmAction({
        title: "Delete selected uploads?",
        message: "Permanently remove " + items.length + " uploads and invalidate their links.",
        dangerous: true,
        confirmLabel: "Delete"
      }))
    )
      return;
    busy = true;
    let failed = 0;
    for (let i = 0; i < items.length; i += 4) {
      const results = await Promise.allSettled(items.slice(i, i + 4).map(deleteUpload));
      failed += results.filter((r) => r.status === "rejected").length;
    }
    if (failed) showNotice("Could not delete " + failed + " uploads. Check for changes.", "error");
    busy = false;
    reload++;
    void refreshSession().catch(() => {});
  }
  function dateValue(key: string) {
    const date = query.get(key);
    return date ? new Date(date).toLocaleDateString("sv-SE") : "";
  }
</script>

{#if admin}<AdminLayout title="All uploads">{@render library()}</AdminLayout>{:else}<section
    class="page-layout"
  >
    <div class="page-heading">
      <h1>My uploads</h1>
      {#if !admin}<div class="actions">
          {#if hosting?.image_hosting}<Link class="button" href="/uploads/new?kind=image"
              >Upload images</Link
            >{/if}
          {#if hosting?.file_hosting}<Link class="button" href="/uploads/new?kind=file"
              >Upload files</Link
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
          <Link href={path}>Clear</Link>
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
    <div class="upload-line">
      <span
        >{data.pagination.total_items} uploads{#if !admin && hosting}
          · {formatByteSize(hosting.upload_bytes)} of {formatByteSize(hosting.upload_quota_bytes)} used{/if}</span
      >
      <label class="check"
        ><input
          type="checkbox"
          disabled={!data.items.length}
          checked={!!data.items.length && chosen.length === data.items.length}
          onchange={(e) => {
            selected = e.currentTarget.checked ? (data?.items.map((i) => i.id) ?? []) : [];
            anchor = -1;
          }}
        /> Select all on page</label
      >
      <select
        aria-label="View"
        value={admin ? adminView : $uploadView}
        onchange={(e) =>
          admin
            ? (adminView = e.currentTarget.value)
            : setUploadView(e.currentTarget.value === "list" ? "list" : "grid")}
        ><option value="grid">Grid</option><option value="list">List</option></select
      >
      {#if chosen.length}<button
          class="button danger"
          disabled={busy || chosen.some((i) => !i.can_delete)}
          onclick={remove}>Delete ({chosen.length})</button
        >{/if}
    </div>
    {#if chosen.length}<UploadLinks items={chosen} />{/if}
    <div
      class="upload-library"
      class:tiles={(admin ? adminView : $uploadView) === "grid"}
      class:admin-upload-list={admin && adminView === "list"}
    >
      {#each data.items as item, index (item.id)}
        <article class="panel upload-card">
          <input
            type="checkbox"
            aria-label={"Select " + item.filename}
            checked={selected.includes(item.id)}
            onclick={(event) => toggle(index, event)}
          />
          <Link class="upload-open" href={"/uploads/" + item.id}>
            {#if item.thumbnail_url}<img
                loading="lazy"
                alt=""
                src={item.thumbnail_url}
              />{:else}<span class="upload-placeholder">File</span>{/if}
            <div class="upload-info">
              <strong>{item.title || item.filename}</strong>{#if admin && item.title}<span
                  >{item.filename}</span
                >{/if}<span>{item.visibility} · {formatByteSize(item.size_bytes)}</span><span
                >{formatDate(item.created_at)}</span
              >
            </div>
          </Link>
          {#if admin}<Link href={"/admin/uploads?owner_id=" + item.owner_id}
              >{item.owner_username ?? item.owner_id}</Link
            >{/if}
        </article>
      {:else}<p>No uploads found.</p>{/each}
    </div>
    <Pagination page={{ ...data.pagination, items: data.items }} params={query} />
  {/if}
{/snippet}
