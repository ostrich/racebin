import { listAdminPastes, listPastes } from "../api";
import type { Page, Paste } from "../types";
import { cachedQuery, loadQuery } from "./queryCache";

export function filterDate(value: string | null) {
  if (!value) return null;
  // The UI uses epoch seconds; existing links can also carry API timestamps.
  const date = /^-?\d+$/.test(value)
    ? new Date(Number(value) * 1000)
    : /^\d{4}-\d\d-\d\dT.*(?:Z|[+-]\d\d:\d\d)$/i.test(value)
      ? new Date(value)
      : null;
  if (!date) return null;
  return date.getUTCFullYear() >= 1 && date.getUTCFullYear() <= 9999 ? date : null;
}

export function pasteQuery(
  query: URLSearchParams,
  mode: "mine" | "public" | "admin",
  pageSize = 50
) {
  const params = new URLSearchParams(query);
  if (params.has("search")) {
    params.set("q", params.get("search")!);
    params.delete("search");
  }
  for (const key of ["created_after", "created_before"]) {
    if (!params.has(key)) continue;
    const date = filterDate(params.get(key));
    if (!date)
      return {
        invalid: true,
        cached: undefined,
        load: () =>
          Promise.reject<Page<Paste>>(new Error("Invalid date filter. Clear or correct the date."))
      };
    // Keep RFC 3339 input intact for strict calendar validation on the server.
    if (!params.get(key)!.includes(":")) params.set(key, date.toISOString());
  }
  params.set("page_size", String(pageSize));
  if (mode === "mine") params.set("owner", "me");
  if (mode === "public") params.set("visibility", "public");
  const key = mode + ":" + params;
  const request = mode === "admin" ? listAdminPastes : listPastes;
  return {
    invalid: false,
    cached: cachedQuery<Page<Paste>>(key),
    load: () => loadQuery(key, () => request(params))
  };
}
