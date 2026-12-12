export type SaveState =
  | "idle"
  | "saving-content"
  | "uploading-attachments"
  | "attachments-failed"
  | "complete"
  | "failed";
type SaveEvent =
  | "start"
  | "content-saved"
  | "upload-required"
  | "attachments-saved"
  | "attachments-failed"
  | "failed";

// The form owns the committed paste and its revision. The workflow only
// decides which transitions are legal, including the partial-save retry.
export function isSaving(state: SaveState) {
  return state === "saving-content" || state === "uploading-attachments" || state === "complete";
}
export function transitionSave(state: SaveState, event: SaveEvent): SaveState {
  switch (event) {
    case "start":
      if (!isSaving(state)) return "saving-content";
      break;
    case "content-saved":
      if (state === "saving-content") return "complete";
      break;
    case "upload-required":
      if (state === "saving-content") return "uploading-attachments";
      break;
    case "attachments-saved":
      if (state === "uploading-attachments") return "complete";
      break;
    case "attachments-failed":
      if (state === "uploading-attachments") return "attachments-failed";
      break;
    case "failed":
      if (isSaving(state)) return "failed";
      break;
  }
  throw new Error(`Invalid save transition: ${state} → ${event}`);
}

export type ConversionState = "idle" | "converting" | "confirming" | "validating-visual";
