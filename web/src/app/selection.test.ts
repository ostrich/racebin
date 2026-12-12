import { expect, it } from "vitest";
import { selectRange, countBatchFailures } from "./selection";
it("uses display order in either direction and skips ineligible and stale IDs", () => {
  const rows = [{ id: 5 }, { id: 1 }, { id: 7 }];
  const all = selectRange(rows, new Set([9]), 7, 5, true);
  expect([...all]).toEqual([5, 1, 7]);
  expect([...selectRange(rows, all, 5, 1, false)]).toEqual([7]);
  expect([...selectRange(rows, new Set(), 9, 1, true)]).toEqual([1]);
});
it("finishes subsequent batches after a failure", async () => {
  const seen: number[] = [];
  expect(
    await countBatchFailures([1, 2, 3, 4, 5], async (id) => {
      seen.push(id);
      if (id === 2) throw Error();
    })
  ).toBe(1);
  expect(seen).toHaveLength(5);
});
