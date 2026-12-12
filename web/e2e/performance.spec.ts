import { expect, test } from "@playwright/test";
import { writeFile } from "node:fs/promises";
import { mockApi } from "./support/mockApi";

// DOM snapshot tracing can dominate measurements for syntax-highlighted input.
test.use({ trace: "off" });

// Diagnostic, not a wall-clock CI gate: timings depend on the host machine.
test("large-paste editor responsiveness @performance", async ({ page }, testInfo) => {
  test.skip(!process.env.RACEBIN_PERFORMANCE, "Opt in with RACEBIN_PERFORMANCE=1");
  test.setTimeout(120_000);
  await mockApi(page, true);
  const cdp = await page.context().newCDPSession(page);
  const cpuThrottle = Number(process.env.RACEBIN_CPU_THROTTLE ?? 4);
  if (!Number.isFinite(cpuThrottle) || cpuThrottle < 1) throw new Error("Invalid CPU throttle");
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: cpuThrottle });
  const measurements = [];
  try {
    await page.goto("/pastes/new");
    const editor = page.getByRole("textbox", { name: "Paste content", exact: true });
    await expect(editor).toBeVisible();
    const language = page.getByRole("combobox", { name: /Language/ });
    await language.fill("javascript");
    await language.press("Tab");
    await cdp.send("Profiler.enable");
    await cdp.send("Profiler.start");
    for (const lines of [100, 1000, 5000, 15000]) {
      const source = `${"const example = 42;\n".repeat(lines)}// end-${lines}`;
      const start = performance.now();
      // Isolate the application's input/render pipeline from Chromium's
      // native insertText/undo bookkeeping used by Playwright fill().
      await editor.evaluate((element, value) => {
        (element as HTMLTextAreaElement).value = value;
        element.dispatchEvent(new Event("input", { bubbles: true }));
      }, source);
      await expect
        .poll(() =>
          page
            .locator(".code-editor pre")
            .evaluate((element, count) => element.textContent?.endsWith(`// end-${count}\n`), lines)
        )
        .toBe(true);
      measurements.push({ lines, characters: source.length, renderMs: performance.now() - start });
      console.log(measurements.at(-1));
    }
    const profile = await cdp.send("Profiler.stop");
    const profilePath = testInfo.outputPath("editor.cpuprofile");
    await writeFile(profilePath, JSON.stringify(profile.profile));
    await testInfo.attach("editor.cpuprofile", {
      path: profilePath,
      contentType: "application/json"
    });
    await testInfo.attach("editor-performance.json", {
      body: JSON.stringify({ cpuThrottle, measurements }, null, 2),
      contentType: "application/json"
    });
  } finally {
    // The disposable context owns this session; closing it also clears the
    // throttle, without waiting on a renderer that may have become unresponsive.
    await page.context().close();
  }
});

test("large Markdown visual edit @performance", async ({ page }, testInfo) => {
  test.skip(!process.env.RACEBIN_PERFORMANCE, "Opt in with RACEBIN_PERFORMANCE=1");
  test.setTimeout(120_000);
  await mockApi(page, true);
  await page.goto("/pastes/new");
  await page.getByRole("combobox", { name: "Type", exact: true }).selectOption("markdown");
  const visual = page.getByRole("button", { name: "Visual", exact: true });
  const markdown = page.getByRole("button", { name: "Markdown", exact: true });
  const source = page.getByRole("textbox", { name: "Paste content", exact: true });
  const measurements = [];
  for (const paragraphs of [100, 1000, 3000]) {
    await markdown.click();
    const doc = "**Speaker**: An *ordinary* line of dialogue.\n\n".repeat(paragraphs) + "Last";
    await source.evaluate((element, value) => {
      (element as HTMLTextAreaElement).value = value;
      element.dispatchEvent(new Event("input", { bubbles: true }));
    }, doc);
    const start = performance.now();
    await visual.click();
    const last = page.locator(".rich-text-editor p").last();
    await expect(last).toHaveText("Last", { timeout: 30000 });
    const opened = performance.now();
    await last.click();
    await page.keyboard.press("End");
    const editing = performance.now();
    await page.keyboard.type("!");
    await expect(last).toHaveText("Last!");
    measurements.push({
      paragraphs,
      characters: doc.length,
      openMs: opened - start,
      editMs: performance.now() - editing
    });
    console.log(measurements.at(-1));
  }
  await markdown.click();
  await expect(source).toHaveValue(/Last!$/);
  await testInfo.attach("rich-editor-performance.json", {
    body: JSON.stringify(measurements),
    contentType: "application/json"
  });
});
