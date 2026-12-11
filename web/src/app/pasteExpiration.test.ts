import { expect, it } from "vitest";
import { initialExpiration, createExpiration } from "./pasteExpiration";
it("never inherits a default on edits and explicitly disables it on creation", () => {
  expect(initialExpiration({ expires_at: null }, 3600)).toBe("");
  expect(initialExpiration(undefined, 3600)).not.toBe("");
  expect(createExpiration("")).toEqual({ expires_in: 0 });
});
