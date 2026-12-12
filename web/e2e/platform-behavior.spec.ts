import { expect, test } from "@playwright/test";
import { mockApi } from "./support/mockApi";

test.beforeEach(async ({ page }) => {
  await mockApi(page, true);
});

test("cold folder popup is positioned before its first paint", async ({ page }) => {
  await page.goto("/pastes");
  const trigger = page.locator(".folder-picker-trigger").first();
  await expect(trigger).toBeVisible();
  const firstPosition = await trigger.evaluate(async (element) => {
    (element as HTMLButtonElement).click();
    await Promise.resolve();
    const popup = document.querySelector<HTMLElement>(".folder-picker-popover:popover-open")!;
    const bounds = popup.getBoundingClientRect();
    const anchor = element.getBoundingClientRect();
    return {
      visible: getComputedStyle(popup).visibility !== "hidden",
      left: bounds.left,
      top: bounds.top,
      anchorLeft: anchor.left,
      anchorBottom: anchor.bottom
    };
  });
  if (firstPosition.visible) {
    expect(firstPosition.left).toBeCloseTo(firstPosition.anchorLeft, 0);
    expect(firstPosition.top).toBeCloseTo(firstPosition.anchorBottom + 6, 0);
  }
  await expect(page.getByRole("dialog", { name: "Browse folders" })).toBeVisible();
});

test("folder popover dismisses natively and restores keyboard focus", async ({ page }) => {
  await page.goto("/pastes");
  const trigger = page.locator(".folder-picker-trigger").first();
  await trigger.click();
  const popup = page.getByRole("dialog", { name: "Browse folders" });
  await expect(popup).toBeVisible();
  await expect(page.getByRole("searchbox", { name: "Filter folders" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(popup).not.toBeVisible();
  await expect(trigger).toBeFocused();
  await trigger.click();
  await page.getByRole("heading", { name: "My pastes", exact: true }).click();
  await expect(popup).not.toBeVisible();
});

test("language arrows wrap and keep the current option visible", async ({ page }) => {
  await page.goto("/pastes/new");
  const input = page.getByRole("combobox", { name: /Language/ });
  await input.click();
  const options = page.getByRole("listbox").getByRole("option");
  for (const [key, option] of [
    ["ArrowUp", options.last()],
    ["ArrowDown", options.first()]
  ] as const) {
    await input.press(key);
    await expect(option).toHaveClass(/active/);
    await expect(option).toBeInViewport({ ratio: 0.99 });
  }
});

test("primary pages reflow with enlarged default text", async ({ page }) => {
  await page.addInitScript(() => {
    document.addEventListener("DOMContentLoaded", () => {
      document.documentElement.style.fontSize = "32px";
    });
  });
  await page.setViewportSize({ width: 780, height: 1000 });
  for (const route of ["/pastes", "/explore", "/pastes/new", "/account", "/help"]) {
    await page.goto(route);
    await expect(page.locator("h1")).toBeVisible();
    const overflow = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>("body *")]
        .filter((element) => element.getBoundingClientRect().right > innerWidth + 1)
        .map((element) => ({
          tag: element.tagName,
          class: element.className,
          width: element.getBoundingClientRect().width
        }))
        .slice(0, 12)
    );
    expect(
      await page.locator("html").evaluate((root) => root.scrollWidth <= root.clientWidth),
      `${route}: ${JSON.stringify(overflow)}`
    ).toBe(true);
    expect(
      await page.locator("h1").evaluate((heading) => parseFloat(getComputedStyle(heading).fontSize))
    ).toBe(68);
  }
});
test("language picker reopens after selection without losing an active filter", async ({
  page
}) => {
  await page.goto("/pastes/new");
  const field = page.locator("#language-input");
  await field.fill("js");
  await field.press("ArrowDown");
  await field.press("Enter");
  await expect(field).toHaveValue("javascript");
  await field.click();
  await expect(page.getByRole("listbox")).toBeVisible();
  await field.fill("rust");
  await field.click();
  await expect(field).toHaveValue("rust");
  await page.getByRole("option", { name: /Rust/ }).click();
  await field.click();
  await expect(page.getByRole("listbox")).toBeVisible();
});
