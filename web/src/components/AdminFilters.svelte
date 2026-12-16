<script lang="ts">
  import { navigate } from "../navigation";
  import Icon from "./Icon.svelte";
  import Link from "./Link.svelte";
  import OwnerPicker from "./OwnerPicker.svelte";
  type Filter = {
    key: string;
    label: string;
    type?: "date" | "number" | "text";
    options?: string[][];
  };
  let {
    query,
    placeholder,
    filters = [],
    sorts = [],
    searchKey = "search",
    owners
  }: {
    query: URLSearchParams;
    placeholder: string;
    filters?: Filter[];
    sorts?: string[][];
    searchKey?: string;
    owners?: Map<number, string>;
  } = $props();
  let open = $state(false);
  let active = $derived(filters.filter((f) => query.has(f.key)));
  let sort = $derived(
    sorts.find(
      ([key, , dir]) =>
        key === query.get("sort") && (!query.has("direction") || dir === query.get("direction"))
    ) ?? sorts[0]
  );
  function url(changes: Record<string, string>) {
    const next = new URLSearchParams(query);
    next.delete("page");
    for (const [key, value] of Object.entries(changes))
      if (value) next.set(key, value);
      else next.delete(key);
    return location.pathname + (next.size ? "?" + next : "");
  }
  function submit(e: SubmitEvent) {
    e.preventDefault();
    const data = new FormData(e.currentTarget as HTMLFormElement);
    const changes: Record<string, string> = {};
    data.forEach(
      (v, k) =>
        (changes[k] =
          k.startsWith("created_") && v
            ? new Date(String(v) + "T00:00:00").toISOString()
            : String(v).trim())
    );
    open = false;
    void navigate(url(changes));
  }
  function localDate(value: string | null) {
    if (!value) return "";
    const d = new Date(value);
    if (!Number.isFinite(+d)) return "";
    return new Date(+d - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10);
  }
  function label(f: Filter) {
    const v = query.get(f.key)!;
    if (f.type === "date") return localDate(v);
    return f.key === "owner_id"
      ? (owners?.get(Number(v)) ?? "User #" + v)
      : (f.options?.find(([value]) => value === v)?.[1] ?? v);
  }
</script>

<form class="paste-filter-form" onsubmit={submit}>
  <div class="paste-filter-toolbar list-filter-bar">
    <div class="paste-search">
      <label class="field"
        ><span>Search</span><input
          type="search"
          name={searchKey}
          {placeholder}
          value={query.get(searchKey) ?? ""}
        /></label
      >
      <button class="button primary"><Icon name="search" />Search</button>
    </div>
    {#if filters.length}<button
        type="button"
        class="button filter-toggle"
        aria-expanded={open}
        onclick={() => (open = !open)}
        ><Icon name="list-filter" /> Filters{#if active.length}<span class="filter-count"
            >{active.length}</span
          >{/if}</button
      >{/if}
    {#if sorts.length}<select
        aria-label="Sort"
        class="admin-sort"
        value={sorts.indexOf(sort!)}
        onchange={(e) => {
          const i = Number(e.currentTarget.value);
          const [key, , direction] = sorts[i]!;
          void navigate(url({ sort: i ? key! : "", direction: i ? (direction ?? "") : "" }));
        }}
        >{#each sorts as choice, i}<option value={i}>Sort: {choice[1]}</option>{/each}</select
      >{/if}
  </div>
  {#if open}<div class="admin-filter-fields">
      {#each filters as f}
        {#if f.key === "owner_id"}<OwnerPicker value={query.get(f.key)} />{:else if f.type}<label
            class="field"
            ><span>{f.label}</span><input
              name={f.key}
              type={f.type}
              min={f.type === "number" ? 0 : undefined}
              value={f.type === "date" ? localDate(query.get(f.key)) : (query.get(f.key) ?? "")}
            /></label
          >{:else}
          <label class="field"
            ><span>{f.label}</span><select name={f.key} value={query.get(f.key) ?? ""}
              ><option value="">Any</option>{#each f.options ?? [] as [key, text]}<option
                  value={key}>{text}</option
                >{/each}</select
            ></label
          >
        {/if}
      {/each}
      <button class="button">Apply filters</button>
    </div>{/if}
  {#if active.length || query.has(searchKey)}
    <div class="active-filters">
      {#if query.has(searchKey)}<Link class="filter-chip" href={url({ [searchKey]: "" })}
          >Search: {query.get(searchKey)} ×</Link
        >{/if}{#each active as f}<Link class="filter-chip" href={url({ [f.key]: "" })}
          >{f.label}: {label(f)} ×</Link
        >{/each}
      <Link
        href={url(
          Object.fromEntries([searchKey, ...filters.map((f) => f.key)].map((k) => [k, ""]))
        )}>Clear all</Link
      >
    </div>
  {/if}
</form>
