<script lang="ts">
  import type { Snippet } from "svelte";
  import AdminNav from "./AdminNav.svelte";
  let {
    title,
    actions,
    children,
    loading = false,
    error = ""
  }: {
    title: string;
    actions?: Snippet;
    children: Snippet;
    loading?: boolean;
    error?: string;
  } = $props();
</script>

<section class="page-layout" aria-busy={loading}>
  <div class="page-heading">
    <h1>{title}</h1>
    {#if actions}<div class="page-heading-actions">{@render actions()}</div>{/if}
  </div>
  <div class="section-layout">
    <AdminNav />
    <div class="section-content">
      {#if error}<p class="notice" role="alert">{error}</p>{:else if loading}<p
          class="muted"
          role="status"
        >
          Loading…
        </p>{:else}{@render children()}{/if}
    </div>
  </div>
</section>
