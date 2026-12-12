<script lang="ts">
  import BulkList from "../../components/BulkList.svelte";
  import { deletePaste } from "../../api";
  import AdminLayout from "../../components/AdminLayout.svelte";
  import Pagination from "../../components/Pagination.svelte";
  import PasteFilters from "../../components/PasteFilters.svelte";
  import PasteRows from "../../components/PasteRows.svelte";
  import { showNotice } from "../../app/notices";
  import { correctPage } from "../../app/pagination";
  import { createPageLoader } from "../../app/pageLoader";
  import { pasteQuery } from "../../app/pasteQuery";

  import { appState } from "../../app/state";
  import type { Page, Paste } from "../../types";

  let { query }: { query: URLSearchParams } = $props();
  function request() {
    return pasteQuery(query, "admin", $appState.config.max_page_size);
  }
  const initial = () => ({ cached: request().cached, query: new URLSearchParams(query) });
  const first = initial();
  let page = $state<Page<Paste> | null>(first.cached ?? null);
  let appliedQuery = $state(first.cached ? first.query : new URLSearchParams());
  let loading = $state(false);
  let error = $state("");
  let ownerNames = $derived(
    new Map(
      page?.items
        .filter((paste) => paste.owner_id && paste.owner_username)
        .map((paste) => [paste.owner_id!, paste.owner_username!]) ?? []
    )
  );
  let revision = $state(0);
  const pageLoader = createPageLoader();

  $effect(() => {
    void revision;
    const requestedQuery = new URLSearchParams(query);
    loading = true;
    const pending = request();
    const cachedPage = pending.cached;
    if (pending.invalid) {
      page = null;
      appliedQuery = requestedQuery;
    }
    if (cachedPage) {
      page = cachedPage;
      appliedQuery = requestedQuery;
      error = "";
    }
    return pageLoader.load(pending.load, {
      success: (result) => {
        if (correctPage(result, requestedQuery)) return;
        page = result;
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
    });
  });
</script>

<AdminLayout title="All pastes" loading={loading && !page}>
  <PasteFilters params={appliedQuery} mode="admin" {ownerNames} />
  {#if page}
    <BulkList
      items={page.items}
      total={page.total_items}
      noun="paste"
      actions={[
        {
          label: "Delete pastes",
          message: "Permanently delete these pastes and their attachments.",
          each: async (p) => {
            if (!p._etag) throw new Error("Missing revision");
            await deletePaste(p.id, p._etag);
          }
        }
      ]}
      refresh={() => revision++}
      >{#snippet children(checkbox)}
        <PasteRows
          {checkbox}
          items={page?.items ?? []}
          context="admin"
          manage
          filterable
          {ownerNames}
          onremoved={() => revision++}
        />
      {/snippet}</BulkList
    ><Pagination {page} params={appliedQuery} />
  {:else if error}<div class="empty compact"><p>{error}</p></div>
  {:else}<p class="muted">Loading pastes…</p>{/if}
</AdminLayout>
