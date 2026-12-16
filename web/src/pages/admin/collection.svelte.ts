import { correctPage } from "../../app/pagination";
import { createPageLoader } from "../../app/pageLoader";

import type { Page } from "../../types";

// Keep the current result on screen during navigation, including a refresh
// after a mutation. A filter or deletion may have removed the last page.
export function adminCollection<P extends Page<unknown>>(
  query: () => URLSearchParams,
  request: (params: URLSearchParams) => Promise<P>
) {
  const loader = createPageLoader();
  let page = $state.raw<P | null>(null),
    error = $state(""),
    loading = $state(true),
    revision = $state(0);
  $effect(() => {
    void revision;
    const params = new URLSearchParams(query());
    params.set("page_size", "25");
    loading = true;
    return loader.load(() => request(params), {
      success: (result) => {
        if (correctPage(result, query())) return;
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
