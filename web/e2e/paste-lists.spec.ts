import { expect, test } from "@playwright/test";
import { deferred } from "./support/deferred";
import { mockApi, paste } from "./support/mockApi";

test("back and forward navigation restore list scroll positions after loading", async ({
  page
}) => {
  const items = Array.from({ length: 50 }, (_, index) => ({
    ...paste,
    id: `sample-paste-${index}`,
    title: `Paste ${String(index + 1).padStart(2, "0")}`
  }));
  await mockApi(page, true, { items, delay: 150 });
  await page.goto("/pastes");
  const link = page.getByRole("link", { name: "Paste 30" });
  await link.scrollIntoViewIfNeeded();
  const listScroll = await page.evaluate(() => window.scrollY);
  expect(listScroll).toBeGreaterThan(0);
  await link.click();
  await expect(page).toHaveURL(/\/pastes\/sample-paste-29$/);
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
  await page.goBack();
  await expect(page).toHaveURL(/\/pastes$/);
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(listScroll);
  await page.goForward();
  await expect(page).toHaveURL(/\/pastes\/sample-paste-29$/);
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
});

test("returning from a paste renders the cached list while it revalidates", async ({ page }) => {
  let listRequests = 0;
  const revalidation = deferred();
  await mockApi(page, true, {
    pastePage: async () => {
      listRequests += 1;
      if (listRequests > 1) await revalidation.promise;
      return { items: [paste] };
    }
  });
  await page.goto("/pastes");
  await page.getByRole("link", { name: "JavaScript example" }).click();
  await expect(page).toHaveURL(/\/pastes\/sample-paste$/);
  await page.evaluate(() => {
    const now = Date.now;
    Date.now = () => now() + 31_000;
  });
  await page.getByRole("link", { name: "My pastes" }).click();
  await expect(page).toHaveURL(/\/pastes$/);
  await expect.poll(() => listRequests).toBe(2);
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  await expect(page.getByText("Loading pastes…")).toHaveCount(0);
  revalidation.release();
  await expect(page.locator(".paste-workspace")).toHaveAttribute("aria-busy", "false");
});

test("paste filters remain URL-addressable", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/pastes");
  await page.getByLabel("Search").fill("javascript");
  await page.getByRole("button", { name: "Search" }).click();
  await expect(page).toHaveURL(/search=javascript/);
  await expect(page.getByLabel("Search")).toHaveValue("javascript");
});

test("paste list controls separate search, filters, and sorting", async ({ page }) => {
  await mockApi(page, true);

  for (const path of ["/pastes", "/explore", "/admin/pastes"]) {
    await page.goto(path);
    await expect(page.getByLabel("Search")).toBeVisible();
    await expect(page.getByRole("button", { name: /^Filters/ })).toBeVisible();
    await expect(page.getByRole("button", { name: "Sort: Newest created" })).toBeVisible();
    await expect(page.getByLabel("Format")).toHaveCount(0);

    await page.getByRole("button", { name: /^Filters/ }).click();
    await expect(page.getByLabel("Format")).toBeVisible();
    if (path === "/explore") await expect(page.getByLabel("Visibility")).toHaveCount(0);
    else await expect(page.getByLabel("Visibility")).toBeVisible();
    if (path === "/admin/pastes")
      await expect(page.getByRole("searchbox", { name: "Owner" })).toBeVisible();
    else await expect(page.getByRole("searchbox", { name: "Owner" })).toHaveCount(0);
  }
});

test("admin paste results form one compact table boundary", async ({ page }) => {
  const items = Array.from({ length: 24 }, (_, index) => ({
    ...paste,
    id: `admin-paste-${index}`,
    title: `Admin paste ${index + 1}`
  }));
  await mockApi(page, true, { items });
  await page.goto("/admin/pastes");

  await expect(page.locator(".bulk-toolbar")).toContainText("24 pastes");
  await expect(page.locator(".section-content > .result-count")).toHaveCount(0);
  const boundaries = await page.locator(".section-content").evaluate((element) => {
    const toolbar = element.querySelector<HTMLElement>(".list-filter-bar")!;
    const table = element.querySelector<HTMLElement>(".bulk-toolbar")!;
    const head = element.querySelector<HTMLElement>(".admin-paste-head")!;
    return {
      toolbarBorder: getComputedStyle(toolbar).borderBottomWidth,
      tableGap: table.getBoundingClientRect().top - toolbar.getBoundingClientRect().bottom,
      headBorder: getComputedStyle(head).borderBottomWidth
    };
  });
  expect(boundaries.toolbarBorder).toBe("0px");
  expect(boundaries.headBorder).toBe("1px");
  expect(boundaries.tableGap).toBeGreaterThanOrEqual(12);
  expect(boundaries.tableGap).toBeLessThanOrEqual(20);
});

test("search, filters, and sort preserve unrelated list state", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/pastes?folder_id=5&sort=size&direction=desc&page=3");

  await page.getByLabel("Search").fill("example");
  await page.getByRole("button", { name: "Search" }).click();
  await expect(page).toHaveURL(/folder_id=5/);
  await expect(page).toHaveURL(/search=example/);
  await expect(page).toHaveURL(/sort=size/);
  await expect(page).not.toHaveURL(/page=3/);

  await page.getByRole("button", { name: /^Filters/ }).click();
  await page.getByLabel("Format").selectOption("text");
  await page.getByRole("button", { name: "Apply filters" }).click();
  await expect(page).toHaveURL(/format=text/);
  await expect(page).toHaveURL(/search=example/);
  await expect(page).toHaveURL(/sort=size/);
  await expect(page.getByRole("button", { name: /Filters 1/ })).toBeVisible();
  await expect(page.getByRole("link", { name: /Format: Text/ })).toBeVisible();

  await page.getByRole("button", { name: "Sort: Largest" }).click();
  await page.getByRole("menuitemradio", { name: "Oldest created" }).click();
  await expect(page).toHaveURL(/sort=created/);
  await expect(page).toHaveURL(/direction=asc/);
  await expect(page).toHaveURL(/format=text/);
  await expect(page).toHaveURL(/folder_id=5/);

  await page.getByRole("link", { name: "Clear filters" }).click();
  await expect(page).not.toHaveURL(/format/);
  await expect(page).toHaveURL(/search=example/);
  await expect(page).toHaveURL(/sort=created/);
  await expect(page).toHaveURL(/folder_id=5/);
});

test("sort menu supports keyboard selection and dismissal", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/pastes");
  const sort = page.getByRole("button", { name: "Sort: Newest created" });
  await sort.click();
  await expect(page.getByRole("menuitemradio", { name: "Newest created" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("menuitemradio", { name: "Oldest created" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(sort).toBeFocused();
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("paste lists expose modification chronology separately from creation chronology", async ({
  page
}) => {
  await mockApi(page, true, {
    items: [{ ...paste, modified_at: 1_700_086_400 }]
  });
  await page.goto("/pastes");

  await expect(page.locator(".paste-meta")).toContainText("Created Nov 14, 2023");
  await expect(page.locator(".paste-meta")).toContainText("Modified Nov 15, 2023");

  await page.getByRole("button", { name: "Sort: Newest created" }).click();
  await page.getByRole("menuitemradio", { name: "Recently modified", exact: true }).click();

  await expect(page).toHaveURL(/sort=modified/);
  await expect(page).toHaveURL(/direction=desc/);
  await expect(page.getByRole("button", { name: "Sort: Recently modified" })).toBeVisible();
});

test("paste checkboxes support range selection and indeterminate select-all", async ({ page }) => {
  const items = Array.from({ length: 6 }, (_, index) => ({
    ...paste,
    id: `range-paste-${index}`,
    title: `Range paste ${index + 1}`
  }));
  await mockApi(page, true, { items });
  await page.goto("/pastes");

  const first = page.getByRole("checkbox", { name: "Select Range paste 1" });
  const fourth = page.getByRole("checkbox", { name: "Select Range paste 4" });
  const selectAll = page.getByRole("checkbox", { name: "Select all on page" });
  await first.check();
  expect(await selectAll.evaluate((input) => (input as HTMLInputElement).indeterminate)).toBe(true);
  await fourth.click({ modifiers: ["Shift"] });
  for (let index = 1; index <= 4; index += 1) {
    await expect(page.getByRole("checkbox", { name: `Select Range paste ${index}` })).toBeChecked();
  }
  await expect(page.getByRole("button", { name: "Move 4" })).toBeEnabled();

  await fourth.click({ modifiers: ["Shift"] });
  for (let index = 1; index <= 4; index += 1) {
    await expect(
      page.getByRole("checkbox", { name: `Select Range paste ${index}` })
    ).not.toBeChecked();
  }
  expect(await selectAll.evaluate((input) => (input as HTMLInputElement).indeterminate)).toBe(
    false
  );

  await selectAll.check();
  await expect(selectAll).toBeChecked();
  await expect(page.getByRole("button", { name: "Move 6" })).toBeEnabled();
  await selectAll.uncheck();
  await expect(page.getByRole("button", { name: "Move", exact: true })).toBeDisabled();

  await fourth.click({ modifiers: ["Shift"] });
  await expect(page.getByRole("button", { name: "Move 1" })).toBeEnabled();
  await fourth.uncheck();
  await first.check();
  await fourth.click({ modifiers: ["Shift"] });
  const moveRequest = page.waitForRequest(
    (request) => request.url().endsWith("/api/v1/pastes") && request.method() === "PATCH"
  );
  await page.getByRole("button", { name: "Move 4" }).click();
  await page
    .getByRole("dialog", { name: "Move selected pastes" })
    .getByRole("button", { name: /Uncategorized/ })
    .click();
  expect((await moveRequest).postDataJSON()).toEqual({
    ids: ["range-paste-0", "range-paste-1", "range-paste-2", "range-paste-3"],
    folder_id: null
  });
});

test("bulk controls retain their geometry as selection changes", async ({ page }) => {
  const items = Array.from({ length: 12 }, (_, index) => ({
    ...paste,
    id: `geometry-paste-${index}`,
    title: `Geometry paste ${index + 1}`
  }));
  await mockApi(page, true, { items });
  await page.goto("/pastes");

  const geometry = () =>
    page.locator(".library-selection-bar").evaluate((element) => {
      const bounds = (selector: string) => {
        const rect = element.querySelector(selector)!.getBoundingClientRect();
        return {
          left: rect.left,
          right: rect.right,
          top: rect.top,
          bottom: rect.bottom,
          width: rect.width
        };
      };
      return {
        browse: bounds(
          ".library-folder-controls .folder-picker:first-child .folder-picker-trigger"
        ),
        view: bounds(".library-view-switch"),
        count: bounds(".result-count"),
        move: bounds(".library-folder-controls .folder-picker:last-child .folder-picker-trigger"),
        selectAll: bounds(".library-select-all")
      };
    });
  const empty = await geometry();
  await page.getByRole("checkbox", { name: "Select Geometry paste 1", exact: true }).check();
  const one = await geometry();
  await page.getByRole("checkbox", { name: "Select all on page" }).check();
  const all = await geometry();
  expect(one).toEqual(empty);
  expect(all).toEqual(empty);
  expect(empty.browse.top).toBe(empty.move.top);
  expect(empty.browse.bottom).toBe(empty.move.bottom);
  expect(empty.view.top).toBe(empty.move.top);
  expect(empty.view.bottom).toBe(empty.move.bottom);
  expect((empty.count.top + empty.count.bottom) / 2).toBeCloseTo(
    (empty.selectAll.top + empty.selectAll.bottom) / 2,
    5
  );
  expect(empty.selectAll.top).toBeGreaterThanOrEqual(empty.move.bottom);
});

test("compact view is persistent and preserves paste selection", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/pastes");

  const normal = page.getByRole("button", { name: "Normal", exact: true });
  const compact = page.getByRole("button", { name: "Compact", exact: true });
  const pasteCheckbox = page.getByRole("checkbox", {
    name: "Select JavaScript example"
  });
  const rowAlignment = async () =>
    page
      .locator(".paste-list .paste-row")
      .first()
      .evaluate((row) => {
        const rowBox = row.getBoundingClientRect();
        const title = row.querySelector(".paste-title")!.getBoundingClientRect();
        const checkbox = row
          .querySelector<HTMLInputElement>(".paste-selector")!
          .getBoundingClientRect();
        const actions = row.querySelector(".row-actions")!.getBoundingClientRect();
        return {
          checkboxLeft: checkbox.left,
          titleLeft: title.left,
          titleTop: title.top,
          checkboxTitleOffset: checkbox.top - title.top,
          titleCenterOffset: title.top + title.height / 2 - (rowBox.top + rowBox.height / 2),
          checkboxCenterOffset:
            checkbox.top + checkbox.height / 2 - (rowBox.top + rowBox.height / 2),
          actionCenterOffset: actions.top + actions.height / 2 - (rowBox.top + rowBox.height / 2)
        };
      });
  await expect(normal).toHaveAttribute("aria-pressed", "true");
  const normalAlignment = await rowAlignment();
  await pasteCheckbox.check();
  await compact.click();

  await expect(compact).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".paste-list")).toHaveClass(/compact/);
  await expect(pasteCheckbox).toBeChecked();
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Copy link" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Edit" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Delete" })).toBeVisible();
  await expect(page.getByText("const answer = 42; console.log(answer);")).toBeHidden();
  await expect(page.getByText("1 attachment")).toBeHidden();
  const compactAlignment = await rowAlignment();
  expect(compactAlignment.checkboxLeft).toBeCloseTo(normalAlignment.checkboxLeft, 5);
  expect(compactAlignment.titleLeft).toBeCloseTo(normalAlignment.titleLeft, 5);
  expect(compactAlignment.checkboxTitleOffset).toBeCloseTo(normalAlignment.checkboxTitleOffset, 0);
  expect(compactAlignment.titleTop).toBeGreaterThan(normalAlignment.titleTop);
  expect(Math.abs(compactAlignment.titleCenterOffset)).toBeLessThan(1);
  expect(Math.abs(compactAlignment.checkboxCenterOffset)).toBeLessThan(1);
  expect(Math.abs(compactAlignment.actionCenterOffset)).toBeLessThan(1);
  expect(await page.evaluate(() => localStorage.getItem("racebin.pasteListView"))).toBe("compact");

  await page.reload();
  await expect(compact).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".paste-list")).toHaveClass(/compact/);

  await page.goto("/explore");
  await expect(page.getByRole("button", { name: "Compact", exact: true })).toHaveAttribute(
    "aria-pressed",
    "true"
  );
  await expect(page.locator(".paste-list")).toHaveClass(/compact/);
  await page.getByRole("button", { name: "Normal", exact: true }).click();
  await expect(page.locator(".paste-list")).not.toHaveClass(/compact/);
});

test("compact view remains usable without horizontal overflow on mobile", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await mockApi(page, true);
  await page.goto("/pastes");
  await page.getByRole("button", { name: "Compact", exact: true }).click();

  await expect
    .poll(() =>
      page.evaluate(
        () => document.documentElement.scrollWidth <= document.documentElement.clientWidth
      )
    )
    .toBe(true);
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  await expect(page.getByLabel("Paste view")).toBeVisible();
});

test("selection and its range anchor reset with list navigation", async ({ page }) => {
  const items = Array.from({ length: 4 }, (_, index) => ({
    ...paste,
    id: `reset-paste-${index}`,
    title: `Reset paste ${index + 1}`
  }));
  await mockApi(page, true, { items });
  await page.goto("/pastes");
  await page.getByRole("checkbox", { name: "Select Reset paste 1" }).check();
  await page.getByRole("button", { name: "Sort: Newest created" }).click();
  await page.getByRole("menuitemradio", { name: "Oldest created" }).click();
  await expect(page.getByRole("button", { name: "Move", exact: true })).toBeDisabled();
  await page
    .getByRole("checkbox", { name: "Select Reset paste 3" })
    .click({ modifiers: ["Shift"] });
  await expect(page.getByRole("button", { name: "Move 1" })).toBeEnabled();
});

test("paste deletion updates the owning page and clears its selection", async ({ page }) => {
  let deleted = false;
  await mockApi(page, true, { pastePage: () => ({ items: deleted ? [] : [paste] }) });
  await page.route("**/api/v1/folders", (route) =>
    route.fulfill({
      json: { items: [], total_count: deleted ? 0 : 1, unfiled_count: deleted ? 0 : 1 }
    })
  );
  await page.route("**/api/v1/pastes/sample-paste", (route) => {
    deleted = true;
    return route.fulfill({ status: 204 });
  });
  await page.goto("/pastes");
  await page.getByRole("checkbox", { name: "Select JavaScript example" }).check();
  await expect(page.getByRole("button", { name: "Move 1" })).toBeEnabled();

  await page.getByRole("button", { name: "Delete", exact: true }).click();
  await page.getByRole("button", { name: "Delete paste" }).click();

  await expect(page.getByRole("link", { name: "JavaScript example" })).toHaveCount(0);
  await expect(page.getByText("No pastes found.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Move", exact: true })).toBeDisabled();
  await expect(page.getByText("0 pastes")).toBeVisible();
  await page.locator(".folder-picker-trigger").first().click();
  await expect(page.locator(".folder-picker-choice small").filter({ visible: true })).toHaveText([
    "0",
    "0"
  ]);
});

test("query navigation retains list pages until their replacement is ready", async ({ page }) => {
  const filteredPaste = { ...paste, id: "filtered-paste", title: "Filtered result" };
  const workspaceReplacement = deferred();
  const adminReplacement = deferred();
  await mockApi(page, true, {
    pastePage: async (url) => {
      if (!url.searchParams.has("q")) return { items: [paste] };
      await workspaceReplacement.promise;
      return { items: [filteredPaste] };
    },
    adminPastePage: async (url) => {
      if (!url.searchParams.has("q")) return { items: [paste] };
      await adminReplacement.promise;
      return { items: [filteredPaste] };
    }
  });

  await page.goto("/pastes");
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  await page.evaluate(() => {
    Object.assign(window, { __retainedList: document.querySelector(".paste-workspace") });
  });
  await page.getByLabel("Search").fill("filtered");
  const workspaceRequest = page.waitForRequest((request) => {
    const url = new URL(request.url());
    return url.pathname === "/api/v1/pastes" && url.searchParams.get("q") === "filtered";
  });
  await page.getByRole("button", { name: "Search" }).click();
  await workspaceRequest;
  await expect(page.getByRole("button", { name: /^My pastes/ })).toBeVisible();
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  expect(
    await page.evaluate(
      () =>
        (window as Window & { __retainedList: Element }).__retainedList ===
        document.querySelector(".paste-workspace")
    )
  ).toBe(true);
  workspaceReplacement.release();
  await expect(page.getByRole("link", { name: "Filtered result" })).toBeVisible();

  await page.goto("/admin/pastes");
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  await page.evaluate(() => {
    Object.assign(window, { __retainedAdmin: document.querySelector("main > section") });
  });
  await page.getByLabel("Search").fill("filtered");
  const adminRequest = page.waitForRequest((request) => {
    const url = new URL(request.url());
    return url.pathname === "/api/v1/admin/pastes" && url.searchParams.get("q") === "filtered";
  });
  await page.getByRole("button", { name: "Search" }).click();
  await adminRequest;
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  expect(
    await page.evaluate(
      () =>
        (window as Window & { __retainedAdmin: Element }).__retainedAdmin ===
        document.querySelector("main > section")
    )
  ).toBe(true);
  adminReplacement.release();
  await expect(page.getByRole("link", { name: "Filtered result" })).toBeVisible();
});

test("the newest query response wins when list requests overlap", async ({ page }) => {
  const slowPaste = { ...paste, id: "slow-paste", title: "Slow result" };
  const fastPaste = { ...paste, id: "fast-paste", title: "Fast result" };
  const slowRequest = deferred();
  await mockApi(page, true, {
    pastePage: async (url) => {
      if (url.searchParams.get("folder_id") === "5") {
        await slowRequest.promise;
        return { items: [slowPaste] };
      }
      if (url.searchParams.get("unfiled") === "true") return { items: [fastPaste] };
      return { items: [paste] };
    }
  });
  await page.goto("/pastes");
  await page.getByRole("button", { name: /^My pastes/ }).click();
  const folderRequest = page.waitForRequest((request) => {
    const url = new URL(request.url());
    return url.pathname === "/api/v1/pastes" && url.searchParams.get("folder_id") === "5";
  });
  await page
    .getByRole("dialog", { name: "Browse folders" })
    .getByRole("button", { name: /^Scripts 1$/ })
    .click();
  await folderRequest;
  await page.getByRole("button", { name: /^My pastes/ }).click();
  await page
    .getByRole("dialog", { name: "Browse folders" })
    .getByRole("button", { name: /^Uncategorized 0$/ })
    .click();
  await expect(page.getByRole("link", { name: "Fast result" })).toBeVisible();
  const lateResponse = page.waitForResponse((response) => {
    const url = new URL(response.url());
    return url.pathname === "/api/v1/pastes" && url.searchParams.get("folder_id") === "5";
  });
  slowRequest.release();
  await lateResponse;
  await expect(page.getByRole("link", { name: "Fast result" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Slow result" })).toHaveCount(0);
});

test("list geometry remains stable when the document starts or stops overflowing", async ({
  page
}) => {
  const manyPastes = Array.from({ length: 40 }, (_, index) => ({
    ...paste,
    id: `overflow-paste-${index}`,
    title: `Overflow paste ${index}`
  }));
  await mockApi(page, true, {
    pastePage: (url) =>
      url.searchParams.get("folder_id") === "5" ? { items: manyPastes } : { items: [] }
  });
  await page.goto("/pastes");
  const before = await page.locator(".paste-workspace-main").evaluate((element) => {
    const bounds = element.getBoundingClientRect();
    return { left: bounds.left, right: bounds.right };
  });
  await page.getByRole("button", { name: /^My pastes/ }).click();
  await page
    .getByRole("dialog", { name: "Browse folders" })
    .getByRole("button", { name: /^Scripts 1$/ })
    .click();
  await expect(page.getByRole("link", { name: "Overflow paste 39" })).toBeVisible();
  const after = await page.locator(".paste-workspace-main").evaluate((element) => {
    const bounds = element.getBoundingClientRect();
    return { left: bounds.left, right: bounds.right };
  });
  expect(after).toEqual(before);
});

test("paste rows preserve content width and use selective metadata badges", async ({ page }) => {
  await mockApi(page, true, { items: [{ ...paste, folder_id: 5 }] });
  await page.goto("/pastes?folder_id=5");
  const layout = await page.locator(".paste-list .paste-row").evaluate((row) => {
    const bounds = (selector: string) => {
      const rect = row.querySelector(selector)!.getBoundingClientRect();
      return {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
        width: rect.width
      };
    };
    return {
      title: bounds(".paste-title"),
      preview: bounds(".paste-row-identity>p"),
      metadata: bounds(".paste-meta"),
      content: bounds(".paste-row-identity"),
      actions: bounds(".row-actions"),
      actionsParent: row.querySelector(".row-actions")?.parentElement?.className,
      badges: row.querySelectorAll(".meta-badge").length,
      details: row.querySelectorAll(".meta-detail").length
    };
  });
  expect(layout.preview.top).toBeGreaterThanOrEqual(layout.title.bottom);
  expect(layout.metadata.top).toBeGreaterThanOrEqual(layout.preview.bottom);
  expect(Math.abs(layout.title.width - layout.content.width)).toBeLessThan(1);
  expect(Math.abs(layout.preview.width - layout.content.width)).toBeLessThan(1);
  expect(layout.actionsParent).toContain("paste-list-row");
  expect((layout.metadata.top + layout.metadata.bottom) / 2).toBeCloseTo(
    (layout.actions.top + layout.actions.bottom) / 2,
    1
  );
  expect(layout.badges).toBe(2);
  expect(layout.details).toBeGreaterThanOrEqual(4);
  await expect(page.getByText("2 views")).toBeVisible();
  await expect(page.getByText("Folder: Scripts")).toBeVisible();
});

test("public and workspace paste rows share one visual rhythm", async ({ page }) => {
  await mockApi(page, true);
  await page.setViewportSize({ width: 1440, height: 900 });

  const measure = async () =>
    page
      .locator(".paste-list .paste-row")
      .first()
      .evaluate((row) => {
        const title = row.querySelector(".paste-title")!.getBoundingClientRect();
        const preview = row.querySelector(".paste-row-identity > p")!.getBoundingClientRect();
        const metadata = row.querySelector(".paste-meta")!.getBoundingClientRect();
        const actions = row.querySelector(".row-actions")!.getBoundingClientRect();
        return {
          titleHeight: title.height,
          previewGap: preview.top - title.bottom,
          metadataGap: metadata.top - preview.bottom,
          footerCenterDifference: Math.abs(
            metadata.top + metadata.height / 2 - (actions.top + actions.height / 2)
          )
        };
      });

  const layouts = [];
  for (const route of ["/explore", "/pastes"]) {
    await page.goto(route);
    if (route === "/explore") await expect(page.getByText(/Folder:/)).toHaveCount(0);
    layouts.push(await measure());
  }
  for (const layout of layouts) {
    expect(layout.footerCenterDifference).toBeLessThan(1);
    expect(layout.previewGap).toBeCloseTo(layouts[0].previewGap, 1);
    expect(layout.metadataGap).toBeCloseTo(layouts[0].metadataGap, 1);
    expect(layout.titleHeight).toBeCloseTo(layouts[0].titleHeight, 1);
  }
});

test("administrative paste columns align and collapse without crowding", async ({ page }) => {
  await mockApi(page, true);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/admin/pastes");
  await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();

  const columns = await page.evaluate(() => {
    const bounds = (element: Element) => {
      const rect = element.getBoundingClientRect();
      return { left: rect.left, right: rect.right };
    };
    const heading = [...document.querySelectorAll(".admin-paste-head > span")].map(bounds);
    const row = document.querySelector(".admin-paste-row")!;
    const cells = [".paste-row-identity", ".admin-paste-owner", ".paste-meta", ".row-actions"].map(
      (selector) => bounds(row.querySelector(selector)!)
    );
    return { heading, cells };
  });
  columns.heading.forEach((heading, index) => {
    expect(heading.left).toBeCloseTo(columns.cells[index].left, 1);
    expect(heading.right).toBeCloseTo(columns.cells[index].right, 1);
  });

  await page.setViewportSize({ width: 390, height: 844 });
  const mobile = await page
    .locator(".admin-paste-row")
    .first()
    .evaluate((row) => {
      const metadata = row.querySelector(".paste-meta")!.getBoundingClientRect();
      const actions = row.querySelector(".row-actions")!.getBoundingClientRect();
      const paddingRight = Number.parseFloat(getComputedStyle(row).paddingRight);
      return {
        actionsBelowMetadata: actions.top >= metadata.bottom,
        rightAligned:
          Math.abs(actions.right - (row.getBoundingClientRect().right - paddingRight)) < 1,
        pageFits: document.documentElement.scrollWidth <= document.documentElement.clientWidth
      };
    });
  expect(mobile).toEqual({ actionsBelowMetadata: true, rightAligned: true, pageFits: true });
});
test("admin row actions fit the content column across sidebar breakpoints", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/admin/pastes");
  const row = page.locator(".admin-paste-row").first();
  await expect(row).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  for (const width of [320, 390, 800, 801, 900, 901, 1001, 1059, 1060, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const layout = await row.evaluate((el) => {
      const bounds = el.closest(".section-content")!.getBoundingClientRect();
      const actions = el.querySelector(".row-actions")!.getBoundingClientRect();
      const bar = document.querySelector(".paste-filter-toolbar")!;
      return {
        right: actions.right,
        limit: bounds.right,
        overflow: bar.scrollWidth - bar.clientWidth
      };
    });
    expect(layout.right, String(width)).toBeLessThanOrEqual(layout.limit);
    expect(layout.overflow, String(width)).toBeLessThanOrEqual(1);
  }
});
for (const path of ["/admin/pastes", "/pastes", "/explore"]) {
  test("invalid paste date can be cleared on " + path, async ({ page }) => {
    await mockApi(page, true);
    const requests: string[] = [];
    page.on("request", (r) => {
      if (/\/api\/v1\/(admin\/)?pastes\?/.test(r.url())) requests.push(r.url());
    });
    await page.goto(path + "?created_after=999999999999999");
    await expect(page.locator(".filter-chip")).toContainText("Invalid date");
    expect(requests).toEqual([]);
    await page.locator(".clear-filters").click();
    await expect(page.getByRole("link", { name: "JavaScript example" })).toBeVisible();
  });
}
test("out-of-range pages replace history and preserve timestamp filters", async ({ page }) => {
  const dates: string[] = [];
  await mockApi(page, true, {
    pastePage: (url) => {
      dates.push(url.searchParams.get("created_after")!);
      return { items: url.searchParams.has("page") ? [] : [paste] };
    }
  });
  await page.goto("/help");
  await expect(page.getByRole("heading", { name: "Using Racebin" })).toBeVisible();
  await page.goto("/pastes?page=2&created_after=1970-01-01T00:00:00Z");
  await expect(page.getByRole("link", { name: paste.title })).toBeVisible();
  expect(new URL(page.url()).searchParams.has("page")).toBe(false);
  expect(dates).toEqual(["1970-01-01T00:00:00Z", "1970-01-01T00:00:00Z"]);
  await page.goBack();
  await expect(page).toHaveURL(/\/help$/);
});
test("rejected clipboard writes provide feedback on paste rows", async ({ page }) => {
  await mockApi(page, true);
  await page.addInitScript(() =>
    Object.defineProperty(navigator, "clipboard", {
      value: {
        writeText: async () => {
          throw new DOMException("Denied", "NotAllowedError");
        }
      }
    })
  );
  await page.goto("/pastes");
  await page.getByRole("button", { name: "Copy link" }).click();
  await expect(page.getByRole("status")).toContainText("Could not copy");
});
