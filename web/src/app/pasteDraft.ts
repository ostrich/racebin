import type { Paste } from "../types";
import type { ExpirationMode } from "./pasteExpiration";
import type { creationAttempt } from "./pasteSubmission";

type Draft = {
  title: string;
  content: string;
  markdown: string;
  contentKind: Paste["format"];
  richMode: "visual" | "markdown";
  folderId: string;
  language: string;
  visibility: string;
  expirationMode: ExpirationMode;
  expiresAt: string;
  readLimit: string | number | undefined;
  selectedAttachments: File[];
  baseline: string;
  originalExpiration: string;
  paste: Paste | null;
  key: ReturnType<typeof creationAttempt>;
};

// One in-memory handoff. Don't persist private drafts or restore them to a different account.
let capture: (() => Draft | null) | undefined;
let pending: { owner: number; path: string; draft: Draft } | undefined;
export function registerDraft(provider: () => Draft | null) {
  capture = provider;
  return () => {
    if (capture === provider) capture = undefined;
  };
}
export function preserveDraft(owner: number) {
  const draft = capture?.();
  pending = draft ? { owner, path: location.pathname + location.search, draft } : undefined;
  return Boolean(pending);
}
export function recoveryPath(owner?: number) {
  if (pending?.owner !== owner) pending = undefined;
  return pending?.path;
}
export function takeDraft(owner?: number) {
  const saved = pending;
  pending = undefined;
  return saved && saved.owner === owner && saved.path === location.pathname + location.search
    ? saved.draft
    : null;
}
