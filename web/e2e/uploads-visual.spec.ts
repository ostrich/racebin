import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import type { Upload } from "../src/api";
import { mockApi } from "./support/mockApi";
import { waitForStableDocumentLayout } from "./support/layout";

const png = readFileSync(new URL("../public/assets/apple-touch-icon.png", import.meta.url));
const image: Upload = {
  id: "logo",
  folder_id: 5,
  kind: "image",
  title: "Project logo",
  filename: "logo.png",
  owner_id: 1,
  owner_username: "test-admin",
  visibility: "unlisted",
  media_type: "image/png",
  width: 180,
  height: 180,
  size_bytes: png.length,
  created_at: "2026-01-15T10:00:00Z",
  updated_at: "2026-01-15T10:00:00Z",
  url: "/uploads/logo",
  thumbnail_url: "/t/logo.png",
  direct_url: "/i/logo.png",
  download_url: "/f/logo.png",
  etag: '"upload-logo-1"',
  can_edit: true,
  can_delete: true
};
const file: Upload = {
  ...image,
  id: "notes",
  folder_id: null,
  kind: "file",
  filename: "release-notes.txt",
  title: "",
  visibility: "private",
  width: null,
  height: null,
  media_type: "application/octet-stream",
  size_bytes: 2048,
  url: "/uploads/notes",
  direct_url: "/f/notes/release-notes.txt",
  download_url: "/f/notes/release-notes.txt",
  thumbnail_url: null,
  etag: '"upload-notes-1"'
};

async function capture(page: Page, name: string, fullPage = true) {
  await page.locator("main img").evaluateAll(async (images) => {
    await Promise.all(images.map((image) => (image as HTMLImageElement).decode()));
  });
  await waitForStableDocumentLayout(page);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
    page.viewportSize()!.width
  );
  await expect(page).toHaveScreenshot(name + ".png", {
    animations: "disabled",
    fullPage,
    maxDiffPixelRatio: 0.01
  });
}

test.describe("hosted uploads", () => {
  test.use({
    viewport: { width: 1440, height: 900 },
    timezoneId: "UTC",
    locale: "en-US",
    reducedMotion: "reduce"
  });
  test.beforeEach(async ({ page }) => {
    await mockApi(page, true, {
      hosting: {
        image_hosting: true,
        file_hosting: true,
        upload_bytes: png.length + file.size_bytes,
        upload_count: 2,
        upload_quota_bytes: 5368709120,
        image_limit_mib: 32,
        image_megapixels: 40,
        file_limit_mib: 2048
      }
    });
    await page.route(/\/(i|t)\/logo\.png$/, (route) =>
      route.fulfill({ contentType: "image/png", body: png })
    );
    await page.route(/\/api\/v1\/(admin\/)?uploads(\?.*)?$/, (route) => {
      const items = [image, file];
      if (route.request().url().includes("/admin/"))
        items.push({
          ...image,
          id: "example",
          url: "/uploads/example",
          title: "Example image",
          owner_id: 2,
          owner_username: "example-user"
        });
      return route.fulfill({
        json: {
          items,
          pagination: { page: 1, page_size: 25, total_items: items.length, total_pages: 1 }
        }
      });
    });
    for (const item of [image, file])
      await page.route("**/api/v1/uploads/" + item.id, (route) => route.fulfill({ json: item }));
  });
  for (const admin of [false, true]) {
    test(
      (admin ? "admin" : "owner") + " selection protects navigation and follows view changes",
      async ({ page }) => {
        const path = admin ? "/admin/uploads" : "/uploads";
        await page.goto(path);
        const cards = page.locator(".upload-card");
        const first = cards.first().getByRole("checkbox");
        const second = cards.nth(1).getByRole("checkbox");
        const view = page.getByLabel("View", { exact: true });
        await view.selectOption("grid");
        await cards
          .first()
          .locator("img")
          .click({ modifiers: ["Control"] });
        await expect(first).toBeChecked();
        await cards.nth(1).click();
        await expect(second).toBeChecked();
        await expect(page.getByText("2 selected")).toBeVisible();
        await view.selectOption("list");
        await expect(first).toBeChecked();
        await cards.first().click();
        await expect(first).not.toBeChecked();
        await expect(second).toBeChecked();
        await page.getByRole("button", { name: "Link options" }).click();
        await expect(page.getByText("Private links require sign-in.")).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(second).toBeChecked();
        await page.keyboard.press("Escape");
        await expect(second).not.toBeChecked();
        await first.focus();
        await page.keyboard.press("Space");
        await expect(first).toBeChecked();
        await page.getByRole("button", { name: "Clear selection" }).click();
        await expect(first).not.toBeChecked();
        await cards.first().locator("img").click();
        await expect(page).toHaveURL(/\/uploads\/logo$/);
      }
    );
  }
  test("hosting badges distinguish an image from the same filename hosted as a file", async ({
    page
  }) => {
    await page.route(/\/api\/v1\/uploads(\?.*)?$/, (route) =>
      route.fulfill({
        json: {
          items: [image, { ...file, filename: image.filename, media_type: image.media_type }],
          pagination: { page: 1, page_size: 25, total_items: 2, total_pages: 1 }
        }
      })
    );
    await page.goto("/uploads");
    for (const view of ["grid", "list"]) {
      await page.getByLabel("View", { exact: true }).selectOption(view);
      await expect(page.locator(".upload-meta .meta-badge")).toHaveText(["Image", "File"]);
      await expect(page.locator(".upload-placeholder svg")).toHaveCount(1);
    }
  });
  test.describe("touch", () => {
    test.use({ hasTouch: true, viewport: { width: 320, height: 700 } });
    test("touch targets remain visible and the action bar follows scrolling", async ({ page }) => {
      await page.goto("/uploads");
      const cards = page.locator(".upload-card");
      const hit = cards.first().getByRole("checkbox");
      await expect(cards.first().locator(".upload-mark")).toHaveCSS("opacity", "1");
      expect(await hit.boundingBox()).toMatchObject({ width: 44, height: 44 });
      await hit.tap();
      await cards.last().tap();
      await expect(page.getByText("2 selected")).toBeVisible();
      await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
      await expect(page.getByRole("button", { name: "Clear selection" })).toBeInViewport();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
      await page.getByRole("button", { name: "Clear selection" }).tap();
      await expect(hit).not.toBeChecked();
    });
  });
  test.describe("appearance", { tag: "@visual" }, () => {
    for (const mobile of [false, true]) {
      const device = mobile ? "mobile" : "desktop";
      test(device + " library", async ({ page }) => {
        if (mobile) await page.setViewportSize({ width: 390, height: 844 });
        await page.goto("/uploads");
        await expect(page.locator(".tiles .upload-card")).toHaveCount(2);
        const first = page.locator(".upload-card").first();
        const initial = await first.boundingBox();
        await first.getByRole("checkbox").check();
        await expect(page.getByText("1 selected")).toBeVisible();
        expect((await first.boundingBox())?.y).toBe(initial?.y);
        await page.mouse.move(0, 0);
        await capture(page, "uploads-selected-" + device, !mobile);
        await first.click();
        await expect(page.getByText("1 selected")).toHaveCount(0);
        // Full-page stitching puts the pinned mobile navigation across the first card.
        await capture(page, "uploads-grid-" + device, !mobile);
        await page.locator(".library-folder-controls .folder-picker-trigger").first().click();
        await expect(page.getByRole("button", { name: /Artwork 1/ })).toBeVisible();
        await capture(page, "upload-folders-" + device, false);
        await page.keyboard.press("Escape");
        if (mobile) {
          await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
          await capture(page, "uploads-grid-mobile-scrolled", false);
        } else {
          await page.getByLabel("View", { exact: true }).selectOption("list");
          await expect(page.locator(".upload-library:not(.tiles) .upload-card")).toHaveCount(2);
          await capture(page, "uploads-list-desktop");
        }
      });
      test(device + " image viewer", async ({ page }) => {
        if (mobile) await page.setViewportSize({ width: 390, height: 844 });
        await page.goto(image.url);
        await expect(page.getByRole("img", { name: image.title })).toBeVisible();
        await capture(page, "image-viewer-" + device);
      });
    }
    test("file download", async ({ page }) => {
      await page.goto(file.url);
      await expect(page.getByText("Private links require sign-in.")).toBeVisible();
      await capture(page, "file-download-desktop");
    });
    test("queued images and files", async ({ page }) => {
      await page.goto("/uploads/new?kind=image");
      await page
        .getByLabel("Choose files")
        .setInputFiles({ name: image.filename, mimeType: image.media_type, buffer: png });
      await expect(page.locator(".upload-thumb")).toBeVisible();
      await capture(page, "image-form-desktop");
      await page.goto("/uploads/new?kind=file");
      await page.getByLabel("Choose files").setInputFiles(
        ["release-notes.txt", "changelog.txt"].map((name) => ({
          name,
          mimeType: "text/plain",
          buffer: Buffer.from("Example text")
        }))
      );
      await expect(page.getByRole("button", { name: "Remove" })).toHaveCount(2);
      await capture(page, "file-form-desktop");
    });
    test("administration", async ({ page }) => {
      await page.goto("/admin/uploads");
      await expect(page.getByRole("link", { name: "example-user" })).toBeVisible();
      await capture(page, "admin-uploads-desktop");
      await page.emulateMedia({ colorScheme: "dark" });
      await capture(page, "admin-uploads-dark-desktop");
      await page.setViewportSize({ width: 390, height: 844 });
      await capture(page, "admin-uploads-dark-mobile");
      await page.emulateMedia({ colorScheme: "light" });
      await capture(page, "admin-uploads-mobile");
      await page.setViewportSize({ width: 1440, height: 900 });
      await page.goto("/admin/users/2");
      await expect(page.getByLabel("Image hosting")).toBeChecked();
      await expect(page.getByLabel("File hosting")).not.toBeChecked();
      await capture(page, "admin-hosting-desktop");
    });
  });
});
