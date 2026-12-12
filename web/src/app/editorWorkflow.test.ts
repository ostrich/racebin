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
    const saving = transitionSave("idle", "start");
    expect(isSaving(saving)).toBe(true);
    const complete = transitionSave(saving, "content-saved");
    expect(complete).toBe("complete");
  });

  it("distinguishes attachment failure and permits retry", () => {
    let state: SaveState = transitionSave("idle", "start");
    state = transitionSave(state, "upload-required");
    state = transitionSave(state, "attachments-failed");
    expect(state).toBe("attachments-failed");
    expect(isSaving(state)).toBe(false);
    state = transitionSave(state, "start");
    state = transitionSave(state, "upload-required");
    state = transitionSave(state, "attachments-saved");
    expect(state).toBe("complete");
  });

  it("rejects duplicate saves and upload completion before content is committed", () => {
    const saving = transitionSave("idle", "start");
    expect(() => transitionSave(saving, "start")).toThrow();
    expect(() => transitionSave(saving, "attachments-saved")).toThrow();
    expect(transitionSave(saving, "failed")).toBe("failed");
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
