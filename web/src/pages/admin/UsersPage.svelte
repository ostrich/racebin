<script lang="ts">
  import AdminFilters from "../../components/AdminFilters.svelte";
  import BulkList from "../../components/BulkList.svelte";
  import { bulkUsers, type AccountAction, listAdminUsers } from "../../api";
  import Icon from "../../components/Icon.svelte";
  import AdminLayout from "../../components/AdminLayout.svelte";
  import Link from "../../components/Link.svelte";
  import InvitationDialog from "../../components/InvitationDialog.svelte";
  import Pagination from "../../components/Pagination.svelte";
  import { formatByteSize, formatDate } from "../../format";
  import { appState } from "../../app/state";
  import { adminCollection } from "./collection.svelte";

  import type { AdminUser } from "../../types";

  let { query }: { query: URLSearchParams } = $props();
  let invitationDialog: InvitationDialog;
  const collection = adminCollection(() => query, listAdminUsers);
  let page = $derived(collection.page),
    error = $derived(collection.error);
  const yesNo = [
    ["true", "Yes"],
    ["false", "No"]
  ];
  const choices: [AccountAction, string, string][] = [
    ["sign_out", "Sign out everywhere", "End all active browser sessions."],
    ["disable", "Disable accounts", "Revoke sessions and reset links and block access."],
    ["enable", "Enable accounts", "Allow access again, including enabled keys."],
    ["enable_images", "Enable image hosting", "Allow new images within existing quotas."],
    ["disable_images", "Disable image hosting", "Existing links will keep working."],
    ["enable_files", "Enable file hosting", "Allow new files within existing quotas."],
    ["disable_files", "Disable file hosting", "Existing links will keep working."]
  ];
  const actionsList = choices.map(([action, label, message]) => ({
    label,
    message,
    danger: !action.startsWith("enable"),
    batch: (rows: AdminUser[]) =>
      bulkUsers(
        rows.map((r) => r.id),
        action
      )
  }));
</script>

<InvitationDialog bind:this={invitationDialog} />

<AdminLayout title="Users" loading={collection.loading}
  >{#snippet actions()}{#if $appState.config.invitations_enabled}
      <button class="button primary" type="button" onclick={() => invitationDialog.open()}
        ><Icon name="plus" /> Create invitation</button
      >
    {/if}{/snippet}

  <AdminFilters
    {query}
    placeholder="Username"
    filters={[
      {
        key: "role",
        label: "Role",
        options: [
          ["user", "User"],
          ["admin", "Administrator"],
          ["owner", "Owner"]
        ]
      },
      {
        key: "status",
        label: "Status",
        options: [
          ["enabled", "Enabled"],
          ["disabled", "Disabled"]
        ]
      },
      { key: "password_change_required", label: "Password change required", options: yesNo },
      { key: "image_hosting", label: "Image hosting", options: yesNo },
      { key: "file_hosting", label: "File hosting", options: yesNo }
    ]}
    sorts={[
      ["username", "Username A–Z", "asc"],
      ["username", "Username Z–A", "desc"],
      ["created", "Newest", "desc"],
      ["created", "Oldest", "asc"],
      ["login", "Last login", "desc"],
      ["login", "Least recent login", "asc"],
      ["pastes", "Most pastes", "desc"],
      ["pastes", "Fewest pastes", "asc"],
      ["uploads", "Most uploads", "desc"],
      ["uploads", "Fewest uploads", "asc"],
      ["storage", "Paste size ↓", "desc"],
      ["storage", "Paste size ↑", "asc"],
      ["upload_storage", "Upload size ↓", "desc"],
      ["upload_storage", "Upload size ↑", "asc"]
    ]}
  />
  {#if error}<p role="alert">{error}</p>{:else if page}
    <BulkList
      items={page.items}
      total={page.total_items}
      noun="user"
      actions={actionsList}
      eligible={(user) => user.role === "user" && user.id !== $appState.session.user?.id}
      refresh={collection.refresh}
    >
      {#snippet children(checkbox)}
        <div class="directory">
          {#if page?.items.length}<div class="directory-row directory-header" aria-hidden="true">
              <span></span><span>User</span><span>Last login</span><span>Content</span><span
                >Hosting</span
              >
            </div>{/if}
          {#each page?.items ?? [] as user (user.id)}
            <article class="directory-row">
              {@render checkbox(user)}
              <div>
                <Link class="directory-name" href={"/admin/users/" + user.id}
                  ><strong>{user.username}</strong></Link
                >
                <small
                  >{user.role === "owner"
                    ? "Owner"
                    : user.role === "admin"
                      ? "Administrator"
                      : "User"}</small
                >
                {#if !user.enabled}<span class="badge danger">Disabled</span>{/if}
                {#if user.password_change_required}<small>Password change required</small>{/if}
              </div>
              <div>
                <span
                  ><span class="directory-caption">Last login: </span>{user.last_login_at
                    ? formatDate(user.last_login_at)
                    : "Never logged in"}</span
                ><small
                  >{user.active_session_count} active {user.active_session_count === 1
                    ? "session"
                    : "sessions"}</small
                >
              </div>
              <div>
                <Link href={"/admin/pastes?owner_id=" + user.id}
                  >{user.paste_count}
                  {user.paste_count === 1 ? "paste" : "pastes"} · {formatByteSize(
                    user.storage_bytes
                  )}</Link
                >
                <Link href={"/admin/uploads?owner_id=" + user.id}
                  >{user.upload_count}
                  {user.upload_count === 1 ? "upload" : "uploads"} · {formatByteSize(
                    user.upload_bytes
                  )}</Link
                >
              </div>
              <div>
                <span
                  ><span class="directory-caption">Hosting: </span>{user.image_hosting
                    ? user.file_hosting
                      ? "Images and files"
                      : "Images"
                    : user.file_hosting
                      ? "Files"
                      : "Off"}</span
                >{#if user.image_hosting || user.file_hosting}<small
                    >{formatByteSize(user.upload_quota_bytes)} quota</small
                  >{/if}
              </div>
            </article>
          {:else}<p class="empty">No users match these filters.</p>{/each}
        </div>
      {/snippet}
    </BulkList>
    <Pagination {page} params={query} />
  {/if}
</AdminLayout>
