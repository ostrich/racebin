<script lang="ts">
  import { listAuditEvents, type AuditEvent } from "../../api";
  import AdminLayout from "../../components/AdminLayout.svelte";
  import Pagination from "../../components/Pagination.svelte";
  import { formatDate } from "../../format";
  import { adminCollection } from "./collection.svelte";
  import AdminFilters from "../../components/AdminFilters.svelte";
  import Link from "../../components/Link.svelte";

  let { query }: { query: URLSearchParams } = $props();

  const collection = adminCollection(() => query, listAuditEvents);
  let page = $derived(collection.page),
    error = $derived(collection.error);
  const labels: Record<string, string> = {
    "instance.settings_changed": "Changed site settings",
    "paste.deleted": "Deleted paste",
    "upload.deleted": "Deleted upload",
    "user.bulk_action": "Applied account action",
    "user.hosting_changed": "Changed hosting",
    "user.role_changed": "Changed account role",
    "user.access_changed": "Changed account access",
    "user.session_revoked": "Ended a session",
    "user.sessions_revoked": "Signed out all sessions",
    "user.api_keys_revoked": "Revoked all API keys",
    "user.password_reset_created": "Created a password reset link",
    "invitation.created": "Created invitation",
    "invitation.revoked": "Revoked invitation",
    "invitation.comment_updated": "Edited invitation note",
    "ownership.transferred": "Transferred ownership",
    "api_key.access_changed": "Changed API key access",
    "api_key.deleted": "Deleted API key"
  };
  function target(event: AuditEvent) {
    if (event.target_type === "user" && event.target_id) return "/admin/users/" + event.target_id;
    return (
      {
        instance: "/admin/settings",
        invitation: "/admin/invitations",
        api_key: "/admin/api-keys"
      } as Record<string, string>
    )[event.target_type];
  }
</script>

<AdminLayout title="Audit log" loading={collection.loading}>
  <AdminFilters {query} placeholder="Actor, action or target" />
  {#if error}
    <section class="empty"><p>{error}</p></section>
  {:else if page}
    <p class="result-count">{page.total_items} {page.total_items === 1 ? "event" : "events"}</p>
    <div class="panel data-list">
      {#each page.items as event (event.id)}
        {@const label =
          event.target_label ||
          event.target_type.replaceAll("_", " ") + (event.target_id ? " #" + event.target_id : "")}
        <article class="data-row">
          <div>
            <strong>{labels[event.action] ?? event.action.replace(/[._]/g, " ")}</strong>
            <small
              >{formatDate(event.created_at)} · {event.actor_username}{event.actor_api_key_id
                ? " (API key #" + event.actor_api_key_id + ")"
                : ""} ·
              {#if target(event)}<Link href={target(event)!}>{label}</Link>{:else}{label}{/if}
            </small>
            {#if event.details && Object.keys(event.details).length}<details>
                <summary>Details</summary>{#each Object.entries(event.details) as [key, value]}<div>
                    {key.replaceAll("_", " ")}: {typeof value === "object"
                      ? JSON.stringify(value)
                      : String(value)}
                  </div>{/each}
              </details>{/if}
          </div>
        </article>
      {:else}
        <div class="empty"><p>No audit events match.</p></div>
      {/each}
    </div>
    <Pagination {page} params={query} />
  {:else}<p class="muted">Loading audit events…</p>{/if}
</AdminLayout>
