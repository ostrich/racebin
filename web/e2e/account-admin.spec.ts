import { expect, test } from "@playwright/test";
import { mockApi } from "./support/mockApi";

test("account and admin ownership data render as structured controls", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: (value: string) => Object.assign(window, { __copiedText: value }) }
    });
  });
  await mockApi(page, true);
  await page.goto("/account");
  await expect(page.getByText("Automation")).toBeVisible();
  await expect(page.getByText(/paste:read, paste:write/)).toBeVisible();
  await expect(page.getByLabel("user:manage")).toBeVisible();
  await page.getByRole("link", { name: "Admin", exact: true }).click();
  await expect(page).toHaveURL(/\/admin\/users$/);
  await expect(page.getByRole("heading", { name: "Users", exact: true })).toBeVisible();
  await page.getByRole("link", { name: "Invitations", exact: true }).click();
  await expect(page.getByText("For a new teammate")).toBeVisible();
  const origin = new URL(page.url()).origin;
  await page.getByRole("button", { name: "Copy invitation link" }).click();
  expect(
    await page.evaluate(() => (window as Window & { __copiedText: string }).__copiedText)
  ).toBe(`${origin}/invitations/active-token`);
  await page.getByRole("button", { name: "Create invitation" }).click();
  const invitationDialog = page.getByRole("dialog");
  await invitationDialog.getByLabel("Private note Optional").fill("For an invited user");
  await invitationDialog.getByRole("button", { name: "Create invitation" }).click();
  await expect(page.getByRole("heading", { name: "Invitation created" })).toBeVisible();
  await page.getByRole("button", { name: "Copy link" }).click();
  await expect
    .poll(() => page.evaluate(() => (window as Window & { __copiedText: string }).__copiedText))
    .toBe(`${origin}/invitations/new-token`);
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("button", { name: "Edit private note" }).click();
  await page.getByLabel("Private note Optional").fill("Updated invitation note");
  const noteUpdate = page.waitForRequest(
    (request) =>
      request.method() === "PATCH" && request.url().endsWith("/api/v1/admin/invitations/4")
  );
  await page.getByRole("button", { name: "Save note" }).click();
  expect((await noteUpdate).postDataJSON()).toEqual({ comment: "Updated invitation note" });
  await page.getByRole("link", { name: "History" }).click();
  await expect(page.getByText(/Redeemed by reader/)).toBeVisible();
  await page.getByRole("button", { name: "Filters" }).click();
  await page.getByLabel("Status").selectOption("redeemed");
  await page.getByRole("button", { name: "Apply filters" }).click();
  const invitationRows = page.locator(".invitation-row");
  await expect(invitationRows).toHaveCount(2);
  const rowGeometry = await invitationRows.evaluateAll((rows) =>
    rows.map((row) => {
      const lifecycle = row.querySelector(".invitation-lifecycle")!.getBoundingClientRect();
      const actions = row.querySelector(".row-actions")!.getBoundingClientRect();
      return { lifecycleLeft: lifecycle.left, actionsRight: actions.right };
    })
  );
  expect(rowGeometry[0].lifecycleLeft).toBe(rowGeometry[1].lifecycleLeft);
  expect(rowGeometry[0].actionsRight).toBe(rowGeometry[1].actionsRight);
  await page.getByRole("link", { name: "API keys", exact: true }).click();
  await expect(
    page.locator(".data-row").filter({ hasText: "test-admin" }).getByText("abcd")
  ).toBeVisible();
  await expect(page.getByText("paste:write", { exact: true })).toBeVisible();
  await page.getByRole("link", { name: "Settings", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Site settings" })).toBeVisible();
  await expect(page.getByLabel("Site name")).toHaveValue("Racebin");
  await expect(page.getByLabel("Language")).toHaveText(/Auto detect/);
  await page.getByRole("link", { name: "Audit log", exact: true }).click();
  await expect(page.getByText("Changed site settings")).toBeVisible();
  await page.goto("/admin/users/2");
  await page.getByLabel("Role").selectOption("admin");
  await page.getByRole("button", { name: "Save role" }).click();
  const passwordDialog = page.getByRole("dialog", { name: "Confirm your password" });
  await passwordDialog.getByLabel("Password", { exact: true }).fill("correct password");
  await passwordDialog.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText("Role updated.")).toBeVisible();
});

test("administrative lists keep server-side filters and pagination in the URL", async ({
  page
}) => {
  await mockApi(page, true);
  const requests: URL[] = [];
  await page.route("**/api/v1/admin/users?*", async (route) => {
    const url = new URL(route.request().url());
    requests.push(url);
    const pageNumber = Number(url.searchParams.get("page") ?? 1);
    await route.fulfill({
      contentType: "application/json",
      body: JSON.stringify({
        items: [
          {
            id: pageNumber,
            username: `user-${pageNumber}`,
            role: "user",
            enabled: true,
            password_change_required: false,
            created_at: "2023-11-14T22:13:20Z",
            last_login_at: null,
            paste_count: 0,
            storage_bytes: 0,
            active_session_count: 0,
            api_key_count: 0,
            active_api_key_count: 0
          }
        ],
        pagination: { page: pageNumber, page_size: 25, total_items: 26, total_pages: 2 }
      })
    });
  });

  await page.goto("/admin/users?search=user");
  await expect(page.getByText("Page 1 of 2")).toBeVisible();
  expect(requests.at(-1)?.searchParams.get("search")).toBe("user");
  expect(requests.at(-1)?.searchParams.get("page_size")).toBe("25");
  await page.getByRole("link", { name: "Next" }).click();
  await expect(page).toHaveURL(/search=user.*page=2|page=2.*search=user/);
  await expect(page.getByText("user-2")).toBeVisible();
  await page.getByRole("button", { name: "Filters" }).click();
  await page.getByLabel("Status").selectOption("disabled");
  await page.getByRole("button", { name: "Apply filters" }).click();
  await expect(page).toHaveURL(/status=disabled/);
  expect(new URL(page.url()).searchParams.has("page")).toBe(false);
});

test("site settings protect unsaved edits", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/admin/settings");
  await page.getByLabel("Site name").fill("Changed locally");
  await page.getByRole("link", { name: "Audit log" }).click();
  await expect(page.getByRole("heading", { name: "Discard unsaved changes?" })).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page).toHaveURL(/\/admin\/settings$/);
  await expect(page.getByLabel("Site name")).toHaveValue("Changed locally");
});

test("a completed settings save is not reported as failed when refresh fails", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/admin/settings");
  await expect(page.getByLabel("Site name")).toHaveValue("Racebin");
  await page.route("**/api/v1/capabilities", (route) =>
    route.fulfill({
      status: 503,
      contentType: "application/problem+json",
      body: JSON.stringify({
        type: "urn:racebin:problem:unavailable",
        title: "Unavailable",
        status: 503,
        detail: "Capability refresh unavailable"
      })
    })
  );

  await page.getByLabel("Site name").fill("Saved name");
  await page.getByRole("button", { name: "Save settings" }).click();

  await expect(page.getByRole("status")).toContainText("Settings saved, but");
  await expect(page.getByRole("status")).not.toContainText("Unable to save settings");
});

test("new API keys use a recoverable one-time secret dialog", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/account");
  await page.locator(".key-form").getByLabel("Name").fill("Desktop client");
  await page.getByLabel("paste:read").check();
  await page.getByRole("button", { name: "Create key" }).click();

  const dialog = page.getByRole("dialog", { name: "API key created" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByLabel("API key")).toHaveValue("rbk_test_secret");
  await expect(dialog.getByText("It will not be shown again.")).toBeVisible();
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { value: undefined }));
  await dialog.getByRole("button", { name: "Copy" }).click();
  await expect(dialog.getByRole("status")).toContainText("manually");
  await expect(dialog.getByLabel("API key")).toHaveValue("rbk_test_secret");
  await page.keyboard.press("Escape");
  await expect(page.locator('[aria-labelledby="secret-dialog-title"] input')).toHaveValue("");
});
test("bulk hosting only targets ordinary accounts and requires confirmation", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/admin");
  await expect(page).toHaveURL(/\/admin\/users$/);
  await expect(page.getByLabel("Select user 1")).toBeDisabled();
  await page.getByLabel("Select all on page").check();
  await expect(page.getByLabel("Select user 2")).toBeChecked();
  await page.getByLabel("Bulk action").selectOption({ label: "Enable file hosting" });
  await page.getByRole("button", { name: "Apply", exact: true }).click();
  const req = page.waitForRequest(
    (r) => r.url().endsWith("/admin/users") && r.method() === "PATCH"
  );
  await page.getByRole("dialog").getByRole("button", { name: "Enable file hosting" }).click();
  expect((await req).postDataJSON()).toEqual({ user_ids: [2], action: "enable_files" });
});
test("user hosting edits are guarded and mobile navigation follows the current section", async ({
  page
}) => {
  await mockApi(page, true);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/admin/users/2");
  await page.getByLabel("File hosting", { exact: true }).check();
  const menu = page.getByLabel("Administration section");
  await menu.selectOption("pastes");
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(menu).toHaveValue("users");
  await menu.selectOption("uploads");
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Discard changes", exact: true })
    .click();
  await expect(page).toHaveURL(/\/admin\/uploads$/);
});
for (const role of ["admin", "user"] as const) {
  test(role + " navigation cannot reveal owner-only actions", async ({ page }) => {
    await mockApi(page, true);
    await page.route("**/api/v1/session", (route) =>
      route.fulfill({
        json: {
          authenticated: true,
          user: { role, id: 3, username: "example", password_change_required: false },
          csrf_token: "test",
          permissions: []
        }
      })
    );
    await page.goto("/admin/settings");
    if (role === "user") {
      await expect(page).toHaveURL(/\/$/);
      await expect(page.getByRole("complementary", { name: "Administration" })).toHaveCount(0);
      return;
    }
    await expect(page).toHaveURL(/\/admin\/users$/);
    await expect(page.getByRole("link", { name: "Audit log" })).toHaveCount(0);
    await page.locator(".directory-name").first().click();
    await expect(page.getByText("Only the owner can manage administrator accounts.")).toBeVisible();
    await expect(page.getByLabel("Image hosting")).toBeDisabled();
    await expect(page.getByRole("heading", { name: "Active sessions" })).toHaveCount(0);
  });
}
test("owner picker filters keys by exact numeric owner and keeps the scope", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/admin/api-keys");
  await page.getByRole("button", { name: "Filters" }).click();
  await page.getByRole("searchbox", { name: "Owner" }).fill("example");
  await page.getByRole("button", { name: "example-user" }).click();
  await page.getByRole("combobox", { name: "Privilege" }).selectOption("paste:read");
  await page.getByRole("button", { name: "Apply filters" }).click();
  await expect(page).toHaveURL(/owner_id=2.*scope=paste%3Aread/);
  await page.getByRole("link", { name: /Owner: / }).click();
  await expect(page).toHaveURL(/api-keys\?scope=paste%3Aread$/);
});

test("owner follows a user's history, inspects changes and filters events", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/admin/users/2");
  await page.getByRole("link", { name: "View audit history" }).click();
  await expect(page).toHaveURL(/audit\?involving=example-user/);
  const event = page.getByRole("article").filter({ hasText: "changed hosting permissions" });
  await expect(event.getByRole("link", { name: "example-user" })).toHaveAttribute(
    "href",
    "/admin/users/2"
  );
  await expect(event.getByRole("link", { name: "test-admin" })).toHaveAttribute(
    "href",
    "/admin/users/1"
  );
  await expect(event).toContainText("Storage quota: 1 GiB → 5 GiB");
  await event.getByText("Details").click();
  await expect(event).toContainText("192.0.2.1");
  await page.getByRole("button", { name: /Filters/ }).click();
  await page.getByLabel("Outcome").selectOption("failure");
  const request = page.waitForRequest(
    (r) => r.url().includes("audit-events") && r.url().includes("outcome=failure")
  );
  await page.getByRole("button", { name: "Apply filters" }).click();
  expect(new URL((await request).url()).searchParams.get("involving")).toBe("example-user");
});
