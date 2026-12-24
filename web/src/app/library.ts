import type { FolderOverview } from "../types";

export function libraryLocation(
  library: "pastes" | "uploads",
  query: URLSearchParams,
  folders?: FolderOverview | null
) {
  const id = Number(query.get("folder_id")) || null;
  const unfiled = query.get("unfiled") === "true";
  const label = unfiled
    ? "Uncategorized"
    : id
      ? (folders?.items.find((folder) => folder.id === id)?.name ?? "Folder")
      : "My " + library;
  return { id, unfiled, label };
}
