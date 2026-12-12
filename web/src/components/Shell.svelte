<script lang="ts">
  import { onMount } from "svelte";
  import { appState } from "../app/state";
  import { signOut, authenticationState } from "../app/session";
  import { confirmDiscardChanges, navigate } from "../navigation";
  import { clearNotice, notice, showNotice } from "../app/notices";
  import { setColorTheme, uiPreferences, type ColorTheme } from "../app/uiPreferences";
  import Icon from "./Icon.svelte";
  import type { IconName } from "./icons";
  import Link from "./Link.svelte";

  let {
    children,
    minimal = false
  }: {
    children: import("svelte").Snippet;
    minimal?: boolean;
  } = $props();

  async function logout(): Promise<void> {
    if (!(await confirmDiscardChanges())) return;
    try {
      if (!(await signOut())) return;
    } catch (error) {
      showNotice(error instanceof Error ? error.message : "Unable to log out", "error");
      return;
    }
    await navigate("/", { discardConfirmed: true });
    clearNotice();
  }

  const themes: Record<ColorTheme, { next: ColorTheme; label: string; icon: IconName }> = {
    auto: { next: "dark", label: "Automatic theme", icon: "monitor" },
    dark: { next: "light", label: "Dark theme", icon: "moon" },
    light: { next: "auto", label: "Light theme", icon: "sun" }
  };
  let hosting = $derived($appState.session.user ? $appState.session.hosting : undefined);
  let createMenu = $state<HTMLDetailsElement>();
  function closeMenu(event: Event) {
    if (
      createMenu &&
      (!(event.target instanceof Node) ||
        !createMenu.contains(event.target) ||
        (event.target instanceof Element && event.target.closest("a")))
    )
      createMenu.open = false;
  }
  let currentTheme = $derived(themes[$uiPreferences.colorTheme]);
  let showBackToTop = $state(false);

  function updateBackToTop(): void {
    showBackToTop =
      window.scrollY >= window.innerHeight &&
      document.documentElement.scrollHeight > window.innerHeight;
  }

  function backToTop(): void {
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    window.scrollTo({ top: 0, behavior: reduceMotion ? "auto" : "smooth" });
  }

  onMount(() => {
    window.addEventListener("scroll", updateBackToTop, { passive: true });
    window.addEventListener("resize", updateBackToTop, { passive: true });
    updateBackToTop();
    return () => {
      window.removeEventListener("scroll", updateBackToTop);
      window.removeEventListener("resize", updateBackToTop);
    };
  });
</script>

<svelte:window
  onclick={closeMenu}
  onfocusin={(event) => {
    if (createMenu && event.target instanceof Node && !createMenu.contains(event.target))
      createMenu.open = false;
  }}
  onkeydown={(e) => {
    if (e.key === "Escape" && createMenu?.open) {
      createMenu.open = false;
      createMenu.querySelector("summary")?.focus();
    }
  }}
/>
<header class="site-header">
  <Link class="brand" href="/">{$appState.config.site_name}</Link>
  {#if !minimal}
    <nav class="primary-nav">
      {#if $appState.config.public_explore_enabled}<Link href="/explore">Explore</Link>{/if}
      {#if $appState.session.user}
        <Link href="/pastes">My pastes</Link>
        {#if hosting && (hosting.image_hosting || hosting.file_hosting || hosting.upload_count)}
          <Link href="/uploads">My uploads</Link>
        {/if}
        {#if hosting && (hosting.image_hosting || hosting.file_hosting)}
          <details class="new-menu" bind:this={createMenu}>
            <summary><Icon name="plus" /> New ▾</summary>
            <div class="panel">
              <Link href="/pastes/new">New paste</Link>
              {#if hosting.image_hosting}<Link href="/uploads/new?kind=image">Upload images</Link
                >{/if}
              {#if hosting.file_hosting}<Link href="/uploads/new?kind=file">Upload files</Link>{/if}
            </div>
          </details>
        {:else}
          <Link href="/pastes/new"><Icon name="plus" /> New</Link>
        {/if}
        <Link href="/help">Help</Link>
      {/if}
      {#if $appState.session.user?.role === "admin" || $appState.session.user?.role === "owner"}
        <Link href="/admin/users">Admin</Link>
      {/if}
    </nav>
    <div class="session">
      <button
        class="theme-control"
        type="button"
        title={`${currentTheme.label}; click for ${themes[currentTheme.next].label.toLowerCase()}`}
        aria-label={`Color theme: ${currentTheme.label}`}
        onclick={() => setColorTheme(currentTheme.next)}><Icon name={currentTheme.icon} /></button
      >
      {#if $appState.session.user}
        <Link href="/account"
          ><Icon name="user-round" /><span>{$appState.session.user.username}</span></Link
        >
        <button
          class="icon-button"
          type="button"
          title="Log out"
          aria-label="Log out"
          disabled={$authenticationState.phase === "signing-out"}
          onclick={logout}
        >
          <Icon name="log-out" />
        </button>
      {:else}
        <Link href="/login"><Icon name="log-in" /><span>Log in</span></Link>
      {/if}
    </div>
  {/if}
</header>
<main>{@render children()}</main>
<div class="fixed-utilities">
  {#if $notice}<div
      class="toast show"
      class:error={$notice.variant === "error"}
      role="status"
      aria-live="polite"
    >
      {$notice.message}
    </div>{/if}
  <button
    class="page-start-control icon-button"
    class:visible={showBackToTop}
    type="button"
    title="Jump to page start"
    aria-label="Jump to page start"
    aria-hidden={!showBackToTop}
    tabindex={showBackToTop ? 0 : -1}
    onclick={backToTop}
  >
    <Icon name="arrow-up" />
  </button>
</div>
