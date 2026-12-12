<script lang="ts" generics="T extends {id:string|number}">
  import { selectRange, countBatchFailures } from "../app/selection";
  import type { Snippet } from "svelte";
  import { confirmAction } from "../app/confirmations";
  import { showNotice } from "../app/notices";
  type Action = {
    label: string;
    message: string;
    danger?: boolean;
    each?: (row: T) => Promise<unknown>;
    batch?: (items: T[]) => Promise<unknown>;
  };
  let {
    items,
    total,
    noun,
    actions,
    eligible = () => true,
    refresh,
    children
  }: {
    items: T[];
    total: number;
    noun: string;
    actions: Action[];
    eligible?: (item: T) => boolean;
    refresh: () => void;
    children: Snippet<[Snippet<[T]>]>;
  } = $props();
  let selected = $state(new Set<T["id"]>()),
    anchor = $state<T["id"]>(),
    busy = $state(false),
    index = $state(0);
  let rows = $derived(items.filter(eligible));
  $effect(() => {
    rows;
    selected = new Set();
    anchor = undefined;
    index = 0;
  });
  function toggle(item: T, event: MouseEvent) {
    selected = selectRange<T["id"]>(
      rows,
      selected,
      event.shiftKey ? anchor : undefined,
      item.id,
      (event.currentTarget as HTMLInputElement).checked
    );
    anchor = item.id;
  }
  async function run() {
    const action = actions[index];
    if (!action || busy) return;
    const targets = rows.filter((row) => selected.has(row.id));
    if (
      !(await confirmAction({
        title: action.label + "?",
        message: targets.length + " selected. " + action.message,
        confirmLabel: action.label,
        dangerous: action.danger ?? true
      }))
    )
      return;
    busy = true;
    try {
      let failed = 0;
      if (action.batch) await action.batch(targets);
      else if (action.each) failed = await countBatchFailures(targets, action.each);
      showNotice(
        failed
          ? `${failed} of ${targets.length} failed. Check permissions and changes before retrying.`
          : action.label + " completed.",
        failed ? "error" : "default"
      );
      refresh();
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Action failed", "error");
    } finally {
      busy = false;
    }
  }
</script>

{#snippet checkbox(row: T)}
  <input
    type="checkbox"
    aria-label={"Select " + noun + " " + row.id}
    disabled={!eligible(row)}
    checked={selected.has(row.id)}
    onclick={(e) => toggle(row, e)}
  />
{/snippet}
<div class="bulk-list" inert={busy} aria-busy={busy}>
  <div class="bulk-toolbar">
    {#if rows.length}<label class="check"
        ><input
          type="checkbox"
          aria-label="Select all on page"
          checked={selected.size === rows.length}
          indeterminate={selected.size > 0 && selected.size < rows.length}
          onchange={(e) => {
            selected = new Set(e.currentTarget.checked ? rows.map((row) => row.id) : []);
            anchor = undefined;
          }}
        />
        {selected.size ? selected.size + " selected" : "Select all on page"}</label
      >{/if}
    {#if selected.size}
      {#if actions.length > 1}<select aria-label="Bulk action" bind:value={index}
          >{#each actions as action, i}<option value={i}>{action.label}</option>{/each}</select
        >{/if}
      <button class="button" class:danger={actions[index]?.danger !== false} onclick={run}
        >{actions.length > 1 ? "Apply" : actions[0]?.label}</button
      >
    {:else}<span class="muted">{total} {noun}{total === 1 ? "" : "s"}</span>{/if}
  </div>
  {@render children(checkbox)}
</div>
