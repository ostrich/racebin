<script lang="ts">
  import { listAdminUsers, getAdminUser } from "../api";
  import type { AdminUser } from "../types";
  let { value }: { value: string | null } = $props();
  let field: HTMLInputElement;
  $effect(() => {
    field.setCustomValidity(search && !chosen ? "Choose an account or clear the search." : "");
  });
  let search = $state(""),
    chosen = $state(""),
    items = $state<AdminUser[]>([]),
    error = $state("");
  $effect(() => {
    const id = value;
    let live = true;
    chosen = id ?? "";
    search = "";
    if (id)
      void getAdminUser(Number(id))
        .then((u) => {
          if (live && chosen === id) search = u.username;
        })
        .catch(() => {
          if (live && chosen === id) search = "User #" + id;
        });
    return () => {
      live = false;
    };
  });
  $effect(() => {
    const text = search.trim();
    if (chosen || !text) return;
    let live = true;
    const timer = setTimeout(() => {
      void listAdminUsers(new URLSearchParams({ search: text, page_size: "8" }))
        .then((p) => {
          if (live) {
            items = p.items;
            error = p.items.length ? "" : "No matching accounts";
          }
        })
        .catch(() => {
          if (live) error = "Unable to find users";
        });
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });
</script>

<div class="owner-picker">
  <label class="field"
    ><span>Owner</span><input
      type="search"
      bind:this={field}
      autocomplete="off"
      placeholder="Find a username"
      bind:value={search}
      oninput={() => {
        chosen = "";
        items = [];
        error = "";
      }}
      onkeydown={(e) => {
        if (!chosen && search && e.key === "Enter") {
          e.preventDefault();
          e.currentTarget.closest(".owner-picker")?.querySelector("button")?.focus();
        }
      }}
    /></label
  >
  <input type="hidden" name="owner_id" value={chosen} />
  {#if search && !chosen}<div class="owner-results panel">
      {#each items as user}<button
          type="button"
          class="button"
          onclick={() => {
            chosen = String(user.id);
            search = user.username;
          }}>{user.username}</button
        >{/each}<small role="status">{error || "Choose a user"}</small>
    </div>{/if}
</div>
