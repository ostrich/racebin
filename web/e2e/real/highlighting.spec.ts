import { expect, test } from "@playwright/test";
import catalog from "../../src/languages.json" with { type: "json" };

test("discovery matches the browser catalog without exposing module paths", async ({ request }) => {
  const response = await request.get("/api/v1/languages");
  expect(await response.json()).toEqual(
    catalog.map(({ id, label, aliases }) => ({ id, label, aliases: aliases ?? [] }))
  );
});

test("Batch loads on demand, saves canonically and prints with syntax colors", async ({ page }) => {
  const scripts: string[] = [];
  page.on("request", (request) => {
    if (request.resourceType() === "script") scripts.push(new URL(request.url()).pathname);
  });
  await page.addInitScript(() => {
    window.print = () => {};
  });
  await page.goto("/login");
  await page.getByLabel("Username").fill("test-admin");
  await page.getByLabel("Password").fill("correct horse battery staple");
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page).toHaveURL(/\/pastes$/);
  await page.getByRole("link", { name: "New paste", exact: true }).click();
  const editor = page.getByLabel("Paste content");
  await editor.fill("@echo off\n:: sample\necho %~dp0");
  expect(scripts.some((src) => /\/(batch|highlighting|mathematica)-/.test(src))).toBe(false);
  const picker = page.getByRole("combobox", { name: /Language/ });
  await picker.fill("cmd");
  await picker.press("ArrowDown");
  await picker.press("Enter");
  await expect(picker).toHaveValue("batch");
  await expect(page.locator(".content-editor .hljs-variable")).toHaveText("%~dp0");
  expect(scripts.some((src) => /\/batch-/.test(src))).toBe(true);
  expect(scripts.some((src) => /\/(mathematica|zig)-/.test(src))).toBe(false);
  await page.getByRole("button", { name: "Create paste" }).click();
  await expect(page.getByRole("button", { name: "Print" })).toBeVisible();
  await page.reload();
  await expect(page.locator("code.hljs .hljs-comment")).toHaveText(":: sample");
  await page.getByRole("button", { name: "Print" }).click();
  await page.emulateMedia({ media: "print" });
  await expect(page.locator(".paste-print-code .hljs-variable")).toHaveText("%~dp0");
});
