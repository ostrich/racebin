import { expect, test } from "@playwright/test";
import { mockApi } from "./support/mockApi";
import { deferred } from "./support/deferred";

test("a failed create freezes edits in flight and retries the same logical request", async ({
  page
}) => {
  await mockApi(page, true);
  const keys: string[] = [];
  const pending = deferred();
  await page.route("**/api/v1/pastes", async (route) => {
    keys.push(route.request().headers()["idempotency-key"]);
    if (keys.length > 1) return route.fallback();
    await pending.promise;
    return route.abort();
  });
  await page.goto("/pastes/new");
  await page.getByRole("textbox", { name: "Paste content" }).fill("retry me");
  const save = page.getByRole("button", { name: "Create paste" });
  await save.click();
  await expect(page.locator("form[inert]")).toHaveCount(1);
  pending.release();
  await save.click();
  await expect(page).toHaveURL(/\/pastes\/sample-paste$/);
  expect(keys[0]).toBeTruthy();
  expect(keys).toEqual([keys[0], keys[0]]);
});

test("logging in as a different account discards the expired session's draft", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/pastes/new");
  const editor = page.getByRole("textbox", { name: "Paste content" });
  await editor.fill("private draft");
  await page.route(
    "**/api/v1/pastes",
    (route) =>
      route.fulfill({
        status: 401,
        contentType: "application/problem+json",
        json: { type: "urn:racebin:problem:invalid_session", detail: "Expired" }
      }),
    { times: 1 }
  );
  await page.getByRole("button", { name: "Create paste" }).click();
  await page.getByLabel("Username").fill("other");
  await page.getByLabel("Password").fill("password");
  await page.route("**/api/v1/session", (route) =>
    route.fulfill({
      json: {
        authenticated: true,
        user: { id: 99, username: "other", role: "user", password_change_required: false },
        csrf_token: "other",
        permissions: []
      }
    })
  );
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page).toHaveURL(/\/pastes$/);
  await page.getByRole("link", { name: /New/ }).first().click();
  await expect(editor).toHaveValue("");
});

test("re-authentication recovers a draft and its folder without saving it", async ({ page }) => {
  await mockApi(page, true);
  await page.route("**/api/v1/pastes", (route) =>
    route.fulfill({
      status: 401,
      contentType: "application/problem+json",
      json: { type: "urn:racebin:problem:invalid_session", detail: "Expired" }
    })
  );
  await page.goto("/pastes/new?folder_id=5");
  const editor = page.getByRole("textbox", { name: "Paste content" });
  await editor.fill("unsaved draft");
  await page.getByRole("button", { name: "Create paste" }).click();
  await page.getByLabel("Username").fill("test-admin");
  await page.getByLabel("Password").fill("password");
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(editor).toHaveValue("unsaved draft");
  await expect(page.getByRole("combobox", { name: "Folder" })).toHaveValue("5");
});
