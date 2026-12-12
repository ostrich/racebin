import { navigate } from "../navigation";

// Called by the current loader only. Replace an obsolete page rather than
// leaving an empty history entry that sends Back straight here again.
export function correctPage(result: { page: number; total_pages: number }, query: URLSearchParams) {
  const last = Math.max(1, result.total_pages);
  if (result.page <= last) return false;
  const next = new URLSearchParams(query);
  if (last === 1) next.delete("page");
  else next.set("page", String(last));
  void navigate(location.pathname + (next.size ? "?" + next : ""), { replace: true });
  return true;
}
