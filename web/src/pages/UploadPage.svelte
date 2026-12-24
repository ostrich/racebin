<script lang="ts">
  import UploadFolderField from "../components/UploadFolderField.svelte";
  import { appState } from "../app/state";
  import { getUpload, updateUpload, deleteUpload, type Upload } from "../api";
  import { createPageLoader } from "../app/pageLoader";
  import { confirmAction } from "../app/confirmations";
  import { showNotice } from "../app/notices";
  import { useDirtyForm } from "../app/dirtyForm";
  import { navigate } from "../navigation";
  import { formatByteSize, formatDate } from "../format";
  import { localDateTime, type ExpirationMode } from "../app/pasteExpiration";
  import ExpirationFields from "../components/ExpirationFields.svelte";
  import UploadLinks from "../components/UploadLinks.svelte";
  let { uploadId }: { uploadId: string } = $props();
  let item = $state<Upload>(),
    error = $state(""),
    busy = $state(false),
    editing = $state(false),
    zoom = $state(false);
  let folderId = $state("");
  let originalFolder = $derived(String(item?.folder_id ?? ""));
  let owner = $derived($appState.session.user?.id === item?.owner_id);
  let title = $state(""),
    visibility = $state(""),
    expirationMode = $state<ExpirationMode>("never"),
    expiresAt = $state("");
  let picture = $state<HTMLDivElement>();
  const loader = createPageLoader();
  $effect(() => {
    const id = uploadId;
    return loader.load(() => getUpload(id), {
      success: (v) => (item = v),
      failure: () => (error = "Upload unavailable or expired.")
    });
  });
  const originalTime = $derived(item?.expires_at ? localDateTime(new Date(item.expires_at)) : "");
  useDirtyForm(
    () =>
      editing &&
      (folderId !== originalFolder ||
        title !== item?.title ||
        visibility !== item.visibility ||
        expiresAt !== originalTime)
  );
  function edit() {
    if (!item) return;
    folderId = originalFolder;
    title = item.title;
    visibility = item.visibility;
    expiresAt = originalTime;
    expirationMode = expiresAt ? "custom" : "never";
    editing = true;
  }
  async function save() {
    if (!item) return;
    busy = true;
    try {
      item = await updateUpload(item, {
        title,
        visibility,
        ...(owner && folderId !== originalFolder
          ? { folder_id: folderId ? Number(folderId) : null }
          : {}),
        ...(expiresAt === originalTime
          ? {}
          : { expires_at: expiresAt ? new Date(expiresAt).toISOString() : null })
      });
      editing = false;
      showNotice("Upload updated.");
    } catch (e) {
      showNotice(e instanceof Error ? e.message : "Unable to update upload", "error");
    } finally {
      busy = false;
    }
  }
  async function remove() {
    if (
      !item ||
      !(await confirmAction({
        title: "Delete upload?",
        message: "This permanently removes the file and breaks all its links.",
        dangerous: true,
        confirmLabel: "Delete"
      }))
    )
      return;
    busy = true;
    try {
      await deleteUpload(item);
      editing = false;
      await navigate("/uploads");
    } catch (e) {
      showNotice(e instanceof Error ? e.message : "Unable to delete upload", "error");
    } finally {
      busy = false;
    }
  }
</script>

<section class="page-layout">
  {#if error}<p role="alert">{error}</p>{:else if item}
    <div class="page-heading">
      <h1>{item.title || item.filename}</h1>
      <div class="actions">
        {#if item.can_edit && !editing}<button class="button" onclick={edit}>Edit</button>{/if}
        {#if item.can_delete}<button class="button danger" disabled={busy} onclick={remove}
            >Delete</button
          >{/if}
        <a class="button primary" href={item.download_url} download>Download</a>
      </div>
    </div>
    {#if editing}
      <form
        class="panel stack"
        onsubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <label class="field"><span>Title</span><input bind:value={title} maxlength="200" /></label>
        <div class="upload-options">
          <label class="field"
            ><span>Visibility</span><select bind:value={visibility}
              ><option value="unlisted">Unlisted</option><option value="private">Private</option
              ></select
            ></label
          >
          {#if owner}<UploadFolderField bind:value={folderId} />{/if}
          <ExpirationFields bind:expirationMode bind:expiresAt />
        </div>
        <div class="actions">
          <button class="button primary" disabled={busy}>Save</button><button
            type="button"
            class="button"
            disabled={busy}
            onclick={() => (editing = false)}>Cancel</button
          >
        </div>
      </form>
    {/if}
    {#if item.kind === "image"}
      <div class="image-stage" bind:this={picture}>
        <button
          type="button"
          class="zoom-image"
          class:zoom
          aria-label="Actual size"
          aria-pressed={zoom}
          onclick={() => (zoom = !zoom)}
          ><img alt={item.title || item.filename} src={item.direct_url} /></button
        >
      </div>
      {#if document.fullscreenEnabled}<div class="actions">
          <button class="button" onclick={() => picture?.requestFullscreen()}>Full screen</button>
        </div>{/if}
    {:else}
      <a class="panel upload-line" href={item.download_url} download
        >{item.filename} · Download {formatByteSize(item.size_bytes)}</a
      >
    {/if}
    <p>
      {item.visibility} · {item.filename} · {formatByteSize(item.size_bytes)}
      {#if item.width}
        · {item.media_type} · {item.width} × {item.height}{/if} · Uploaded {formatDate(
        item.created_at
      )}{#if item.expires_at}
        · Expires {formatDate(item.expires_at)}{/if}
    </p>
    <UploadLinks items={[item]} />
  {/if}
</section>
