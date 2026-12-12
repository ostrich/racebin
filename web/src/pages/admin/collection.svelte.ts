import { createPageLoader } from "../../app/pageLoader";
import { navigate } from "../../navigation";
import type { Page } from "../../types";

// Keep the current result on screen during navigation, including a refresh
// after a mutation. A filter or deletion may have removed the last page.
export function adminCollection<T>(
  query: () => URLSearchParams,
  request: (params: URLSearchParams) => Promise<Page<T>>
) {
  const loader = createPageLoader();
  let page = $state.raw<Page<T> | null>(null),
    error = $state(""),
    loading = $state(true),
    revision = $state(0);
  $effect(() => {
    void revision;
    const params = new URLSearchParams(query());
    const path = location.pathname;
    params.set("page_size", "25");
    loading = true;
    return loader.load(() => request(params), {
      success: (result) => {
        if (!result.items.length && result.page > Math.max(1, result.total_pages)) {
          const next = new URLSearchParams(query());
          next.set("page", String(Math.max(1, result.total_pages)));
          void navigate(path + "?" + next, { replace: true });
          return;
        }
        page = result;
        error = "";
      },
      failure: (e) => (error = e instanceof Error ? e.message : "Unable to load results"),
      settled: () => (loading = false)
    });
  });
  return {
    get page() {
      return page;
    },
    get loading() {
      return loading && !page;
    },
    get error() {
      return error;
    },
    refresh() {
      revision++;
    }
  };
}
