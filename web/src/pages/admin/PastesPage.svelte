<script lang="ts">
  import BulkList from "../../components/BulkList.svelte";
  import { deletePaste, listAdminPastes } from "../../api";
  import AdminLayout from "../../components/AdminLayout.svelte";
  import Pagination from "../../components/Pagination.svelte";
  import PasteFilters from "../../components/PasteFilters.svelte";
  import PasteRows from "../../components/PasteRows.svelte";
  import { showNotice } from "../../app/notices";
  import { createPageLoader } from "../../app/pageLoader";
  import { cachedQuery, loadQuery } from "../../app/queryCache";
  import { navigate } from "../../navigation";
  import { appState } from "../../app/state";
  import type { Page, Paste } from "../../types";

  let { query }: { query: URLSearchParams } = $props();
  function pastePath(requestedQuery: URLSearchParams): string {
    const params = new URLSearchParams(requestedQuery);
    if (params.has("search")) {
      params.set("q", params.get("search") ?? "");
      params.delete("search");
    }
    for (const key of ["created_after", "created_before"]) {
      const value = params.get(key);
      if (value && Number.isFinite(Number(value))) {
        params.set(key, new Date(Number(value) * 1000).toISOString());
      }
    }
    params.set("page_size", String($appState.config.max_page_size));
    return `/admin/pastes?${params}`;
  }

  function initialState(): {
    page: Page<Paste> | null;
    query: URLSearchParams;
  } {
    const requestedQuery = new URLSearchParams(query);
    const cachedPage = cachedQuery<Page<Paste>>(pastePath(requestedQuery));
    const complete = Boolean(cachedPage);
    return {
      page: complete ? (cachedPage ?? null) : null,
      query: complete ? requestedQuery : new URLSearchParams()
    };
  }

  const initial = initialState();
  let page = $state<Page<Paste> | null>(initial.page);
  let appliedQuery = $state(initial.query);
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
    const requestedPastePath = pastePath(requestedQuery);
    const cachedPage = cachedQuery<Page<Paste>>(requestedPastePath);
    if (cachedPage) {
      page = cachedPage;
      appliedQuery = requestedQuery;
      error = "";
    }
    return pageLoader.load(
      () =>
        loadQuery(requestedPastePath, () =>
          listAdminPastes(new URLSearchParams(requestedPastePath.split("?")[1]))
        ),
      {
        success: (result) => {
          if (result.page > 1 && !result.items.length) {
            requestedQuery.set("page", String(Math.max(1, result.total_pages)));
            void navigate("/admin/pastes?" + requestedQuery, { replace: true });
            return;
          }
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
      }
    );
  });

  function pasteRemoved(paste: Paste): void {
    if (!page) return;
    const totalItems = Math.max(0, page.total_items - 1);
    const totalPages = Math.max(1, Math.ceil(totalItems / page.page_size));
    page = {
      ...page,
      items: page.items.filter((candidate) => candidate.id !== paste.id),
      total_items: totalItems,
      total_pages: totalPages
    };
    if (page.page > totalPages) {
      const params = new URLSearchParams(appliedQuery);
      if (totalPages > 1) params.set("page", String(totalPages));
      else params.delete("page");
      void navigate(`/admin/pastes${params.size ? `?${params}` : ""}`);
    }
  }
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
          onremoved={pasteRemoved}
        />
      {/snippet}</BulkList
    ><Pagination {page} params={appliedQuery} />
  {:else if error}<div class="empty compact"><p>{error}</p></div>
  {:else}<p class="muted">Loading pastes…</p>{/if}
</AdminLayout>
