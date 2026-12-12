<script lang="ts">
  import { createPasswordReset } from "../../api";
  import { showNotice } from "../../app/notices";
  let { userId }: { userId: number } = $props();
  let dialog: HTMLDialogElement,
    field: HTMLInputElement,
    url = $state(""),
    busy = $state(false),
    failed = $state(false);
  async function create() {
    busy = true;
    try {
      const result = await createPasswordReset(userId);
      url = new URL(result.url, location.origin).href;
      failed = false;
      dialog.showModal();
    } catch (e) {
      showNotice(e instanceof Error ? e.message : "Unable to create reset link", "error");
    } finally {
      busy = false;
    }
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(url);
      showNotice("Password reset link copied.");
      dialog.close();
    } catch {
      failed = true;
      field.focus();
      field.select();
    }
  }
</script>

<button class="button" disabled={busy} onclick={create}>Create reset link</button>
<dialog
  class="site-dialog invitation-dialog"
  bind:this={dialog}
  aria-labelledby="reset-title"
  onclose={() => (url = "")}
>
  <div class="dialog-form">
    <h2 id="reset-title">Password reset link</h2>
    <p>Valid once for one hour. Copy this link before closing.</p>
    <div class="copy-field">
      <input aria-label="Password reset URL" readonly value={url} bind:this={field} /><button
        class="button primary"
        onclick={copy}>Copy link</button
      >
    </div>
    {#if failed}<p role="alert">Clipboard unavailable. Copy the selected link manually.</p>{/if}
    <div class="actions"><button class="button" onclick={() => dialog.close()}>Close</button></div>
  </div>
</dialog>
