<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import {
    convertPaste,
    deletePaste as deletePasteRequest,
    getPasteSource,
    listFolders,
    uploadAttachments,
    type Conversion
  } from "../api";
  import AttachmentList from "../components/AttachmentList.svelte";
  import AttachmentPicker from "../components/AttachmentPicker.svelte";
  import CodeEditor from "../components/CodeEditor.svelte";
  import ConversionDialog from "../components/ConversionDialog.svelte";
  import LanguagePicker from "../components/LanguagePicker.svelte";
  import Link from "../components/Link.svelte";
  import { pasteDisplayTitle } from "../format";
  import { confirmAction } from "../app/confirmations";
  import { useDirtyForm } from "../app/dirtyForm";
  import { stagePasteHandoff } from "../app/pasteHandoff";
  import {
    isSaving,
    transitionSave,
    type SaveState,
    type ConversionState
  } from "../app/editorWorkflow";
  import { normalizeLanguage } from "../languages";
  import { showNotice } from "../app/notices";
  import { holdNavigation, navigate } from "../navigation";
  import { appState } from "../app/state";
  import type { Folder, FolderOverview, Paste } from "../types";

  type ContentKind = "text" | "markdown";
  import { type ExpirationMode, initialExpiration, localDateTime } from "../app/pasteExpiration";
  import { registerDraft, takeDraft } from "../app/pasteDraft";
  import { creationAttempt, submitContent, withEditRevision } from "../app/pasteSubmission";
  let key = creationAttempt();
  let mounted = true;
  onDestroy(() => {
    mounted = false;
  });
  let originalExpiration = "";

  let { pasteId }: { pasteId?: string } = $props();
  let paste = $state<Paste | null>(null);
  let loading = $state(false);
  let error = $state("");
  let selectedAttachments = $state<File[]>([]);
  let conversionDialog: ConversionDialog;
  let title = $state("");
  let content = $state("");
  let markdown = $state("");
  let markdownLanguage = $state("markdown");
  let visualSource = "";
  let visualRevision = $state(0);
  let richMode = $state<"visual" | "markdown">("visual");
  let contentKind = $state<ContentKind>("text");
  let folderId = $state("");
  let folders = $state<Folder[]>([]);
  let language = $state("plaintext");
  let visibility = $state("unlisted");
  let expirationMode = $state<ExpirationMode>("never");
  let expiresAt = $state("");
  let readLimit = $state<string | number | undefined>("");
  let saveState = $state<SaveState>({ phase: "idle" });
  let conversionState = $state<ConversionState>({ phase: "idle" });
  let submitting = $derived(isSaving(saveState));
  let switching = $derived(conversionState.phase !== "idle");
  let editorHeight = $state(410);
  let editorHeightCustomized = false;
  let baseline = $state("");
  let initialized = $state(false);
  const dirtyGuard = useDirtyForm(() => dirty);
  const initialLoadReady = holdNavigation();
  const minimumEditorHeight = 240;
  const minimumAutomaticEditorHeight = 340;
  const defaultPageBottomBuffer = 42;
  let canOrganize = $derived(!paste || paste.owner_id === $appState.session.user?.id);

  function trackEditorResize(node: HTMLElement): { destroy: () => void } {
    const form = node.closest("form");
    let pointerStartHeight: number | null = null;
    let fitFrame = 0;
    let expectedAutomaticHeight: number | null = null;

    function fitToViewport(): void {
      if (editorHeightCustomized) return;
      if (!form) return;
      const editorBounds = node.getBoundingClientRect();
      const formBounds = form.getBoundingClientRect();
      const viewportHeight = window.visualViewport?.height ?? window.innerHeight;
      const viewportBuffer =
        Number.parseFloat(
          getComputedStyle(document.documentElement).getPropertyValue("--page-padding-bottom")
        ) || defaultPageBottomBuffer;
      const remainingFormHeight = formBounds.bottom - editorBounds.bottom;
      if (remainingFormHeight < 0) {
        scheduleFit();
        return;
      }
      expectedAutomaticHeight = Math.max(
        minimumAutomaticEditorHeight,
        viewportHeight - editorBounds.top - remainingFormHeight - viewportBuffer
      );
      editorHeight = expectedAutomaticHeight;
    }

    function scheduleFit(): void {
      cancelAnimationFrame(fitFrame);
      fitFrame = requestAnimationFrame(fitToViewport);
    }

    const observer = new ResizeObserver(() => {
      const resizedHeight = Number.parseFloat(node.style.height);
      if (
        expectedAutomaticHeight !== null &&
        Math.abs(resizedHeight - expectedAutomaticHeight) <= 1
      ) {
        expectedAutomaticHeight = null;
        return;
      }
      if (Number.isFinite(resizedHeight) && Math.abs(resizedHeight - editorHeight) > 1) {
        editorHeightCustomized = true;
        editorHeight = Math.max(minimumEditorHeight, Math.round(resizedHeight));
      }
    });
    const layoutObserver = new ResizeObserver(scheduleFit);
    const beginResize = (): void => {
      pointerStartHeight = node.getBoundingClientRect().height;
    };
    const finishResize = (): void => {
      if (
        pointerStartHeight !== null &&
        Math.abs(node.getBoundingClientRect().height - pointerStartHeight) > 1
      ) {
        editorHeightCustomized = true;
      }
      pointerStartHeight = null;
    };
    observer.observe(node);
    if (form) layoutObserver.observe(form);
    node.addEventListener("pointerdown", beginResize);
    window.addEventListener("pointerup", finishResize);
    window.addEventListener("resize", scheduleFit);
    window.visualViewport?.addEventListener("resize", scheduleFit);
    scheduleFit();
    return {
      destroy: () => {
        cancelAnimationFrame(fitFrame);
        observer.disconnect();
        layoutObserver.disconnect();
        node.removeEventListener("pointerdown", beginResize);
        window.removeEventListener("pointerup", finishResize);
        window.removeEventListener("resize", scheduleFit);
        window.visualViewport?.removeEventListener("resize", scheduleFit);
      }
    };
  }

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

  function attachmentFingerprint(): string {
    return selectedAttachments
      .map((file) => `${file.name}:${file.size}:${file.lastModified}`)
      .join("|");
  }

  function snapshot(selectedAttachmentFingerprint = attachmentFingerprint()): string {
    const effectiveKind = contentKind === "markdown" && !markdown.trim() ? "text" : contentKind;
    return JSON.stringify({
      title,
      content,
      markdown: effectiveKind === "markdown" ? markdown : null,
      contentKind: effectiveKind,
      folderId,
      language: effectiveKind === "text" ? language : null,
      visibility,
      expirationMode,
      expiresAt,
      readLimit,
      attachmentSelection: selectedAttachmentFingerprint
    });
  }
  let dirty = $derived(initialized && snapshot() !== baseline);

  function initialize(source?: Paste): void {
    paste = source ?? null;
    title = source?.title ?? "";
    content = source?.content ?? "";
    markdown = source?.format === "markdown" ? source.content : "";
    contentKind = source?.format ?? $appState.config.default_format;
    folderId = source?.folder_id
      ? String(source.folder_id)
      : source
        ? ""
        : (new URLSearchParams(location.search).get("folder_id") ?? "");
    language =
      normalizeLanguage(source?.language ?? $appState.config.default_language) ??
      source?.language ??
      "plaintext";
    visibility = source?.visibility ?? $appState.config.default_visibility;
    originalExpiration = initialExpiration(source, $appState.config.default_expiration_seconds);
    expiresAt = originalExpiration;
    expirationMode = expiresAt ? "custom" : "never";
    readLimit = source?.read_limit ? String(source.read_limit) : "";
    void tick().then(() => {
      baseline = snapshot();
      initialized = true;
      initialLoadReady();
    });
  }

  onDestroy(
    registerDraft(() =>
      dirty
        ? {
            title,
            content,
            markdown,
            contentKind,
            richMode,
            folderId,
            language,
            visibility,
            expirationMode,
            expiresAt,
            readLimit,
            selectedAttachments,
            baseline,
            originalExpiration,
            paste,
            key
          }
        : null
    )
  );

  onMount(() => {
    void listFolders()
      .then((result) => {
        folders = result.items;
      })
      .catch((reason) =>
        showNotice(reason instanceof Error ? reason.message : "Unable to load folders", "error")
      );
    const recovered = takeDraft($appState.session.user?.id);
    if (recovered) {
      ({
        title,
        content,
        markdown,
        contentKind,
        richMode,
        folderId,
        language,
        visibility,
        expirationMode,
        expiresAt,
        readLimit,
        selectedAttachments,
        baseline,
        originalExpiration,
        paste,
        key
      } = recovered);
      initialized = true;
      initialLoadReady();
      return;
    }
    loading = Boolean(pasteId);
    if (!pasteId) {
      initialize();
      loading = false;
      return;
    }
    void getPasteSource(pasteId)
      .then(initialize)
      .catch((reason) => {
        error = reason instanceof Error ? reason.message : "Unable to load paste";
      })
      .finally(() => {
        loading = false;
        initialLoadReady();
      });
  });

  async function convert(
    sourceKind: "text" | "markdown",
    targetKind: "text" | "markdown"
  ): Promise<Conversion> {
    return convertPaste({
      source:
        sourceKind === "markdown"
          ? { format: "markdown", content: markdown }
          : { format: "text", content, language },
      target_format: targetKind
    });
  }

  async function changeKind(event: Event): Promise<void> {
    const selector = event.currentTarget as HTMLSelectElement;
    const source = contentKind;
    const target = selector.value as ContentKind;
    selector.value = source;
    if (source === target || submitting || switching) return;
    const original = source === "markdown" ? markdown : content;
    conversionState = { phase: "converting", source, target, original };
    function ensureCurrent(): void {
      if (original !== (source === "markdown" ? markdown : content)) {
        throw new Error("Content changed during conversion. Try again.");
      }
    }
    try {
      if (
        (source === "text" && target === "markdown" && !content) ||
        (source === "markdown" && target === "text" && !markdown)
      ) {
        if (target === "markdown") markdown = "";
        else content = "";
        contentKind = target;
        return;
      }
      if (source === "markdown") {
        const converted = await convert("markdown", "text");
        ensureCurrent();
        const convertedText = converted.body.content;
        conversionState = { phase: "confirming", source, target, original, preview: convertedText };
        if (original && !(await conversionDialog.ask(target, convertedText))) return;
        ensureCurrent();
        content = convertedText;
      } else if (target === "markdown") {
        const converted = await convert("text", "markdown");
        ensureCurrent();
        const convertedMarkdown = converted.body.content;
        conversionState = {
          phase: "confirming",
          source,
          target,
          original,
          preview: convertedMarkdown
        };
        if (content && !(await conversionDialog.ask(target, convertedMarkdown))) return;
        ensureCurrent();
        markdown = convertedMarkdown;
      }
      contentKind = target;
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Conversion failed", "error");
    } finally {
      conversionState = { phase: "idle" };
    }
  }

  async function showVisualEditor(): Promise<void> {
    if (richMode === "visual" || submitting || switching) return;
    const original = markdown;
    conversionState = { phase: "validating-visual", original };
    try {
      await convert("markdown", "markdown");
      if (markdown !== original) throw new Error("Markdown changed during validation. Try again.");
      if (original !== visualSource) visualRevision += 1;
      richMode = "visual";
    } catch (reason) {
      showNotice(
        reason instanceof Error ? reason.message : "Markdown cannot be opened visually",
        "error"
      );
    } finally {
      conversionState = { phase: "idle" };
    }
  }

  async function submit(): Promise<void> {
    if (submitting || switching) return;
    const canonicalLanguage =
      contentKind === "text"
        ? (normalizeLanguage(language) ?? (language === paste?.language ? language : undefined))
        : "plaintext";
    if (!canonicalLanguage) {
      showNotice("Choose a supported language.", "error");
      return;
    }
    const submittedContent = contentKind === "markdown" ? markdown : content;
    if (
      new TextEncoder().encode(submittedContent).length > $appState.config.max_content_size_bytes
    ) {
      showNotice(
        `Content exceeds the ${Math.floor($appState.config.max_content_size_bytes / 1024)} KiB server limit.`,
        "error"
      );
      return;
    }
    const selected = selectedAttachments;
    if (
      selected.length + (paste?.attachments.length ?? 0) >
      $appState.config.max_attachments_per_paste
    ) {
      showNotice(
        `A paste can have at most ${$appState.config.max_attachments_per_paste} attachments.`,
        "error"
      );
      return;
    }
    if (
      selected.reduce((size, file) => size + file.size, 0) >
      $appState.config.max_attachment_size_bytes
    ) {
      showNotice("Selected attachments exceed the server upload limit.", "error");
      return;
    }
    const uploadOnly = paste && selected.length > 0 && baseline === snapshot("");
    saveState = transitionSave(saveState, { type: "start" });
    try {
      const created =
        uploadOnly && paste
          ? paste
          : await submitContent(
              {
                title,
                content: submittedContent,
                format: contentKind,
                language: canonicalLanguage,
                visibility,
                expiresAt,
                readLimit,
                folderId,
                canOrganize
              },
              selected,
              paste,
              originalExpiration,
              key
            );
      if (!mounted) return;
      saveState = transitionSave(saveState, {
        type: "content-saved",
        paste: created,
        uploadAttachments: Boolean(pasteId && selected.length)
      });
      if (pasteId && selected.length) {
        try {
          paste = created;
          originalExpiration = expiresAt;
          baseline = snapshot("");
          await withEditRevision(created, (etag) => uploadAttachments(created.id, selected, etag));
          if (!mounted) return;
          saveState = transitionSave(saveState, { type: "attachments-saved" });
        } catch (reason) {
          const message = reason instanceof Error ? reason.message : "upload failed";
          saveState = transitionSave(saveState, { type: "attachments-failed", message });

          showNotice(
            `Paste changes were saved, but attachments were not uploaded: ${message}`,
            "error"
          );
          return;
        }
      }
      initialized = false;
      dirtyGuard.disarm();
      if (!pasteId || !selected.length) stagePasteHandoff(created);
      await navigate(`/pastes/${created.id}`, { discardConfirmed: true });
    } catch (reason) {
      const message = reason instanceof Error ? reason.message : "Unable to save paste";
      saveState = transitionSave(saveState, { type: "failed", message });
      showNotice(message, "error");
    }
  }

  async function deletePaste(): Promise<void> {
    if (submitting || switching) return;
    if (
      !pasteId ||
      !(await confirmAction({
        title: "Delete paste?",
        message: "This paste and its attachments will be permanently deleted.",
        confirmLabel: "Delete paste",
        dangerous: true
      }))
    )
      return;
    try {
      await deletePasteRequest(pasteId, paste?._etag ?? "*");
      initialized = false;
      dirtyGuard.disarm();
      await navigate("/pastes", { discardConfirmed: true });
    } catch (reason) {
      showNotice(reason instanceof Error ? reason.message : "Unable to delete paste", "error");
    }
  }
</script>

<ConversionDialog bind:this={conversionDialog} />
{#if loading}
  <p class="muted">Loading paste…</p>
{:else if error}
  <section class="empty">
    <h1>Unable to edit this paste</h1>
    <p>{error}</p>
    <Link class="button" href="/pastes">Return to pastes</Link>
  </section>
{:else}
  <section class="editor page-layout">
    <div class="page-heading">
      <div>
        <h1>{paste ? pasteDisplayTitle(paste) : "New paste"}</h1>
      </div>
    </div>
    <form
      inert={submitting}
      aria-busy={submitting}
      onsubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      <label class="field title-field"
        ><span>Title</span><input
          bind:value={title}
          maxlength={$appState.config.max_title_characters}
          placeholder="Optional title"
        /></label
      >
      <div class="field content-field">
        <span>Content</span>
        <div
          class:content-editor-rich={contentKind === "markdown"}
          class:content-editor-text={contentKind === "text"}
          class="content-editor"
          style={`height:${editorHeight}px`}
          use:trackEditorResize
        >
          {#if contentKind === "markdown"}
            <div
              class="rich-text-mode segmented-control segmented-control--compact"
              role="group"
              aria-label="Rich-text editing mode"
            >
              <button
                type="button"
                class:active={richMode === "visual"}
                aria-pressed={richMode === "visual"}
                disabled={switching || submitting}
                onclick={() => {
                  void showVisualEditor();
                }}>Visual</button
              >
              <button
                type="button"
                class:active={richMode === "markdown"}
                aria-pressed={richMode === "markdown"}
                disabled={switching || submitting}
                onclick={() => {
                  if (richMode === "markdown") return;
                  visualSource = markdown;
                  richMode = "markdown";
                }}>Markdown</button
              >
            </div>
            <div hidden={richMode !== "visual"} class="rich-editor-pane visual">
              {#key visualRevision}
                {#await import("../rich-text/Editor.svelte") then module}
                  {@const RichTextEditor = module.default}
                  <RichTextEditor bind:markdown />
                {/await}
              {/key}
            </div>
            {#if richMode === "markdown"}
              <div class="rich-editor-pane">
                <CodeEditor
                  bind:value={markdown}
                  bind:language={markdownLanguage}
                  maxLength={$appState.config.max_content_size_bytes}
                />
              </div>
            {/if}
          {:else}
            <CodeEditor
              bind:value={content}
              bind:language
              maxLength={$appState.config.max_content_size_bytes}
            />
          {/if}
        </div>
      </div>
      <div class:without-folder={!canOrganize} class="form-grid">
        <label class="field type-field"
          ><span>Type</span><select
            value={contentKind}
            disabled={switching || submitting}
            onchange={changeKind}
          >
            {#each $appState.config.formats as format}<option value={format}
                >{format === "markdown" ? "Rich text" : "Text"}</option
              >{/each}
          </select></label
        >
        <LanguagePicker bind:value={language} disabled={contentKind !== "text"} />
        {#if canOrganize}
          <label class="field folder-field"
            ><span>Folder</span><select bind:value={folderId}>
              <option value="">Uncategorized</option>
              {#each folders as folder}<option value={String(folder.id)}>{folder.name}</option
                >{/each}
            </select></label
          >
        {/if}
        <label class="field visibility-field"
          ><span>Visibility</span><select bind:value={visibility}>
            {#each $appState.config.visibility_modes as mode}<option value={mode}>{mode}</option
              >{/each}
          </select></label
        >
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
            <input
              type="datetime-local"
              bind:value={expiresAt}
              required
              oninput={customizeExpiration}
            />
          {/if}
        </label>
        <label class="field read-limit-field"
          ><span>View limit</span><input
            type="number"
            min="1"
            bind:value={readLimit}
            placeholder="Unlimited"
          /></label
        >
      </div>
      {#if paste?.attachments.length}
        <div class="existing-attachments">
          <span>Current attachments</span>
          <AttachmentList
            pasteId={paste.id}
            attachments={paste.attachments}
            canDelete
            editing
            etag={paste._etag}
            ondelete={(attachment, etag) => {
              if (paste)
                paste = {
                  ...paste,
                  _etag: etag ?? paste._etag,
                  attachments: paste.attachments.filter((item) => item.id !== attachment.id)
                };
            }}
          />
          <small
            >Deleting an existing attachment takes effect immediately, even if you cancel editing.</small
          >
        </div>
      {/if}
      {#if $appState.config.attachments_enabled}
        <AttachmentPicker
          bind:files={selectedAttachments}
          existingCount={paste?.attachments.length ?? 0}
          maxFiles={$appState.config.max_attachments_per_paste}
          maxBytes={$appState.config.max_attachment_size_bytes}
        />
      {/if}
      <div class="actions">
        <button class="button primary" type="submit" disabled={submitting || switching}
          >{submitting ? "Saving…" : paste ? "Save changes" : "Create paste"}</button
        >
        <Link class="button" href={paste ? `/pastes/${paste.id}` : "/pastes"}>Cancel</Link>
        {#if paste}<button
            class="button danger"
            type="button"
            disabled={submitting || switching}
            onclick={deletePaste}>Delete</button
          >{/if}
      </div>
    </form>
  </section>
{/if}
