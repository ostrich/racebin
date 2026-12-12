<script lang="ts">
  import { deleteAdminApiKey, listAdminApiKeys, updateAdminApiKey } from "../../api";
  import AdminLayout from "../../components/AdminLayout.svelte";
  import { appState } from "../../app/state";
  import { formatDate } from "../../format";
  import Link from "../../components/Link.svelte";
  import Icon from "../../components/Icon.svelte";
  import Pagination from "../../components/Pagination.svelte";
  import { confirmAction } from "../../app/confirmations";
  import { adminCollection } from "./collection.svelte";
  import AdminFilters from "../../components/AdminFilters.svelte";
  import BulkList from "../../components/BulkList.svelte";
  import { showNotice } from "../../app/notices";
  import type { ApiKey } from "../../types";

  let { query }: { query: URLSearchParams } = $props();

  const collection = adminCollection(() => query, listAdminApiKeys);
  let page = $derived(collection.page),
    error = $derived(collection.error);
  function ownerName(key: ApiKey): string {
    return key.owner_username ?? "No owner";
  }

  async function toggle(key: ApiKey): Promise<void> {
    try {
      await updateAdminApiKey(key.id, !key.enabled);
      collection.refresh();
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to update API key", "error");
    }
  }

  async function remove(key: ApiKey): Promise<void> {
    if (
      !(await confirmAction({
        title: "Delete API key?",
        message: `The key “${key.name}” will stop working immediately.`,
        confirmLabel: "Delete key",
        dangerous: true
      }))
    )
      return;
    try {
      await deleteAdminApiKey(key.id);
      collection.refresh();
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to delete API key", "error");
    }
  }
</script>

<AdminLayout title="API keys" loading={collection.loading}>
  <AdminFilters
    {query}
    placeholder="Name, owner, prefix or privilege"
    owners={new Map(page?.items.map((k) => [k.user_id ?? 0, ownerName(k)]))}
    filters={[
      { key: "owner_id", label: "Owner" },
      {
        key: "status",
        label: "Status",
        options: [
          ["enabled", "Enabled"],
          ["disabled", "Disabled"]
        ]
      },
      {
        key: "scope",
        label: "Privilege",
        options: $appState.config.scopes.map((s) => [s.id, s.id])
      }
    ]}
    sorts={[
      ["created", "Newest", "desc"],
      ["created", "Oldest", "asc"],
      ["name", "Name A–Z", "asc"],
      ["name", "Name Z–A", "desc"],
      ["owner", "Owner A–Z", "asc"],
      ["owner", "Owner Z–A", "desc"],
      ["used", "Last used", "desc"],
      ["used", "Least recent use", "asc"]
    ]}
  />
  {#if error}
    <section class="empty"><p>{error}</p></section>
  {:else if page}
    <BulkList
      items={page.items}
      total={page.total_items}
      noun="API key"
      eligible={(key) => key.enabled}
      refresh={collection.refresh}
      actions={[
        {
          label: "Disable keys",
          message: "Clients using these keys will lose access.",
          each: (key) => updateAdminApiKey(key.id, false)
        }
      ]}
    >
      {#snippet children(checkbox)}<div class="data-list">
          {#each page?.items ?? [] as key (key.id)}
            <article class="data-row">
              <div>
                <div class="actions">
                  {@render checkbox(key)}<strong>{key.name}</strong><span
                    class="badge"
                    class:danger={!key.enabled}>{key.enabled ? "Enabled" : "Disabled"}</span
                  >
                </div>
                <small
                  >{#if key.user_id}<Link href={"/admin/users/" + key.user_id}
                      >{ownerName(key)}</Link
                    >{:else}No owner{/if} · <code>{key.token_prefix}</code></small
                >
                <small
                  >Created {formatDate(key.created_at)} · {key.last_used_at
                    ? "Last used " + formatDate(key.last_used_at)
                    : "Never used"}</small
                >
                <div class="badge-group">
                  {#each key.scopes as scope}<span class="badge">{scope}</span>{/each}
                </div>
              </div>
              <div class="row-actions">
                <button class="button" onclick={() => toggle(key)}
                  >{key.enabled ? "Disable" : "Enable"}</button
                >
                <button
                  class="icon-button"
                  title="Delete API key"
                  aria-label="Delete API key"
                  onclick={() => remove(key)}><Icon name="trash-2" /></button
                >
              </div>
            </article>
          {:else}
            <div class="empty"><p>No API keys match.</p></div>
          {/each}
        </div>
      {/snippet}</BulkList
    ><Pagination {page} params={query} />
  {:else}<p class="muted">Loading API keys…</p>{/if}
</AdminLayout>
