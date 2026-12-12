<script lang="ts">
  import { availableLanguageOptions, normalizeLanguage } from "../languages";
  import { appState } from "../app/state";

  let {
    value = $bindable(),
    disabled = false
  }: {
    value: string;
    disabled?: boolean;
  } = $props();

  let input = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();
  let open = $state(false);
  let query = $state("");
  let active = $state(-1);
  let options = $derived(availableLanguageOptions($appState.languages));
  let filtered = $derived.by(() => {
    const term = query.trim().toLowerCase();
    if (!term) return options;
    const exact = normalizeLanguage(term);
    const matches = options.filter((language) =>
      [language.id, language.label, ...(language.aliases ?? [])].some((name) =>
        name.toLowerCase().includes(term)
      )
    );
    return matches.sort((a, b) => Number(b.id === exact) - Number(a.id === exact));
  });
  $effect(() => {
    if (open && active >= 0) {
      list?.children[active]?.scrollIntoView?.({ block: "nearest" });
    }
  });

  function show(): void {
    if (disabled) return;
    query = "";
    open = true;
    active = -1;
    input?.select();
  }

  function filter(event: Event): void {
    query = (event.currentTarget as HTMLInputElement).value;
    open = true;
    active = -1;
  }

  function choose(language: string): void {
    value = language;
    query = "";
    open = false;
  }

  function blur(event: FocusEvent): void {
    const target = event.currentTarget as HTMLInputElement;
    open = false;
    const normalized = normalizeLanguage(target.value);
    if (normalized) value = normalized;
    else target.value = value;
  }

  function keydown(event: KeyboardEvent): void {
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      open = true;
      if (!filtered.length) return;
      active =
        event.key === "ArrowDown"
          ? (active + 1) % filtered.length
          : active <= 0
            ? filtered.length - 1
            : active - 1;
    } else if (event.key === "Enter" && open && active >= 0) {
      event.preventDefault();
      const option = filtered[active];
      if (option) choose(option.id);
    } else if (event.key === "Escape") {
      open = false;
      query = "";
      active = -1;
      (event.currentTarget as HTMLInputElement).value = value;
    }
  }
</script>

<div class="field language-field">
  <label class="field-label" for="language-input"
    >Language <small>Type to filter languages.</small></label
  >
  <div class="language-picker">
    {#if disabled}
      <input
        class="control"
        id="language-input"
        name="language"
        disabled
        value="Not applicable"
        autocomplete="off"
        role="combobox"
        aria-expanded="false"
        aria-controls="language-options-menu"
        placeholder="Type or choose"
      />
    {:else}
      <input
        class="control"
        bind:this={input}
        id="language-input"
        name="language"
        {value}
        autocomplete="off"
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls="language-options-menu"
        aria-activedescendant={open && active >= 0
          ? `language-option-${filtered[active]?.id}`
          : undefined}
        placeholder="Type or choose"
        onfocus={show}
        onclick={() => {
          if (!open) show();
        }}
        oninput={filter}
        onblur={blur}
        onkeydown={keydown}
      />
    {/if}
    {#if open && !disabled}
      <div
        bind:this={list}
        id="language-options-menu"
        class="language-options"
        role="listbox"
        tabindex="-1"
        onmousedown={(event) => event.preventDefault()}
      >
        {#each filtered as language, index (language.id)}
          <button
            id={`language-option-${language.id}`}
            type="button"
            role="option"
            tabindex="-1"
            class:active={index === active}
            class:selected={language.id === value}
            aria-selected={language.id === value}
            onclick={() => choose(language.id)}
          >
            {language.label}<small>{language.id}</small>
          </button>
        {:else}<p class="muted language-empty">No matching languages.</p>{/each}
      </div>
    {/if}
  </div>
</div>
