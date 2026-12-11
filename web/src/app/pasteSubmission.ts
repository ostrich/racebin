import {
  ApiError,
  getPasteSource,
  updatePaste,
  createPaste,
  createPasteWithAttachments,
  type UpdatePasteInput
} from "../api";
import type { Paste } from "../types";
import { createExpiration } from "./pasteExpiration";

export type PasteFields = {
  title: string;
  content: string;
  format: Paste["format"];
  language: string;
  visibility: string;
  expiresAt: string;
  readLimit: string | number | undefined;
  folderId: string;
  canOrganize: boolean;
};

export function creationAttempt() {
  let previous: { payload: string; files: File[]; key: string } | undefined;
  return (request: object, files: File[]) => {
    const payload = JSON.stringify(request);
    if (
      !previous ||
      previous.payload !== payload ||
      files.length !== previous.files.length ||
      files.some((file, i) => file !== previous?.files[i])
    ) {
      previous = { payload, files: [...files], key: crypto.randomUUID() };
    }
    return previous.key;
  };
}

function editable(paste: Paste) {
  return JSON.stringify([
    paste.id,
    paste.owner_id,
    paste.title,
    paste.content,
    paste.format,
    paste.language,
    paste.visibility,
    paste.expires_at,
    paste.read_limit,
    paste.folder_id,
    paste.modified_at,
    paste.attachments.map((a) => a.id)
  ]);
}

// Preserve strong representation ETags. Rebase once only across a view-only change.
export async function withEditRevision<T>(
  source: Paste,
  mutate: (etag: string) => Promise<T>
): Promise<T> {
  try {
    return await mutate(source._etag ?? "*");
  } catch (error) {
    if (!(error instanceof ApiError) || error.status !== 412 || !source._etag) throw error;
    const latest = await getPasteSource(source.id);
    if (
      !latest._etag ||
      latest.read_count <= source.read_count ||
      editable(source) !== editable(latest)
    )
      throw error;
    return mutate(latest._etag);
  }
}

export async function submitContent(
  fields: PasteFields,
  files: File[],
  source: Paste | null,
  originalExpiration: string,
  key: ReturnType<typeof creationAttempt>
) {
  const {
    title,
    content,
    format,
    language,
    visibility,
    expiresAt,
    readLimit,
    folderId,
    canOrganize
  } = fields;
  const body = format === "text" ? { format, content, language } : { format, content };
  if (source) {
    const patch: UpdatePasteInput = {
      title,
      body,
      visibility,
      ...(expiresAt === originalExpiration
        ? {}
        : { expires_at: expiresAt ? new Date(expiresAt).toISOString() : null }),
      read_limit: readLimit ? Number(readLimit) : null,
      ...(canOrganize ? { folder_id: folderId ? Number(folderId) : null } : {})
    };
    return withEditRevision(source, (etag) => updatePaste(source.id, patch, etag));
  }
  const metadata = {
    title,
    visibility,
    ...createExpiration(expiresAt),
    ...(readLimit ? { read_limit: Number(readLimit) } : {}),
    ...(canOrganize && folderId ? { folder_id: Number(folderId) } : {})
  };
  if (files.length) {
    const request = { ...metadata, ...body };
    return createPasteWithAttachments(request, files, key(request, files));
  }
  const request = { ...metadata, body };
  return createPaste(request, key(request, files));
}
