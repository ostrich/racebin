<script lang="ts">
  import { refreshSession } from "../../app/session";
  import { onMount } from "svelte";
  import {
    setHosting,
    getAdminUser,
    revokeUserApiKeys,
    updateAdminUser,
    updateAdminUserRole,
    transferOwnership,
    reauthenticate,
    type UserUpdate
  } from "../../api";
  import AccountSessions from "./AccountSessions.svelte";
  import RecoveryLink from "./RecoveryLink.svelte";
  import AdminLayout from "../../components/AdminLayout.svelte";
  import { useDirtyForm } from "../../app/dirtyForm";
  import PasswordConfirmDialog from "../../components/PasswordConfirmDialog.svelte";
  import Link from "../../components/Link.svelte";
  import { formatByteSize, formatDate } from "../../format";
  import { confirmAction } from "../../app/confirmations";
  import { showNotice } from "../../app/notices";
  import { holdNavigation } from "../../navigation";
  import type { AdminUser } from "../../types";
  import { appState } from "../../app/state";

  let { userId }: { userId: number } = $props();
  const initialLoadReady = holdNavigation();
  let user = $state<AdminUser | null>(null);
  let role = $state<"user" | "admin">("user");
  let error = $state("");
  let busy = $state(false);
  let passwordDialog: PasswordConfirmDialog;
  let canManage = $derived(user?.role === "user" || $appState.session.user?.role === "owner");

  let images = $state(false),
    files = $state(false),
    quota = $state(0);
  const owner = $derived($appState.session.user?.role === "owner");
  const hostingDirty = $derived(
    user &&
      (user.image_hosting !== images ||
        user.file_hosting !== files ||
        user.upload_quota_bytes !== Math.round(quota * 1048576))
  );
  useDirtyForm(() =>
    Boolean(hostingDirty || (user && user.role !== "owner" && role !== user.role))
  );
  function resetHosting() {
    if (!user) return;
    images = user.image_hosting;
    files = user.file_hosting;
    quota = user.upload_quota_bytes / 1048576;
  }
  async function saveHosting(e: SubmitEvent) {
    e.preventDefault();
    if (!user || busy) return;
    busy = true;
    try {
      await setHosting(user.id, {
        image_hosting: images,
        file_hosting: files,
        upload_quota_bytes: Math.round(quota * 1048576)
      });
      user.image_hosting = images;
      user.file_hosting = files;
      user.upload_quota_bytes = Math.round(quota * 1048576);
      showNotice("Hosting permissions saved.");
      if (user.id === $appState.session.user?.id)
        await refreshSession().catch(() =>
          showNotice("Hosting saved. Reload to refresh your account.", "error")
        );
    } catch (e) {
      showNotice(e instanceof Error ? e.message : "Unable to update hosting", "error");
    } finally {
      busy = false;
    }
  }
  async function load() {
    const first = !user;
    user = await getAdminUser(userId);
    if (first) {
      resetHosting();
      role = user.role === "owner" ? "admin" : user.role;
    }
  }
  onMount(() => {
    void load()
      .catch((reason) => {
        error = reason instanceof Error ? reason.message : "Unable to load user";
      })
      .finally(initialLoadReady);
  });

  async function patch(values: UserUpdate): Promise<void> {
    if (!user) return;
    busy = true;
    try {
      await updateAdminUser(user.id, values);
      await load();
      showNotice("Account updated.");
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to update account", "error");
      await load();
    } finally {
      busy = false;
    }
  }

  async function revokeKeys() {
    if (
      !user ||
      !(await confirmAction({
        title: "Revoke all API keys?",
        message: "All API clients using keys for " + user.username + " will lose access.",
        dangerous: true,
        confirmLabel: "Revoke all keys"
      }))
    )
      return;
    try {
      await revokeUserApiKeys(user.id);
      await load();
      showNotice("API keys revoked.");
    } catch (e) {
      showNotice(e instanceof Error ? e.message : "Revocation failed", "error");
    }
  }
  async function toggleEnabled(): Promise<void> {
    if (!user) return;
    if (
      user.enabled &&
      !(await confirmAction({
        title: `Disable ${user.username}?`,
        message: "The account will be disabled and all of its sessions will be revoked.",
        confirmLabel: "Disable account",
        dangerous: true
      }))
    )
      return;
    void patch({ enabled: !user.enabled });
  }

  async function confirmPassword(): Promise<boolean> {
    const password = await passwordDialog.ask();
    if (!password) return false;
    try {
      await reauthenticate(password);
      return true;
    } catch (reason) {
      showNotice(
        reason instanceof Error ? reason.message : "Password confirmation failed",
        "error"
      );
      return false;
    }
  }

  async function saveRole(): Promise<void> {
    if (!user || !(await confirmPassword())) return;
    try {
      await updateAdminUserRole(user.id, role);
      await load();
      showNotice("Role updated.");
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to update role", "error");
    }
  }

  async function makeOwner(): Promise<void> {
    if (
      !user ||
      !(await confirmAction({
        title: `Transfer ownership to ${user.username}?`,
        message:
          "This account will become the site owner. Your account will remain an administrator.",
        confirmLabel: "Continue",
        dangerous: true
      })) ||
      !(await confirmPassword())
    )
      return;
    try {
      await transferOwnership(user.id);
      location.assign("/admin");
    } catch (reason) {
      showNotice(
        reason instanceof Error ? reason.message : "Unable to transfer ownership",
        "error"
      );
    }
  }
</script>

<PasswordConfirmDialog bind:this={passwordDialog} />
<AdminLayout title={user?.username ?? "User"} loading={!user && !error} {error}>
  {#snippet actions()}<Link class="button" href="/admin/users">Back to users</Link>{/snippet}
  {#if user}
    <div class="management">
      <section class="management-section">
        <h2>Account</h2>
        <div class="management-line">
          <div>
            <strong
              >{user.role === "owner" ? "Owner" : user.role === "admin" ? "Administrator" : "User"} ·
              {user.enabled ? "Enabled" : "Disabled"}</strong
            >
            <small
              >Joined {formatDate(user.created_at)} · Last login {user.last_login_at
                ? formatDate(user.last_login_at)
                : "never"}</small
            >
            {#if owner}<Link href={"/admin/audit?involving=" + encodeURIComponent(user.username)}
                >View audit history</Link
              >{/if}
          </div>
          {#if owner && user.role !== "owner"}<div class="actions">
              <label class="field"
                ><span>Role</span><select bind:value={role}
                  ><option value="user">User</option><option value="admin">Administrator</option
                  ></select
                ></label
              ><button class="button" disabled={busy || role === user.role} onclick={saveRole}
                >Save role</button
              >
            </div>{/if}
        </div>
        {#if !canManage}<p class="muted">Only the owner can manage administrator accounts.</p>{/if}
      </section>
      <section class="management-section">
        <h2>Content</h2>
        <div class="management-line">
          <span
            >{user.paste_count}
            {user.paste_count === 1 ? "paste" : "pastes"} · {formatByteSize(user.storage_bytes)} including
            attachments</span
          ><Link href={"/admin/pastes?owner_id=" + user.id}>View pastes</Link>
        </div>
        <div class="management-line">
          <span
            >{user.upload_count}
            {user.upload_count === 1 ? "upload" : "uploads"} · {formatByteSize(
              user.upload_bytes
            )}</span
          ><Link href={"/admin/uploads?owner_id=" + user.id}>View uploads</Link>
        </div>
      </section>
      <form class="management-section" onsubmit={saveHosting} inert={busy}>
        <h2>Hosting</h2>
        <div>
          <p>
            {formatByteSize(user.upload_bytes)} of {formatByteSize(user.upload_quota_bytes)} used
          </p>
          <meter
            aria-label="Storage usage"
            min="0"
            max={Math.max(1, user.upload_quota_bytes)}
            value={Math.min(user.upload_bytes, user.upload_quota_bytes)}
          ></meter>
        </div>
        <div class="management-line">
          <div>
            <label class="check"
              ><input type="checkbox" bind:checked={images} disabled={!canManage} /> Image hosting</label
            >
            <label class="check"
              ><input type="checkbox" bind:checked={files} disabled={!canManage} /> File hosting</label
            >
          </div>
          <label class="field"
            ><span>Shared upload quota (MiB)</span><input
              type="number"
              min="0"
              step="any"
              bind:value={quota}
              required
              disabled={!canManage}
            /></label
          >
        </div>
        <p class="muted">
          Disabling hosting stops new uploads only. Paste attachments are separate.
        </p>
        {#if hostingDirty}<div class="actions">
            <button class="button primary">Save hosting</button><button
              class="button"
              type="button"
              onclick={resetHosting}>Discard changes</button
            >
          </div>{/if}
      </form>
      {#if canManage}
        {#key user.enabled}<AccountSessions {userId} username={user.username} />{/key}
        <section class="management-section">
          <h2>API keys</h2>
          <div class="management-line">
            <span>{user.active_api_key_count} active · {user.api_key_count} total</span>
            <div class="actions">
              <Link href={"/admin/api-keys?owner_id=" + userId}>View API keys</Link
              >{#if user.api_key_count}<button class="button danger" onclick={revokeKeys}
                  >Revoke all API keys</button
                >{/if}
            </div>
          </div>
        </section>
        {#if user.enabled}<section class="management-section">
            <h2>Account recovery</h2>
            <div class="management-line">
              <div>
                {#if user.password_change_required}<strong>Password change required</strong
                  >{/if}<small>Resetting the password signs out all sessions.</small>
              </div>
              <RecoveryLink {userId} />
            </div>
          </section>{/if}
        {#if user.role !== "owner"}<section class="management-section">
            <h2>Account access</h2>
            <div class="management-line">
              <span
                >{user.enabled
                  ? "Block sign-in and end all sessions."
                  : "Restore access to this account."}</span
              ><button
                class="button"
                class:danger={user.enabled}
                disabled={busy}
                onclick={toggleEnabled}
                >{user.enabled ? "Disable account" : "Enable account"}</button
              >
            </div>
            {#if owner && user.enabled && user.role === "admin"}<div class="management-line">
                <span>You will remain an administrator.</span><button
                  class="button danger"
                  onclick={makeOwner}>Transfer ownership</button
                >
              </div>{/if}
          </section>{/if}
      {/if}
    </div>
  {/if}
</AdminLayout>
