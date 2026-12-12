<script lang="ts">
  import { type ExpirationMode, localDateTime } from "../app/pasteExpiration";
  let {
    expirationMode = $bindable(),
    expiresAt = $bindable()
  }: { expirationMode: ExpirationMode; expiresAt: string } = $props();
  function changeExpirationMode(event: Event): void {
    const mode = (event.currentTarget as HTMLSelectElement).value as ExpirationMode;
    expirationMode = mode;
    if (mode === "never" || mode === "custom") {
      expiresAt = "";
      return;
    }

    const expiration = new Date();
    if (mode === "1h") expiration.setHours(expiration.getHours() + 1);
    else if (mode === "12h") expiration.setHours(expiration.getHours() + 12);
    else if (mode === "1d") expiration.setDate(expiration.getDate() + 1);
    else if (mode === "1w") expiration.setDate(expiration.getDate() + 7);
    else if (mode === "30d") expiration.setDate(expiration.getDate() + 30);
    else expiration.setDate(expiration.getDate() + 365);
    expiration.setSeconds(0, 0);
    expiresAt = localDateTime(expiration);
  }

  function customizeExpiration(): void {
    if (expirationMode !== "never" && expirationMode !== "custom") {
      expirationMode = "custom";
    }
  }
</script>

<label class="field expiration-mode-field"
  ><span>Expiration</span><select value={expirationMode} onchange={changeExpirationMode}>
    <option value="never">Never</option><option value="1h">1 hour</option>
    <option value="12h">12 hours</option><option value="1d">1 day</option>
    <option value="1w">1 week</option><option value="30d">30 days</option>
    <option value="1y">1 year</option><option value="custom">Custom…</option>
  </select></label
>
<label class="field expiration-time-field"
  ><span>Date and time</span>
  {#if expirationMode === "never"}
    <input type="text" value="Not applicable" disabled />
  {:else}
    <input type="datetime-local" bind:value={expiresAt} required oninput={customizeExpiration} />
  {/if}
</label>
