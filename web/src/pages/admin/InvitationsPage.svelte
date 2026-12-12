<script lang="ts">
  import { listInvitations, revokeInvitation, type Invitation } from "../../api";
  import AdminLayout from "../../components/AdminLayout.svelte";
  import Icon from "../../components/Icon.svelte";
  import InvitationDialog from "../../components/InvitationDialog.svelte";
  import Link from "../../components/Link.svelte";
  import Pagination from "../../components/Pagination.svelte";
  import { confirmAction } from "../../app/confirmations";
  import { formatDate } from "../../format";
  import { adminCollection } from "./collection.svelte";
  import AdminFilters from "../../components/AdminFilters.svelte";
  import BulkList from "../../components/BulkList.svelte";
  import { showNotice } from "../../app/notices";
  import { appState } from "../../app/state";
  import type { Page } from "../../types";

  let { query }: { query: URLSearchParams } = $props();
  let invitationDialog: InvitationDialog;

  let view = $derived(query.get("view") === "history" ? "history" : "active");
  const statusLabel = (status: Invitation["status"]) =>
    status.charAt(0).toUpperCase() + status.slice(1);

  const collection = adminCollection(
    () => query,
    (params) => {
      params.set("view", params.get("view") === "history" ? "history" : "active");
      return listInvitations(params);
    }
  );
  let page = $derived(collection.page),
    error = $derived(collection.error);
  function tabUrl(nextView: "active" | "history"): string {
    const params = new URLSearchParams();
    if (nextView === "history") params.set("view", "history");
    return `/admin/invitations${params.size ? `?${params}` : ""}`;
  }

  async function copy(invitation: Invitation): Promise<void> {
    if (!invitation.url) return;
    try {
      await navigator.clipboard.writeText(new URL(invitation.url, location.origin).href);
    } catch {
      showNotice("Unable to copy invitation link.", "error");
      return;
    }
    showNotice("Invitation link copied.");
  }

  async function revoke(invitation: Invitation): Promise<void> {
    if (
      !(await confirmAction({
        title: "Revoke invitation?",
        message: `${invitation.comment ? `“${invitation.comment}”` : "This invitation"} will no longer be usable.`,
        confirmLabel: "Revoke invitation",
        dangerous: true
      }))
    )
      return;
    try {
      await revokeInvitation(invitation.id);
    } catch (e) {
      showNotice(e instanceof Error ? e.message : "Unable to revoke invitation", "error");
      collection.refresh();
      return;
    }
    collection.refresh();
    showNotice("Invitation revoked.");
  }
</script>

<InvitationDialog
  bind:this={invitationDialog}
  oncreated={() => {
    collection.refresh();
  }}
/>

<AdminLayout title="Invitations" loading={collection.loading}
  >{#snippet actions()}{#if $appState.config.invitations_enabled}
      <button class="button primary" onclick={() => invitationDialog.open()}
        ><Icon name="plus" /> Create invitation</button
      >
    {/if}{/snippet}
  {#if !$appState.config.invitations_enabled}
    <div class="notice">
      Invitation redemption is disabled in site settings. Existing invitations can still be reviewed
      or revoked.
    </div>
  {/if}
  <nav class="section-tabs" aria-label="Invitation records">
    <Link href={tabUrl("active")} aria-current={view === "active" ? "page" : undefined}>Active</Link
    >
    <Link href={tabUrl("history")} aria-current={view === "history" ? "page" : undefined}
      >History</Link
    >
  </nav>
  <AdminFilters
    {query}
    placeholder="Note, creator, recipient or prefix"
    filters={view === "history"
      ? [
          {
            key: "status",
            label: "Status",
            options: [
              ["redeemed", "Redeemed"],
              ["revoked", "Revoked"],
              ["expired", "Expired"]
            ]
          }
        ]
      : []}
  />
  {#if error}
    <section class="empty"><p>{error}</p></section>
  {:else if page}
    <BulkList
      items={page.items}
      total={page.total_items}
      noun="invitation"
      eligible={(item) => item.status === "active"}
      refresh={collection.refresh}
      actions={[
        {
          label: "Revoke invitations",
          message: "These invitation links will stop working.",
          each: (item) => revokeInvitation(item.id)
        }
      ]}
    >
      {#snippet children(checkbox)}<div class="data-list invitation-list">
          {#each page?.items ?? [] as invitation (invitation.id)}
            <article class="data-row invitation-row">
              <div class="invitation-identity">
                <div class="actions">
                  {#if view === "active"}{@render checkbox(invitation)}{/if}<strong
                    >{invitation.comment || "Invitation"}</strong
                  >
                </div>
                <small
                  >Created by {invitation.created_by_username} · {formatDate(
                    invitation.created_at
                  )}</small
                >
              </div>
              <div class="invitation-lifecycle">
                <span
                  class:danger={invitation.status === "expired" || invitation.status === "revoked"}
                  class="badge"
                  >{invitation.status === "active" &&
                  invitation.expires_at * 1000 < Date.now() + 14400000
                    ? "Expiring soon"
                    : statusLabel(invitation.status)}</span
                >
                <small
                  >{invitation.redeemed_by_username
                    ? `Redeemed by ${invitation.redeemed_by_username}${invitation.redeemed_at ? ` · ${formatDate(invitation.redeemed_at)}` : ""}`
                    : `Expires ${formatDate(invitation.expires_at)}`}</small
                >
                <code>{invitation.token_prefix}…</code>
              </div>
              <div class="row-actions">
                <button
                  class="icon-button"
                  title="Edit private note"
                  aria-label="Edit private note"
                  onclick={() => invitationDialog.edit(invitation)}><Icon name="edit-3" /></button
                >
                {#if invitation.url}<button
                    class="icon-button"
                    title="Copy invitation link"
                    aria-label="Copy invitation link"
                    onclick={() => copy(invitation)}><Icon name="link-2" /></button
                  >{/if}
                {#if invitation.status === "active"}<button
                    class="button danger"
                    onclick={() => revoke(invitation)}>Revoke</button
                  >{/if}
              </div>
            </article>
          {:else}
            <div class="empty">
              <p>
                {view === "active"
                  ? "No active invitations."
                  : "No invitation history matches these filters."}
              </p>
            </div>
          {/each}
        </div>
      {/snippet}</BulkList
    ><Pagination {page} params={query} />
  {/if}
</AdminLayout>
