<script lang="ts">
  import { preserveDraft } from "./app/pasteDraft";
  import { onMount } from "svelte";
  import ConfirmDialog from "./components/ConfirmDialog.svelte";
  import Shell from "./components/Shell.svelte";
  import { setConfirmationPrompt } from "./app/confirmations";
  import { bootstrapApplication, replaceSession } from "./app/session";
  import { showNotice } from "./app/notices";
  import { setSessionInvalidHandler } from "./api";
  import { appState } from "./app/state";
  import RouteOutlet from "./navigation/RouteOutlet.svelte";
  import { routeComponentKey } from "./navigation/components";
  import type { HomeRouteVariant } from "./navigation/components";
  import {
    locationState,
    navigate,
    navigationReady,
    routeAccess,
    setDiscardPrompt,
    startNavigation
  } from "./navigation";
  import type { RouteLocation } from "./navigation";

  let discardDialog: ConfirmDialog;
  let startupError = $state("");

  function accessPolicy(location: RouteLocation): string | null {
    const user = $appState.session.user;
    if (location.route.name === "explore" && !$appState.config.public_explore_enabled) return "/";
    if (user?.password_change_required && location.route.name !== "password") {
      return "/account/password";
    }
    const access = routeAccess(location.route);
    if (!user && access !== "public") return "/login";
    if (user && location.route.name === "login") return "/pastes";
    if (access === "admin" && user?.role !== "admin" && user?.role !== "owner") return "/";
    if (access === "owner" && user?.role !== "owner") return "/admin";
    if (location.route.name === "admin")
      return "/admin/users" + (location.query.size ? "?" + location.query : "");
    return null;
  }

  onMount(() => {
    setConfirmationPrompt((options) => discardDialog.ask(options));
    setDiscardPrompt(() =>
      discardDialog.ask({
        title: "Discard unsaved changes?",
        message: "Your changes will not be saved.",
        confirmLabel: "Discard changes",
        dangerous: true
      })
    );
    setSessionInvalidHandler(() => {
      const owner = $appState.session.user?.id;
      const preserved = owner !== undefined && preserveDraft(owner);
      replaceSession({ authenticated: false, permissions: [] });
      showNotice(
        preserved
          ? "Session ended. Log in again in this tab to recover your draft."
          : "Your session has ended. Log in again to continue.",
        "error"
      );
      void navigate("/login", { replace: true, discardConfirmed: true });
    });
    let stopNavigation: (() => void) | undefined;
    void bootstrapApplication()
      .then(async () => {
        stopNavigation = await startNavigation({
          accessPolicy,
          siteName: () => $appState.config.site_name
        });
      })
      .catch((error) => {
        startupError = error instanceof Error ? error.message : "Unable to start Racebin";
      });
    return () => {
      setSessionInvalidHandler();
      stopNavigation?.();
    };
  });

  let homeVariant = $derived<HomeRouteVariant>(
    $appState.session.user
      ? "authenticated"
      : $appState.config.plain_home_enabled
        ? "login"
        : "public"
  );
  let routeKey = $derived(
    routeComponentKey($locationState.route, $locationState.query, homeVariant)
  );
  let minimalShell = $derived(!$appState.ready);
</script>

<ConfirmDialog bind:this={discardDialog} />
<Shell minimal={minimalShell}>
  {#if startupError}
    <section class="empty">
      <h1>Unable to load Racebin</h1>
      <p>{startupError}</p>
    </section>
  {:else if !$appState.ready || !$navigationReady}
    <p class="muted">Loading Racebin…</p>
  {:else}
    {#key routeKey}
      <RouteOutlet route={$locationState.route} query={$locationState.query} {homeVariant} />
    {/key}
  {/if}
</Shell>
