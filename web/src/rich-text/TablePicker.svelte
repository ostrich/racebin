<script lang="ts">
  import { onMount, tick } from "svelte";
  import Icon from "../components/Icon.svelte";
  import type { Editor } from "@tiptap/core";
  let {
    editor,
    disabled,
    title,
    label
  }: { editor: Editor; disabled: boolean; title: string; label: string } = $props();
  let tableTool = $state<HTMLDivElement>();
  let tablePickerOpen = $state(false);
  let tableRows = $state(1);
  let tableColumns = $state(1);
  let tablePickerTop = $state(0);
  let tablePickerLeft = $state(0);
  let tablePickerPositioned = $state(false);
  const tablePickerSize = 8;
  const tableSizeLabel = (rows: number, columns: number) =>
    `${rows} ${rows === 1 ? "row" : "rows"} by ${columns} ${columns === 1 ? "column" : "columns"}`;

  async function openTablePicker(): Promise<void> {
    tablePickerOpen = !tablePickerOpen;
    tablePickerPositioned = false;
    tableRows = 1;
    tableColumns = 1;
    if (tablePickerOpen) {
      await tick();
      const trigger = tableTool?.querySelector<HTMLButtonElement>(".table-picker-trigger");
      const picker = tableTool?.querySelector<HTMLElement>(".table-picker");
      if (trigger && picker) {
        const triggerBox = trigger.getBoundingClientRect();
        const toolbarBox = trigger.closest(".rich-text-toolbar")!.getBoundingClientRect();
        const pickerBox = picker.getBoundingClientRect();
        tablePickerLeft = Math.max(
          8,
          Math.min(triggerBox.left, window.innerWidth - pickerBox.width - 8)
        );
        const below = toolbarBox.bottom + 6;
        tablePickerTop =
          below + pickerBox.height <= window.innerHeight - 8
            ? below
            : Math.max(8, toolbarBox.top - pickerBox.height - 6);
        tablePickerPositioned = true;
      }
      requestAnimationFrame(() => {
        tableTool?.querySelector<HTMLButtonElement>('[data-table-cell="1-1"]')?.focus();
      });
    }
  }
  function insertTable(rows: number, columns: number): void {
    editor.chain().focus().insertTable({ rows, cols: columns, withHeaderRow: true }).run();
    tablePickerOpen = false;
  }
  function tablePickerKeydown(event: KeyboardEvent, row: number, column: number): void {
    if (event.key === "Escape") {
      event.preventDefault();
      tablePickerOpen = false;
      tableTool?.querySelector<HTMLButtonElement>(".table-picker-trigger")?.focus();
      return;
    }
    const movement: Record<string, [number, number]> = {
      ArrowUp: [-1, 0],
      ArrowDown: [1, 0],
      ArrowLeft: [0, -1],
      ArrowRight: [0, 1]
    };
    const delta = movement[event.key];
    if (!delta) return;
    event.preventDefault();
    const nextRow = Math.min(tablePickerSize, Math.max(1, row + delta[0]));
    const nextColumn = Math.min(tablePickerSize, Math.max(1, column + delta[1]));
    tableRows = nextRow;
    tableColumns = nextColumn;
    tableTool
      ?.querySelector<HTMLButtonElement>(`[data-table-cell="${nextRow}-${nextColumn}"]`)
      ?.focus();
  }
  onMount(() => {
    const closePicker = (event: PointerEvent) => {
      if (tablePickerOpen && !tableTool?.contains(event.target as Node)) tablePickerOpen = false;
    };
    document.addEventListener("pointerdown", closePicker);
    return () => document.removeEventListener("pointerdown", closePicker);
  });
</script>

<div class="table-tool" bind:this={tableTool}>
  <button
    type="button"
    class="table-picker-trigger"
    {title}
    aria-label={label}
    {disabled}
    aria-haspopup="grid"
    aria-expanded={tablePickerOpen}
    onclick={openTablePicker}
  >
    <Icon name="table-2" />
  </button>
  {#if tablePickerOpen}
    <div
      class:positioned={tablePickerPositioned}
      class="table-picker"
      role="dialog"
      aria-label="Choose table size"
      style={`top:${tablePickerTop}px;left:${tablePickerLeft}px`}
    >
      <div
        class="table-picker-grid"
        role="grid"
        aria-label={`${tableRows} rows by ${tableColumns} columns`}
      >
        {#each Array(tablePickerSize) as _, row}
          <div role="row">
            {#each Array(tablePickerSize) as _, column}
              <button
                type="button"
                role="gridcell"
                tabindex={row + 1 === tableRows && column + 1 === tableColumns ? 0 : -1}
                data-table-cell={`${row + 1}-${column + 1}`}
                class:selected={row < tableRows && column < tableColumns}
                aria-label={tableSizeLabel(row + 1, column + 1)}
                onmouseenter={() => {
                  tableRows = row + 1;
                  tableColumns = column + 1;
                }}
                onfocus={() => {
                  tableRows = row + 1;
                  tableColumns = column + 1;
                }}
                onkeydown={(event) => tablePickerKeydown(event, row + 1, column + 1)}
                onclick={() => insertTable(row + 1, column + 1)}
              ></button>
            {/each}
          </div>
        {/each}
      </div>
      <output aria-live="polite">{tableRows} × {tableColumns} table</output>
    </div>
  {/if}
</div>
