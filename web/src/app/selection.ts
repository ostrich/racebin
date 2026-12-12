// Pass only the eligible rows in display order; never infer eligibility from IDs.
export function selectRange<Id extends string | number>(
  rows: readonly { id: Id }[],
  selected: ReadonlySet<Id>,
  anchor: Id | undefined,
  id: Id,
  checked: boolean
) {
  const ids = rows.map((row) => row.id);
  const end = ids.indexOf(id);
  const next = new Set(ids.filter((key) => selected.has(key)));
  if (end < 0) return next;
  const index = anchor === undefined ? -1 : ids.indexOf(anchor);
  const start = index < 0 ? end : index;
  for (const key of ids.slice(Math.min(start, end), Math.max(start, end) + 1)) {
    if (checked) next.add(key);
    else next.delete(key);
  }
  return next;
}

export async function countBatchFailures<T>(items: T[], execute: (item: T) => Promise<unknown>) {
  let failed = 0;
  const concurrency = 4;
  for (let i = 0; i < items.length; i += concurrency) {
    const results = await Promise.allSettled(
      items.slice(i, i + concurrency).map((item) => execute(item))
    );
    failed += results.filter((r) => r.status === "rejected").length;
  }
  return failed;
}
