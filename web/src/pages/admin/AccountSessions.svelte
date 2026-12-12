<script lang="ts">
  import {
    listUserSessions,
    revokeSession,
    revokeUserSessions,
    type ActiveSession
  } from "../../api";
  import { createPageLoader } from "../../app/pageLoader";
  import { confirmAction } from "../../app/confirmations";
  import { showNotice } from "../../app/notices";
  import { replaceSession } from "../../app/session";
  import { navigate } from "../../navigation";
  import { formatDate } from "../../format";
  let { userId, username }: { userId: number; username: string } = $props();
  let sessions = $state<ActiveSession[]>(),
    error = $state(""),
    busy = $state(false),
    revision = $state(0);
  const loader = createPageLoader();
  $effect(() => {
    void revision;
    return loader.load(() => listUserSessions(userId), {
      success: (items) => {
        sessions = items;
        error = "";
      },
      failure: () => (error = "Unable to load active sessions.")
    });
  });
  async function signOut(session?: ActiveSession) {
    const current = session?.current ?? sessions?.some((s) => s.current);
    if (
      !(await confirmAction({
        title: session ? "Sign out this session?" : "Sign out everywhere?",
        message: current
          ? "You will be signed out of this browser."
          : session
            ? "End this session for " + username + "?"
            : "End all browser sessions for " + username + "?",
        dangerous: true,
        confirmLabel: "Sign out"
      }))
    )
      return;
    busy = true;
    try {
      if (session) await revokeSession(userId, session.id);
      else await revokeUserSessions(userId);
      if (current) {
        replaceSession({ authenticated: false, permissions: [] });
        await navigate("/login", { replace: true, discardConfirmed: true });
        return;
      }
      revision++;
      showNotice("Signed out.");
    } catch (e) {
      showNotice(e instanceof Error ? e.message : "Sign-out failed", "error");
      revision++;
    } finally {
      busy = false;
    }
  }
</script>

<section class="management-section">
  <div class="management-line">
    <h2>Active sessions</h2>
    {#if sessions?.length}<button class="button" disabled={busy} onclick={() => signOut()}
        >Sign out everywhere</button
      >{/if}
  </div>
  {#if error}<p role="alert">{error}</p>{:else if sessions}
    {#each sessions as session (session.id)}
      <div class="management-line">
        <div>
          <strong>{session.client_label ?? "Unknown browser"}</strong>
          {#if session.current}<span class="badge">This browser</span>{/if}
          <small
            >Login IP: {session.login_ip ?? "Unavailable"} · Last active {formatDate(
              session.last_used_at
            )}</small
          >
          <small
            >Started {formatDate(session.created_at)} · Expires {formatDate(
              session.expires_at
            )}</small
          >
        </div>
        <button class="button" disabled={busy} onclick={() => signOut(session)}>Sign out</button>
      </div>
    {:else}<p class="muted">No active sessions.</p>{/each}
  {:else}<p>Loading sessions…</p>{/if}
</section>
