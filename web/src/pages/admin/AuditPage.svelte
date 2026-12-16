<script lang="ts">
  import { listAuditEvents } from "../../api";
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

  import { describe, timeline } from "./audit";
  import Icon from "../../components/Icon.svelte";
  let actions = $derived(page?.actions ?? {});
  let filters = $derived([
    { key: "actor", label: "Actor username", type: "text" as const },
    { key: "affected", label: "Affected username", type: "text" as const },
    { key: "involving", label: "Involving username", type: "text" as const },
    {
      key: "category",
      label: "Category",
      options: [
        ["user", "Accounts"],
        ["authentication", "Authentication"],
        ["api_key", "API keys"],
        ["invitation", "Invitations"],
        ["content", "Content"],
        ["instance", "Site settings"]
      ]
    },
    {
      key: "action",
      label: "Action",
      options: Object.entries(actions).sort((a, b) => a[1].localeCompare(b[1]))
    },
    {
      key: "method",
      label: "Method",
      options: [
        ["session", "Browser"],
        ["api_key", "API key"]
      ]
    },
    {
      key: "outcome",
      label: "Outcome",
      options: [
        ["success", "Success"],
        ["failure", "Failure"]
      ]
    },
    { key: "created_after", label: "From", type: "date" as const },
    { key: "created_before", label: "Before", type: "date" as const }
  ]);
</script>

{#snippet username(name: string, id?: number | null)}
  {#if id}<Link href={"/admin/users/" + id}>{name}</Link>{:else}{name}{/if}
{/snippet}

<AdminLayout title="Audit log" loading={collection.loading}>
  <AdminFilters {query} {filters} placeholder="People, actions, IPs…" />
  {#if error}<section class="empty"><p>{error}</p></section>
  {:else if page}
    <p class="result-count">{page.total_items} {page.total_items === 1 ? "event" : "events"}</p>
    {#each timeline(page.items) as [day, rows]}
      <section class="audit-day">
        <h2>{day}</h2>
        <div class="panel data-list">
          {#each rows as { event, time } (event.id)}
            {@const view = describe(event, actions)}
            <article class="audit-row" class:failed={event.action === "auth.login_failed"}>
              <time
                datetime={new Date(event.created_at * 1000).toISOString()}
                title={formatDate(event.created_at)}>{time}</time
              >
              <Icon name={view.icon} />
              <div class="audit-entry">
                <div>
                  {#if event.action !== "auth.login_failed"}{@render username(
                      event.actor_username,
                      event.actor_user_id
                    )}{/if}
                  <strong>{view.verb}</strong>
                  {#if view.target}
                    {#if event.target_type === "user"}{@render username(
                        view.target,
                        event.affected_user_id
                      )}
                    {:else}{view.target}{/if}
                  {/if}
                  {#if view.owner}
                    · {event.action === "invitation.redeemed" ? "Created by" : "Owner:"}
                    {@render username(view.owner, event.affected_user_id)}{/if}
                  {#if event.method === "api_key"}
                    via {event.actor_key_name ?? "API key"}{/if}
                </div>
                {#if view.fields.length}
                  <div class="audit-changes">
                    {#each view.fields.slice(0, 3) as field}<span>{field.name}: {field.value}</span
                      >{/each}
                    {#if view.fields.length > 3}<span>+{view.fields.length - 3} more</span>{/if}
                  </div>
                {/if}
                <details>
                  <summary>Details</summary>
                  <dl>
                    {#each view.fields.slice(3) as field}<dt>{field.name}</dt>
                      <dd>{field.value}</dd>{/each}
                    <dt>Event</dt>
                    <dd>#{event.id} · {event.action}</dd>
                    <dt>Time</dt>
                    <dd>{new Date(event.created_at * 1000).toLocaleString()}</dd>
                    {#if event.client_ip}<dt>Client IP</dt>
                      <dd>{event.client_ip}</dd>{/if}
                    {#if event.method}<dt>Method</dt>
                      <dd>{event.method === "api_key" ? "API key" : "Browser"}</dd>{/if}
                    {#if view.keyId}<dt>API key ID</dt>
                      <dd>{view.keyId}</dd>{/if}
                    {#if event.target_id}<dt>Target ID</dt>
                      <dd>{event.target_id}</dd>{/if}
                    {#if event.group_id}<dt>Bulk operation</dt>
                      <dd>
                        <Link href={"/admin/audit?search=" + event.group_id}>{event.group_id}</Link>
                      </dd>{/if}
                  </dl>
                </details>
              </div>
            </article>
          {/each}
        </div>
      </section>
    {:else}<div class="empty"><p>No audit events match.</p></div>{/each}
    <Pagination {page} params={query} />
  {/if}
</AdminLayout>
