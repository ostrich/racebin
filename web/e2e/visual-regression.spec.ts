import { expect, test } from "@playwright/test";
import { mockApi, paste } from "./support/mockApi";
import { waitForStableDocumentLayout } from "./support/layout";

const screenshot = {
  animations: "disabled" as const,
  fullPage: true,
  maxDiffPixelRatio: 0.02
};

test.beforeEach(async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await mockApi(page, true, {
    items: Array.from({ length: 4 }, (_, index) => ({
      ...paste,
      id: `visual-paste-${index}`,
      title: `Example paste ${index + 1}`,
      folder_id: index < 2 ? 5 : null
    }))
  });
});

for (const theme of ["auto", "light", "dark"] as const) {
  for (const viewport of [
    { name: "desktop", width: 1440, height: 900 },
    { name: "mobile", width: 390, height: 844 }
  ]) {
    test(`theme matrix: ${theme} ${viewport.name}`, { tag: "@visual" }, async ({ page }) => {
      await page.setViewportSize(viewport);
      await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
      await page.addInitScript((selectedTheme) => {
        if (selectedTheme === "auto") localStorage.removeItem("racebin.colorTheme");
        else localStorage.setItem("racebin.colorTheme", selectedTheme);
      }, theme);
      await page.goto("/pastes");
      await expect(page.locator("html")).toHaveAttribute(
        "data-color-scheme",
        theme === "dark" ? "dark" : "light"
      );
      await expect(page).toHaveScreenshot(`theme-${theme}-${viewport.name}.png`, screenshot);
    });
  }
}

test("desktop paste workspace", { tag: "@visual" }, async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/pastes");
  await expect(page).toHaveScreenshot("workspace-desktop.png", screenshot);
  await page.getByRole("button", { name: /^My pastes/ }).click();
  await expect(page).toHaveScreenshot("workspace-folders-desktop.png", screenshot);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Compact", exact: true }).click();
  await expect(page).toHaveScreenshot("workspace-compact-desktop.png", screenshot);
  await page.getByRole("button", { name: "Normal", exact: true }).click();
  await page.getByRole("button", { name: /^Filters/ }).click();
  await expect(page).toHaveScreenshot("workspace-filters-desktop.png", screenshot);
});

test("mobile paste workspace", { tag: "@visual" }, async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/pastes");
  await expect(page).toHaveScreenshot("workspace-mobile.png", screenshot);
});

test("public paste listing", { tag: "@visual" }, async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/explore");
  await expect(page).toHaveScreenshot("explore-desktop.png", screenshot);
});

test("paste editors", { tag: "@visual" }, async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/pastes/new");
  await expect(page.getByRole("textbox", { name: "Paste content" })).toBeVisible();
  await expect(page).toHaveScreenshot("text-editor-desktop.png", screenshot);
  await page.locator(".form-grid select").first().selectOption("markdown");
  await expect(page.locator(".rich-text-editor")).toBeVisible();
  await expect(page).toHaveScreenshot("rich-text-editor-desktop.png", screenshot);
});

test("paste view and administration", { tag: "@visual" }, async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/pastes/sample-paste");
  await expect(page.getByRole("heading", { name: paste.title })).toBeVisible();
  await expect(page.locator("code.hljs")).toBeVisible();
  await waitForStableDocumentLayout(page);
  await expect(page).toHaveScreenshot("paste-view-desktop.png", {
    ...screenshot,
    maxDiffPixelRatio: 0.002
  });
  await page.goto("/admin/invitations");
  await page.getByRole("button", { name: "Create invitation" }).click();
  await expect(page).toHaveScreenshot("admin-invitation-dialog-desktop.png", screenshot);
  await page.keyboard.press("Escape");
  await page.getByRole("link", { name: "History" }).click();
  await expect(page).toHaveScreenshot("admin-invitation-history-desktop.png", screenshot);
});

test("dark account page", { tag: "@visual" }, async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" });
  await page.goto("/account");
  await expect(page).toHaveScreenshot("account-dark-desktop.png", screenshot);
});

test("help page", { tag: "@visual" }, async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/help");
  await expect(page.getByRole("heading", { name: "Using Racebin" })).toBeVisible();
  // Removing horizontal scrollbars changes document height. Apply the fixture
  // before measuring stability, not transiently between screenshot captures.
  await page.addStyleTag({ content: ".help-content pre { overflow-x: hidden !important; }" });
  await waitForStableDocumentLayout(page);
  await expect(page).toHaveScreenshot("help-desktop.png", screenshot);
});

for (const theme of ["light", "dark"] as const) {
  for (const [segment, ready] of [
    ["users", "example-user"],
    ["users/2", "Login IP:"],
    ["pastes", "Example paste 1"],
    ["api-keys", "Automation"],
    ["settings", "Hosted uploads"],
    ["audit", "changed site settings"],
    ["invitations", "For a new teammate"]
  ] as const) {
    test("admin layout " + theme + " " + segment, { tag: "@visual" }, async ({ page }) => {
      await page.emulateMedia({ colorScheme: theme, reducedMotion: "reduce" });
      await page.setViewportSize({ width: 1440, height: 900 });
      await page.goto("/admin/" + segment);
      await expect(page.locator(".section-content")).toContainText(ready);
      for (const [size, width] of [
        ["desktop", 1440],
        ["mobile", 390]
      ] as const) {
        await page.setViewportSize({ width, height: 900 });
        await waitForStableDocumentLayout(page);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
          width
        );
        await expect(page).toHaveScreenshot(
          "admin-" +
            segment.replace("/2", "-detail") +
            (theme === "dark" ? "-dark" : "") +
            "-" +
            size +
            ".png",
          screenshot
        );
      }
    });
  }
}
