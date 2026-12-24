<script lang="ts">
  import UploadFolderField from "../components/UploadFolderField.svelte";
  import { untrack, onDestroy } from "svelte";
  import { createUpload, type Upload } from "../api";
  import { appState } from "../app/state";
  import { refreshSession } from "../app/session";
  import { useDirtyForm } from "../app/dirtyForm";
  import { formatByteSize } from "../format";
  import type { ExpirationMode } from "../app/pasteExpiration";
  import ExpirationFields from "../components/ExpirationFields.svelte";
  import UploadLinks from "../components/UploadLinks.svelte";
  import Link from "../components/Link.svelte";
  let { query }: { query: URLSearchParams } = $props();
  const hosting = $derived($appState.session.user ? $appState.session.hosting : undefined);
  const image = $derived(query.get("kind") === "image");
  const allowed = $derived(image ? hosting?.image_hosting : hosting?.file_hosting);
  const limit = $derived((image ? hosting?.image_limit_mib : hosting?.file_limit_mib) ?? 0);
  type Entry = {
    file: File;
    key: string;
    title: string;
    preview?: string;
    state: "ready" | "waiting" | "sending" | "failed" | "done" | "cancelled" | "invalid";
    percent: number;
    error?: string;
    result?: Upload;
    controller?: AbortController;
    fields?: Record<string, string>;
  };
  let folderId = $state(untrack(() => query.get("folder_id") ?? ""));
  let entries = $state<Entry[]>([]);
  let results = $derived(entries.flatMap((e) => (e.result ? [e.result] : [])));
  let visibility = $state("unlisted"),
    expiresAt = $state(""),
    expirationMode = $state<ExpirationMode>("never");
  let running = $state(false),
    disposed = false;
  useDirtyForm(() =>
    entries.some((e) => ["ready", "waiting", "sending", "failed"].includes(e.state))
  );
  function add(files: FileList | null) {
    if (!allowed || !files || running) return;
    for (const file of files) {
      const error = !file.size
        ? "Empty file"
        : file.size > limit * 1048576
          ? "File too large"
          : undefined;
      const preview =
        image && !error && /^image\/(png|jpeg|gif|webp)$/.test(file.type)
          ? URL.createObjectURL(file)
          : undefined;
      entries.push({
        file,
        preview,
        title: "",
        key: crypto.randomUUID(),
        state: error ? "invalid" : "ready",
        percent: 0,
        error
      });
    }
  }
  function discard(entry: Entry) {
    entry.controller?.abort();
    if (entry.preview) URL.revokeObjectURL(entry.preview);
    entries = entries.filter((e) => e !== entry);
  }
  onDestroy(() => {
    disposed = true;
    for (const entry of entries) {
      entry.controller?.abort();
      if (entry.preview) URL.revokeObjectURL(entry.preview);
    }
  });
  async function worker() {
    while (!disposed) {
      const entry = entries.find((e) => e.state === "waiting");
      if (!entry) return;
      entry.state = "sending";
      const controller = new AbortController();
      entry.controller = controller;
      entry.percent = 0;
      entry.error = undefined;
      try {
        entry.result = await createUpload(
          entry.file,
          entry.fields!,
          entry.key,
          controller.signal,
          (value) => (entry.percent = value)
        );
        entry.state = "done";
      } catch (error) {
        entry.state = controller.signal.aborted ? "cancelled" : "failed";
        entry.error = controller.signal.aborted
          ? "Cancelled"
          : error instanceof Error
            ? error.message
            : "Upload failed";
      } finally {
        entry.controller = undefined;
      }
    }
  }
  async function start(retry?: Entry) {
    if (running || !allowed) return;
    for (const entry of entries) {
      if (retry ? entry !== retry : entry.state !== "ready") continue;
      entry.fields ??= {
        kind: image ? "image" : "file",
        title: entry.title,
        ...(folderId ? { folder_id: folderId } : {}),
        visibility,
        ...(expiresAt ? { expires_at: new Date(expiresAt).toISOString() } : {})
      };
      entry.state = "waiting";
    }
    running = true;
    await Promise.all([worker(), worker()]);
    running = false;
    if (!disposed) void refreshSession().catch(() => {});
  }
</script>

<svelte:window
  onpaste={(e) => {
    if (e.clipboardData?.files.length && allowed && !running) {
      e.preventDefault();
      add(e.clipboardData.files);
    }
  }}
/>
<section class="page-layout">
  <div class="page-heading">
    <h1>Upload {image ? "images" : "files"}</h1>
    <Link href={folderId ? "/uploads?folder_id=" + encodeURIComponent(folderId) : "/uploads"}
      >My uploads</Link
    >
  </div>
  {#if allowed && hosting}
    <form
      class="stack"
      onsubmit={(e) => {
        e.preventDefault();
        void start();
      }}
    >
      <div class="panel stack">
        <div
          class="upload-drop"
          role="group"
          aria-label="Add files"
          ondragover={(e) => e.preventDefault()}
          ondrop={(e) => {
            e.preventDefault();
            add(e.dataTransfer?.files ?? null);
          }}
        >
          <strong>Drop {image ? "images" : "files"} here or paste from the clipboard</strong>
          <input
            aria-label="Choose files"
            type="file"
            multiple
            disabled={running}
            accept={image ? "image/jpeg,image/png,image/webp,image/gif" : undefined}
            onchange={(e) => {
              add(e.currentTarget.files);
              e.currentTarget.value = "";
            }}
          />
          <span
            >{image ? "JPEG, PNG, GIF or WebP · " + hosting.image_megapixels + " MP · " : ""}{limit} MiB
            each · {formatByteSize(Math.max(0, hosting.upload_quota_bytes - hosting.upload_bytes))} available</span
          >
        </div>
        {#if image}<p>
            Original images are shared unchanged, including any location and camera metadata.
          </p>{/if}
        <fieldset class="upload-options" disabled={running}>
          <label class="field"
            ><span>Visibility</span><select bind:value={visibility}
              ><option value="unlisted">Unlisted</option><option value="private">Private</option
              ></select
            ></label
          >
          <UploadFolderField bind:value={folderId} />
          <ExpirationFields bind:expirationMode bind:expiresAt />
        </fieldset>
        <p class="muted">
          {visibility === "private"
            ? "Only you and authorized administrators can access private uploads."
            : "Anyone with the link can access an unlisted upload."} Each file gets its own link.
        </p>
      </div>
      {#if results.length > 1}<UploadLinks items={results} />{/if}
      {#each entries as entry (entry.key)}
        <div class="panel stack">
          <div class="upload-line">
            {#if entry.preview}<img class="upload-thumb" src={entry.preview} alt="" />{/if}
            <div class="upload-info">
              {#if entry.result}<Link href={"/uploads/" + entry.result.id}>{entry.file.name}</Link
                >{:else}<strong>{entry.file.name}</strong>{/if}
              <span>{formatByteSize(entry.file.size)}</span>
            </div>
            {#if entry.state === "ready"}<input
                aria-label={"Title for " + entry.file.name}
                placeholder="Optional title"
                maxlength="200"
                bind:value={entry.title}
              />{/if}
            {#if entry.state === "sending"}<progress
                max="100"
                value={entry.percent}
                aria-label="Progress"
              ></progress><button
                class="button"
                type="button"
                onclick={() => entry.controller?.abort()}>Cancel</button
              >
            {:else if !entry.result}
              {#if entry.fields && entry.state !== "waiting"}<button
                  type="button"
                  class="button"
                  disabled={running}
                  onclick={() => start(entry)}>Retry</button
                >{/if}
              <button type="button" class="button" onclick={() => discard(entry)}>Remove</button>
            {/if}
          </div>
          {#if entry.error}<p role="alert">{entry.error}</p>{/if}
          {#if entry.result}<UploadLinks items={[entry.result]} />{:else if entry.fields}<span
              >{entry.fields.visibility} · {entry.state}</span
            >{/if}
        </div>
      {/each}
      <div class="actions">
        <button
          class="button primary"
          disabled={running || !entries.some((e) => e.state === "ready")}
          >{running ? "Uploading…" : "Upload"}</button
        >
      </div>
    </form>
  {:else}<p>Hosting is not enabled for this type of upload.</p>{/if}
</section>
