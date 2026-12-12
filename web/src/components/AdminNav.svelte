<script lang="ts">
  import Link from "./Link.svelte";
  import { appState } from "../app/state";
  import { locationState, navigate } from "../navigation";
  const groups = [
    {
      label: "Accounts",
      links: [
        ["users", "Users"],
        ["invitations", "Invitations"],
        ["api-keys", "API keys"]
      ]
    },
    {
      label: "Content",
      links: [
        ["pastes", "Pastes"],
        ["uploads", "Uploads"]
      ]
    },
    {
      label: "System",
      links: [
        ["settings", "Settings"],
        ["audit", "Audit log"]
      ]
    }
  ] as const;
  let visible = $derived(
    groups.filter((g) => g.label !== "System" || $appState.session.user?.role === "owner")
  );
  let section = $derived($locationState.path.split("/")[2]);
</script>

<aside class="section-nav sticky-sidebar" aria-label="Administration">
  <nav class="panel admin-links" aria-label="Admin sections">
    {#each visible as group}
      <div>
        <h2>{group.label}</h2>
        {#each group.links as [segment, label]}
          <Link href={"/admin/" + segment} aria-current={section === segment ? "page" : undefined}
            >{label}</Link
          >
        {/each}
      </div>
    {/each}
  </nav>
  <select
    class="admin-jump"
    aria-label="Administration section"
    value={section}
    onchange={(event) => {
      const target = event.currentTarget.value;
      event.currentTarget.value = section ?? "";
      void navigate("/admin/" + target);
    }}
  >
    {#each visible as group}<optgroup label={group.label}
        >{#each group.links as [segment, label]}<option value={segment}>{label}</option
          >{/each}</optgroup
      >{/each}
  </select>
</aside>
