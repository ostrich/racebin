<script lang="ts">
  import { anchoredPopover } from "../components/anchoredPopover";
  import Icon from "../components/Icon.svelte";
  import type { Editor } from "@tiptap/core";
  let {
    editor,
    disabled,
    title,
    label
  }: { editor: Editor; disabled: boolean; title: string; label: string } = $props();
  const pickerId = $props.id();
  let trigger: HTMLButtonElement;
  let picker: HTMLDivElement;
  let tableRows = $state(1);
  let tableColumns = $state(1);
  const tablePickerSize = 8;
  const tableSizeLabel = (rows: number, columns: number) =>
    `${rows} ${rows === 1 ? "row" : "rows"} by ${columns} ${columns === 1 ? "column" : "columns"}`;

  function insertTable(rows: number, columns: number): void {
    editor.chain().focus().insertTable({ rows, cols: columns, withHeaderRow: true }).run();
    picker.hidePopover();
  }
  function tablePickerKeydown(event: KeyboardEvent, row: number, column: number): void {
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
    picker
      .querySelector<HTMLButtonElement>(`[data-table-cell="${nextRow}-${nextColumn}"]`)
      ?.focus();
  }
</script>

<div class="table-tool">
  <button
    type="button"
    class="table-picker-trigger"
    {title}
    aria-label={label}
    {disabled}
    aria-haspopup="dialog"
    bind:this={trigger}
    popovertarget={pickerId}
  >
    <Icon name="table-2" />
  </button>
  <div
    id={pickerId}
    bind:this={picker}
    class="anchored-popover table-picker"
    popover="auto"
    use:anchoredPopover={{
      trigger: () => trigger,
      verticalAnchor: () => trigger.closest(".rich-text-toolbar") ?? trigger,
      margin: 8,
      focus: '[data-table-cell="1-1"]'
    }}
    onbeforetoggle={() => {
      tableRows = 1;
      tableColumns = 1;
    }}
    role="dialog"
    aria-label="Choose table size"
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
</div>
