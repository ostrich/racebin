import { describe, expect, it, vi } from "vitest";
import { isSaving, transitionSave, type SaveState } from "./editorWorkflow";
import { withEditRevision, creationAttempt } from "./pasteSubmission";
import { ApiError, getPasteSource } from "../api";
import type { Paste } from "../types";

vi.mock("../api", async (original) => ({
  ...(await original<typeof import("../api")>()),
  getPasteSource: vi.fn()
}));

const paste: Paste = {
  id: "example",
  owner_id: 1,
  folder_id: null,
  title: "Example",
  content: "text",
  rendered_html: null,
  plain_text: "text",
  format: "text",
  language: "plaintext",
  visibility: "private",
  created_at: 1,
  modified_at: null,
  expires_at: null,
  last_read_at: null,
  read_count: 0,
  read_limit: null,
  attachment_count: 0,
  size_bytes: 4,
  attachments: []
};

describe("editor save workflow", () => {
  it("completes atomic creation without a separate upload phase", () => {
    const saving = transitionSave({ phase: "idle" }, { type: "start" });
    expect(isSaving(saving)).toBe(true);
    const complete = transitionSave(saving, {
      type: "content-saved",
      paste,
      uploadAttachments: false
    });
    expect(complete).toEqual({ phase: "complete", savedPaste: paste });
  });

  it("retains committed content through attachment failure and permits retry", () => {
    let state: SaveState = transitionSave({ phase: "idle" }, { type: "start" });
    state = transitionSave(state, { type: "content-saved", paste, uploadAttachments: true });
    state = transitionSave(state, { type: "attachments-failed", message: "offline" });
    expect(state).toEqual({ phase: "attachments-failed", savedPaste: paste, message: "offline" });
    expect(isSaving(state)).toBe(false);
    state = transitionSave(state, { type: "start" });
    state = transitionSave(state, { type: "content-saved", paste, uploadAttachments: true });
    state = transitionSave(state, { type: "attachments-saved" });
    expect(state.phase).toBe("complete");
  });

  it("rejects duplicate saves and upload completion before content is committed", () => {
    const saving = transitionSave({ phase: "idle" }, { type: "start" });
    expect(() => transitionSave(saving, { type: "start" })).toThrow();
    expect(() => transitionSave(saving, { type: "attachments-saved" })).toThrow();
    expect(transitionSave(saving, { type: "failed", message: "offline" }).phase).toBe("failed");
  });
});

describe("editor revisions", () => {
  it("retries once across a new view but never across someone else's edit", async () => {
    const source = { ...paste, _etag: '"old"' };
    const latest = { ...paste, read_count: 1, _etag: '"new"' };
    const conflict = new ApiError(412, "stale");
    const save = vi.fn().mockRejectedValueOnce(conflict).mockResolvedValueOnce("ok");
    vi.mocked(getPasteSource).mockResolvedValueOnce(latest);
    await expect(withEditRevision(source, save)).resolves.toBe("ok");
    expect(save.mock.calls).toEqual([[source._etag], [latest._etag]]);
    save.mockClear().mockRejectedValue(conflict);
    vi.mocked(getPasteSource).mockResolvedValueOnce({ ...latest, content: "another edit" });
    await expect(withEditRevision(source, save)).rejects.toBe(conflict);
    expect(save).toHaveBeenCalledTimes(1);
  });
  it("renews the key when the payload or file selection changes", () => {
    const key = creationAttempt();
    const file = new File(["a"], "test.txt");
    const first = key({}, [file]);
    expect(key({}, [file])).toBe(first);
    const next = key({ title: "new" }, [file]);
    expect(next).not.toBe(first);
    expect(key({ title: "new" }, [new File(["b"], "test.txt")])).not.toBe(next);
  });
});
