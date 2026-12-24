import { expect, test, type Locator } from "@playwright/test";
import { mockApi } from "./support/mockApi";

test.beforeEach(async ({ page }) => {
  await mockApi(page, true);
});

test("linked metadata badges retain the shared badge text color", async ({ page }) => {
  await page.goto("/pastes");
  const badge = page.locator("a.meta-badge").first();
  await expect(badge).toBeVisible();
  const expected = await badge.evaluate((link) => {
    const label = document.createElement("span");
    label.className = "meta-badge";
    link.after(label);
    const color = getComputedStyle(label).color;
    label.remove();
    return color;
  });
  await expect(badge).toHaveCSS("color", expected);
});

test("the bundled interface font is available", async ({ page }) => {
  await page.goto("/");
  const faces = await page.evaluate(
    async () => (await document.fonts.load('16px "Racebin Inter"')).length
  );
  expect(faces).toBeGreaterThan(0);
});

test("desktop layout stays anchored without reserving an idle scrollbar gutter", async ({
  page
}) => {
  await page.setViewportSize({ width: 1440, height: 1400 });
  await page.goto("/pastes/new");
  await expect(page.getByRole("heading", { name: "New paste" })).toBeVisible();
  const measure = () =>
    page.evaluate(() => {
      const root = document.documentElement;
      const header = document.querySelector<HTMLElement>(".site-header")!;
      const heading = document.querySelector<HTMLElement>("h1")!;
      return {
        headingX: heading.getBoundingClientRect().x,
        headerWidth: header.getBoundingClientRect().width,
        rootWidth: root.getBoundingClientRect().width,
        viewportWidth: innerWidth,
        scrollbarGutter: getComputedStyle(root).scrollbarGutter,
        scrollable: root.scrollHeight > innerHeight
      };
    });
  const withoutScrollbar = await measure();
  expect(withoutScrollbar.scrollable).toBe(false);
  expect(withoutScrollbar.scrollbarGutter).toBe("auto");
  expect(withoutScrollbar.headerWidth).toBeCloseTo(withoutScrollbar.viewportWidth, 1);

  await page.evaluate(() => {
    const overflow = document.createElement("div");
    overflow.dataset.testOverflow = "true";
    overflow.style.height = "100vh";
    document.body.append(overflow);
  });
  await expect.poll(async () => (await measure()).scrollable).toBe(true);
  const withScrollbar = await measure();
  expect(withScrollbar.rootWidth).toBeLessThanOrEqual(withScrollbar.viewportWidth);
  expect(withScrollbar.headerWidth).toBeCloseTo(withScrollbar.viewportWidth, 1);
  expect(withScrollbar.headingX).toBeCloseTo(withoutScrollbar.headingX, 1);
});

test("primary pages do not overflow at supported widths", async ({ page }) => {
  test.setTimeout(60_000);
  for (const viewport of [
    { width: 1440, height: 900 },
    { width: 390, height: 844 }
  ]) {
    await page.setViewportSize(viewport);
    for (const path of [
      "/pastes",
      "/explore",
      "/pastes/new",
      "/account",
      "/admin/pastes",
      "/admin/users",
      "/admin/users/1",
      "/help"
    ]) {
      await page.goto(path);
      await expect
        .poll(() => page.locator("html").evaluate((root) => root.scrollWidth <= root.clientWidth), {
          message: `${path} should fit at ${viewport.width}px`
        })
        .toBe(true);
    }
  }
});

test("long paste identifiers do not displace mobile navigation", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/pastes/example-paste");
  const heading = page.getByRole("heading", { level: 1 });
  await heading.evaluate((element) => {
    element.textContent = "f7f7113f74ab4a59baaac0ba";
  });

  await expect
    .poll(() => page.locator("html").evaluate((root) => root.scrollWidth <= root.clientWidth))
    .toBe(true);
  await expect
    .poll(() =>
      page
        .locator(".primary-nav")
        .evaluate((nav) => Math.abs(nav.getBoundingClientRect().bottom - window.innerHeight))
    )
    .toBeLessThan(1);
});

test("workspace sections share a common content edge", async ({ page }) => {
  await page.goto("/pastes");
  const edges = await page.locator(".paste-workspace-main").evaluate((main) => {
    const bounds = (selector: string) => {
      const rect = main.querySelector(selector)!.getBoundingClientRect();
      return { left: rect.left, right: rect.right };
    };
    return [
      bounds(".page-heading"),
      bounds(".paste-filter-form"),
      bounds(".library-selection-bar"),
      bounds(".paste-list")
    ];
  });
  for (const edge of edges.slice(1)) {
    expect(Math.abs(edge.left - edges[0].left)).toBeLessThan(1);
    expect(Math.abs(edge.right - edges[0].right)).toBeLessThan(1);
  }
});

test("paste visibility and format appear in the footer rather than above the title", async ({
  page
}) => {
  await page.goto("/pastes/example-paste");
  await expect(page.locator(".page-heading h1")).toBeVisible();
  await expect(page.locator(".paste-stats")).toContainText("unlisted · javascript");
  await expect(page.locator(".page-heading")).not.toContainText("unlisted · javascript");
});

for (const width of [1440, 390]) {
  test(`page titles align directly with their actions at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    for (const route of [
      "/pastes",
      "/account",
      "/help",
      "/admin/users",
      "/admin/users/1",
      "/admin/invitations",
      "/admin/settings"
    ]) {
      await page.goto(route);
      const alignment = await page.locator(".page-heading").evaluate((heading) => {
        const title = heading.querySelector("h1");
        const action = heading.querySelector(".page-heading-actions > :is(a, button)");
        if (!title || !action) throw new Error("Page heading is missing its title or action");
        const headingBox = title.getBoundingClientRect();
        const actionBox = action.getBoundingClientRect();
        return Math.abs(
          headingBox.top + headingBox.height / 2 - (actionBox.top + actionBox.height / 2)
        );
      });
      expect(alignment, `${route} should center its page action`).toBeLessThan(1);
    }
  });
}

test("desktop side navigation uses the standard sticky header clearance", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 700 });
  for (const [route, label] of [
    ["/help", "Help topics"],
    ["/admin", "Administration"]
  ] as const) {
    await page.goto(route);
    const geometry = await page.getByRole("complementary", { name: label }).evaluate((element) => {
      const styles = getComputedStyle(document.documentElement);
      return {
        stickyTop: Number.parseFloat(getComputedStyle(element).top),
        expectedTop:
          Number.parseFloat(styles.getPropertyValue("--header-height")) +
          Number.parseFloat(styles.getPropertyValue("--space-4"))
      };
    });
    expect(geometry.stickyTop, `${label} sticky offset`).toBe(geometry.expectedTop);
  }
});

for (const width of [1440, 390]) {
  test(`primary pages share one heading-to-content boundary at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    test.setTimeout(60_000);
    const routes = [
      "/pastes",
      "/explore",
      "/pastes/new",
      "/pastes/sample-paste",
      "/account",
      "/help",
      "/admin",
      "/admin/pastes",
      "/admin/users",
      "/admin/users/1",
      "/admin/invitations",
      "/admin/api-keys",
      "/admin/settings",
      "/admin/audit"
    ];

    let origin: { left: number; top: number; right: number } | undefined;
    for (const route of routes) {
      await page.goto(route);
      const heading = page.locator(".page-heading");
      await expect(heading, `${route} should render its page heading`).toBeVisible();
      const geometry = await heading.evaluate((element) => {
        const content = element.nextElementSibling;
        if (!(content instanceof HTMLElement))
          throw new Error("Page heading has no content sibling");
        const headingBox = element.getBoundingClientRect();
        const contentBox = content.getBoundingClientRect();
        return {
          parentClass: element.parentElement?.className,
          edge: { left: headingBox.left, top: headingBox.top, right: headingBox.right },
          titleLeft: element.querySelector("h1")!.getBoundingClientRect().left,
          contentLeft: contentBox.left,
          contentRight: contentBox.right,
          gap: contentBox.top - headingBox.bottom
        };
      });
      expect(String(geometry.parentClass), `${route} should use the shared page layout`).toContain(
        "page-layout"
      );
      origin ??= geometry.edge;
      expect(geometry.edge, `${route} heading grid`).toEqual(origin);
      expect(geometry.titleLeft, `${route} title left edge`).toBe(origin.left);
      expect(geometry.contentLeft, `${route} content left edge`).toBe(origin.left);
      expect(geometry.contentRight, `${route} content right edge`).toBe(origin.right);
      expect(geometry.gap, `${route} heading boundary`).toBeCloseTo(20, 1);
    }

    await page.goto("/pastes");
    await expect(page.locator(".paste-filter-form")).toHaveCSS("border-top-style", "none");
  });
}

for (const width of [1440, 390]) {
  test(`paste lists keep the same heading and search grid at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const geometry = () =>
      page.locator(".paste-workspace-main").evaluate((list) => {
        const selectors = [
          ".page-heading",
          "h1",
          ".paste-filter-toolbar",
          ".paste-search label span",
          ".paste-search input"
        ];
        return selectors.map((selector) => {
          const { x, y, width, height } = list.querySelector(selector)!.getBoundingClientRect();
          return { x, y, width, height };
        });
      });
    await page.goto("/pastes");
    await expect(page.getByRole("heading", { name: "My pastes" })).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    const workspace = await geometry();
    await page.locator(".primary-nav").getByRole("link", { name: "Explore" }).click();
    await expect(page.getByRole("heading", { name: "Explore" })).toBeVisible();
    const explore = await geometry();
    // The title can have a different available width; its origin must not move.
    expect(explore[1]).toMatchObject({ x: workspace[1]!.x, y: workspace[1]!.y });
    expect([explore[0], ...explore.slice(2)]).toEqual([workspace[0], ...workspace.slice(2)]);
  });
}

test("filter expansion preserves the search toolbar boundary", async ({ page }) => {
  await page.goto("/pastes");
  const toolbar = page.locator(".paste-filter-toolbar");
  const before = await toolbar.evaluate((element) => element.getBoundingClientRect().bottom);
  await page.getByRole("button", { name: /^Filters/ }).click();
  const after = await toolbar.evaluate((element) => element.getBoundingClientRect().bottom);
  expect(after).toBe(before);
  await expect(toolbar).toHaveCSS("border-bottom-style", "solid");
});

test("filter selects follow their widest option instead of their grid track", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/pastes");
  await page.getByRole("button", { name: /^Filters/ }).click();

  const measurements = await page.locator(".list-filter-select select").evaluateAll((selects) =>
    selects.map((element) => {
      const select = element as HTMLSelectElement;
      const style = getComputedStyle(select);
      const canvas = document.createElement("canvas");
      const context = canvas.getContext("2d")!;
      context.font = style.font;
      const textWidth = Math.max(
        ...[...select.options].map((option) => context.measureText(option.text).width)
      );
      const fixedWidth =
        Number.parseFloat(style.paddingLeft) +
        Number.parseFloat(style.paddingRight) +
        Number.parseFloat(style.borderLeftWidth) +
        Number.parseFloat(style.borderRightWidth);
      return {
        actual: select.getBoundingClientRect().width,
        textAndBox: textWidth + fixedWidth,
        track: (select.closest(".advanced-filter-grid")!.getBoundingClientRect().width - 36) / 4
      };
    })
  );

  for (const measurement of measurements) {
    // Native select chrome (principally the disclosure arrow) is browser-owned.
    expect(measurement.actual).toBeGreaterThanOrEqual(measurement.textAndBox + 12);
    expect(measurement.actual).toBeLessThanOrEqual(measurement.textAndBox + 48);
  }
  expect(measurements.some((measurement) => measurement.actual < measurement.track)).toBe(true);
});

test("standard form controls use the shared control height", async ({ page }) => {
  await page.goto("/pastes/new");
  await expect(page.getByRole("textbox", { name: "Paste content" })).toBeVisible();
  const heights = await page
    .locator(
      '.form-grid input:not([type="checkbox"]):not([type="radio"]):not([type="file"]), .form-grid select'
    )
    .evaluateAll((elements) => elements.map((element) => element.getBoundingClientRect().height));
  expect(new Set(heights)).toEqual(new Set([40]));
  const controlTops = await page
    .locator(".type-field > select, .language-picker > input")
    .evaluateAll((elements) => elements.map((element) => element.getBoundingClientRect().top));
  expect(controlTops[0]).toBe(controlTops[1]);
});

test("checkbox rows retain native control geometry", async ({ page }) => {
  await mockApi(page, false);
  await page.goto("/login");
  const remember = page.getByRole("checkbox", { name: "Keep me signed in" });
  await expect(remember).toBeVisible();
  const geometry = await remember.evaluate((input) => {
    const control = input.getBoundingClientRect();
    const label = input.closest("label")!;
    return {
      display: getComputedStyle(label).display,
      width: control.width,
      height: control.height
    };
  });
  expect(geometry.display).toBe("flex");
  expect(geometry.width).toBeLessThanOrEqual(20);
  expect(geometry.height).toBeLessThanOrEqual(20);
});

test("form controls and composite editors share one complete focus ring", async ({ page }) => {
  await page.goto("/pastes/new");

  const focusRing = async (selector: string) =>
    page.locator(selector).evaluate((element) => {
      const style = getComputedStyle(element);
      return { color: style.outlineColor, style: style.outlineStyle, width: style.outlineWidth };
    });
  const expectedFocusColor = async () =>
    page.evaluate(() => {
      const probe = document.createElement("span");
      probe.style.color = "var(--color-focus-ring)";
      document.body.append(probe);
      const color = getComputedStyle(probe).color;
      probe.remove();
      return color;
    });

  await page.getByLabel("Title").focus();
  const inputRing = await focusRing(".title-field input");

  await page.getByRole("textbox", { name: "Paste content" }).focus();
  const textEditorRing = await focusRing(".content-editor-text");
  await expect(page.locator(".content-editor-text textarea")).toHaveCSS("outline-style", "none");

  await page.getByRole("combobox", { name: "Type", exact: true }).selectOption("markdown");
  const richContent = page.locator(
    '.rich-text-editor[data-editor-ready="true"] .rich-text-content'
  );
  await expect(richContent).toBeVisible();
  await richContent.focus();
  const richEditorRing = await focusRing(".content-editor-rich");
  await expect(richContent).toHaveCSS("outline-style", "none");

  expect(inputRing).toEqual({ color: await expectedFocusColor(), style: "solid", width: "2px" });
  expect(textEditorRing).toEqual(inputRing);
  expect(richEditorRing).toEqual(inputRing);

  await page.evaluate(() => {
    document.documentElement.dataset.colorScheme = "dark";
  });
  await page.getByLabel("Title").focus();
  const darkRing = await focusRing(".title-field input");
  expect(darkRing).toEqual({ color: await expectedFocusColor(), style: "solid", width: "2px" });
  expect(darkRing.color).not.toBe(inputRing.color);
});

test("disabled form controls and action buttons share one visual state", async ({ page }) => {
  const appearance = (selector: string) =>
    page.locator(selector).evaluate((element) => {
      const style = getComputedStyle(element);
      return {
        background: style.backgroundColor,
        border: style.borderColor,
        color: style.color,
        cursor: style.cursor,
        opacity: style.opacity
      };
    });

  await page.goto("/pastes/new");
  await page.getByRole("combobox", { name: "Type", exact: true }).selectOption("markdown");
  const language = await appearance("#language-input");

  await page.goto("/pastes");
  const move = await appearance('.folder-picker-trigger:has-text("Move")');
  expect(language).toEqual(move);
  expect(language).toMatchObject({ cursor: "not-allowed", opacity: "1" });
});

test("interactive control families use consistent hover states", async ({ page }) => {
  const appearance = (locator: Locator) =>
    locator.evaluate((element) => {
      const style = getComputedStyle(element);
      return { background: style.backgroundColor, border: style.borderColor, color: style.color };
    });

  await page.goto("/pastes");
  const ordinary = page.getByRole("button", { name: "Filters" });
  const selectedSegment = page.getByRole("button", { name: "Normal", exact: true });
  const segment = page.getByRole("button", { name: "Compact", exact: true });
  const segmentTrack = page.getByRole("group", { name: "Paste view" });
  const ordinaryBefore = await appearance(ordinary);
  await ordinary.hover();
  const ordinaryHover = await appearance(ordinary);
  const selectedSegmentBefore = await appearance(selectedSegment);
  await selectedSegment.hover();
  expect(await appearance(selectedSegment)).toEqual(selectedSegmentBefore);
  const segmentBefore = await appearance(segment);
  const segmentTrackAppearance = await appearance(segmentTrack);
  await segment.hover();
  const segmentHover = await appearance(segment);

  await page.goto("/pastes/new");
  const select = page.getByRole("combobox", { name: "Type", exact: true });
  const selectBefore = await appearance(select);
  await select.hover();
  const selectHover = await appearance(select);
  const attachmentZone = await appearance(
    page.getByRole("group", { name: "Attachment drop zone" })
  );
  const chooseFiles = page.getByRole("button", { name: "Choose files" });
  await chooseFiles.hover();
  const chooseFilesHover = await appearance(chooseFiles);
  await select.selectOption("markdown");
  const toolbar = page.getByRole("button", { name: "Bold" });
  const toolbarBefore = await appearance(toolbar);
  await toolbar.hover();
  const toolbarHover = await appearance(toolbar);

  await page.goto("/admin/invitations");
  const tab = page.getByRole("link", { name: "History" });
  const tabBefore = await appearance(tab);
  await tab.hover();
  const tabHover = await appearance(tab);

  expect(ordinaryHover.background).not.toBe(ordinaryBefore.background);
  expect(toolbarHover.background).toBe(ordinaryHover.background);
  expect(ordinaryHover.border).toBe(ordinaryBefore.border);
  expect(toolbarHover.border).toBe(toolbarBefore.border);
  expect(segmentHover.background).toBe(ordinaryHover.background);
  expect(segmentHover.background).not.toBe(segmentTrackAppearance.background);
  expect(segmentHover.border).toBe(segmentBefore.border);
  expect(selectHover.background).toBe(selectBefore.background);
  expect(selectHover.border).not.toBe(selectBefore.border);
  expect(chooseFilesHover.background).toBe(ordinaryHover.background);
  expect(chooseFilesHover.background).not.toBe(attachmentZone.background);
  expect(tabHover.color).not.toBe(tabBefore.color);
});

test("paste editor uses the page width without stretching metadata controls", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/pastes/new");
  await expect(page.getByRole("textbox", { name: "Paste content" })).toBeVisible();

  const geometry = await page.locator("main, .editor, .form-grid > *").evaluateAll(
    (elements, mainSelector) =>
      elements.map((element) => {
        const box = element.getBoundingClientRect();
        const style = element.matches(mainSelector) ? getComputedStyle(element) : null;
        return {
          left: box.left,
          right: box.right,
          width: box.width,
          paddingLeft: style ? Number.parseFloat(style.paddingLeft) : 0,
          paddingRight: style ? Number.parseFloat(style.paddingRight) : 0
        };
      }),
    "main"
  );
  const [main, editor, ...controls] = geometry;

  expect(editor.left).toBe(main.left + main.paddingLeft);
  expect(editor.right).toBe(main.right - main.paddingRight);
  expect(controls.slice(0, 4).map((control) => control.width)).toEqual([140, 260, 200, 140]);
  expect(controls[4]?.left).toBe(controls[0]?.left);
  expect(controls[4]?.width).toBe(140);
  expect(controls[5]?.left).toBe(controls[1]?.left);
  expect(controls[6]?.left).toBe(controls[2]?.left);
  expect(controls[6]?.width).toBe(120);
  expect(controls[1]!.left - controls[0]!.right).toBe(12);
  expect(controls[5]!.left - controls[4]!.right).toBe(12);
  const readLimitWidths = await page.locator(".read-limit-field").evaluate((field) => ({
    field: field.getBoundingClientRect().width,
    input: field.querySelector("input")!.getBoundingClientRect().width
  }));
  expect(readLimitWidths).toEqual({ field: 120, input: 120 });
});

test("editable and read-only code share the same typography", async ({ page }) => {
  await mockApi(page, true);
  await page.goto("/pastes/new");
  const editorTypography = await page
    .getByRole("textbox", { name: "Paste content" })
    .evaluate((element) => {
      const style = getComputedStyle(element);
      return {
        family: style.fontFamily,
        size: style.fontSize,
        lineHeight: style.lineHeight
      };
    });

  await page.goto("/pastes/sample-paste");
  const viewerTypography = await page.locator(".paste-code .content").evaluate((element) => {
    const style = getComputedStyle(element);
    return {
      family: style.fontFamily,
      size: style.fontSize,
      lineHeight: style.lineHeight
    };
  });

  expect(editorTypography).toEqual(viewerTypography);
});

test("segmented controls retain standard and intrinsic compact sizes", async ({ page }) => {
  await page.goto("/pastes");
  const standard = page.locator(".library-view-switch");
  await expect(standard).toBeVisible();
  await expect(standard).toHaveCSS("height", "40px");

  await page.goto("/pastes/new");
  await page.locator(".form-grid select").first().selectOption("markdown");
  const compact = page.locator(".rich-text-mode");
  await expect(compact).toBeVisible();
  const geometry = await page
    .locator(".content-editor-rich, .rich-text-mode, .rich-editor-pane")
    .evaluateAll(([editor, control, pane]) => ({
      editorWidth: editor!.getBoundingClientRect().width,
      controlWidth: control!.getBoundingClientRect().width,
      controlHeight: control!.getBoundingClientRect().height,
      controlToEditorGap:
        pane!.getBoundingClientRect().top - control!.getBoundingClientRect().bottom
    }));
  expect(geometry.controlHeight).toBe(30);
  expect(geometry.controlWidth).toBeLessThan(geometry.editorWidth / 2);
  expect(geometry.controlToEditorGap).toBe(8);
});
