import { expect, test } from "@playwright/test";
import routeManifest from "../../src/navigation/routes.json" with { type: "json" };

const spaRouteSamples = routeManifest.map((route) =>
  route.path
    .replace(":uploadId", "example")
    .replace(":userId:int", "42")
    .replace(":pasteId", "example")
    .replace(":token", "token")
);

test("the compiled server serves every canonical browser route", async ({ request }) => {
  for (const path of spaRouteSamples) {
    const response = await request.get(path);
    expect(response.status(), path).toBe(200);
    expect(response.headers()["content-type"], path).toContain("text/html");
  }
});

test("compiled frontend creates and reads a paste through a disposable backend", async ({
  page,
  request
}) => {
  const capabilitiesResponse = await request.get("/api/v1/capabilities");
  expect(capabilitiesResponse.ok()).toBe(true);
  const capabilities = await capabilitiesResponse.json();
  expect(capabilities).toMatchObject({
    server_version: expect.any(String),
    api_version: "v1",
    web_base_url: "http://127.0.0.1:4174",
    api_base_url: "http://127.0.0.1:4174/api/v1",
    attachment_upload_media_types: ["multipart/form-data"]
  });
  expect(capabilities.paste_create_media_types).toEqual(
    expect.arrayContaining(["application/json", "text/plain", "multipart/form-data"])
  );

  await page.goto("/login");
  await page.getByLabel("Username").fill("test-admin");
  await page.getByLabel("Password").fill("correct horse battery staple");
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page).toHaveURL(/\/pastes$/);

  await page.getByRole("link", { name: "New paste", exact: true }).click();
  await page.getByLabel("Title").fill("Disposable stack smoke test");
  await page.getByLabel("Paste content").fill("const verified = true;");
  await page.getByRole("button", { name: "Create paste" }).click();

  await expect(page).toHaveURL(/\/pastes\/[^/]+$/);
  await expect(page.getByRole("heading", { name: "Disposable stack smoke test" })).toBeVisible();
  await expect(page.locator("code.hljs")).toContainText("const verified = true;");
});

test("rich-text structures survive visual editing, persistence, and server rendering", async ({
  page
}) => {
  await page.goto("/login");
  await page.getByLabel("Username").fill("test-admin");
  await page.getByLabel("Password").fill("correct horse battery staple");
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page).toHaveURL(/\/pastes$/);

  await page.goto("/pastes/new");
  await page.getByLabel("Title").fill("Rich-text round-trip test");
  await page.getByRole("combobox", { name: "Type", exact: true }).selectOption("markdown");
  await expect(page.locator('.rich-text-editor[data-editor-ready="true"]')).toBeVisible();
  await page.getByRole("button", { name: "Markdown", exact: true }).click();
  const source = page.getByRole("textbox", { name: "Paste content" });
  const markdown = [
    "3. Third",
    "4. Fourth",
    "",
    "- [x] Complete",
    "- [ ] Pending",
    "",
    "| Line | Tail |",
    "| --- | --- |",
    "| first<br>second | one\\|two |",
    "",
    "~~*struck*~~ and ``a`b``",
    "",
    "Last"
  ].join("\n");
  await source.fill(markdown);
  await page.getByRole("button", { name: "Visual", exact: true }).click();
  await page.getByRole("button", { name: "Markdown", exact: true }).click();
  await expect(source).toHaveValue(markdown);
  await page.getByRole("button", { name: "Visual", exact: true }).click();
  const last = page.locator(".rich-text-editor p").filter({ hasText: "Last" });
  await last.click();
  await page.keyboard.press("End");
  await page.keyboard.type(" edited");
  await page.getByRole("button", { name: "Markdown", exact: true }).click();
  const edited = await source.inputValue();
  expect(edited).toContain("Last edited");
  await page.getByRole("button", { name: "Create paste" }).click();

  await expect(page).toHaveURL(/\/pastes\/[^/]+$/);
  await expect(page.locator(".rich-text-viewer ol")).toHaveAttribute("start", "3");
  await expect(page.locator(".rich-text-viewer input[type=checkbox]")).toHaveCount(2);
  await expect(page.locator(".rich-text-viewer td br")).toHaveCount(1);
  await expect(page.locator(".rich-text-viewer td").last()).toHaveText("one|two");
  await expect(page.locator(".rich-text-viewer del")).toHaveText("struck");
  await expect(page.locator(".rich-text-viewer code")).toHaveText("a`b");
  const pasteId = new URL(page.url()).pathname.split("/").at(-1)!;
  const stored = await page.request.get(`/api/v1/pastes/${pasteId}/source`);
  expect(stored.ok()).toBe(true);
  expect((await stored.json()).body.content).toBe(edited);
});

test("hosting grants, independent uploads and private links survive disabling creation", async ({
  page,
  request
}) => {
  const client = page.request;
  const auth = await client.post("/api/v1/session", {
    data: { username: "test-admin", password: "correct horse battery staple" }
  });
  expect(auth.ok()).toBe(true);
  const { user, csrf_token } = await (await client.get("/api/v1/session")).json();
  const headers = { "X-CSRF-Token": csrf_token };
  async function grant(enabled: boolean) {
    const updated = await client.put("/api/v1/admin/users/" + user.id + "/hosting", {
      headers,
      data: { file_hosting: enabled, image_hosting: enabled, upload_quota_bytes: 5368709120 }
    });
    expect(updated.status(), await updated.text()).toBe(204);
  }
  await grant(true);
  try {
    await page.goto("/uploads");
    const browse = page.locator(".library-folder-controls .folder-picker-trigger").first();
    await browse.click();
    await page.getByRole("button", { name: "New folder" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Folder name").fill("Project assets");
    await dialog.getByRole("button", { name: "Create folder" }).click();
    await expect(page.getByRole("heading", { name: "Project assets" })).toBeVisible();
    const folderId = new URL(page.url()).searchParams.get("folder_id")!;
    expect(folderId).toMatch(/^\d+$/);
    await expect(page.locator("main").getByRole("link", { name: "Upload images" })).toHaveAttribute(
      "href",
      "/uploads/new?kind=image&folder_id=" + folderId
    );
    await page.locator(".new-menu summary").click();
    await expect(
      page.locator(".new-menu").getByRole("link", { name: "Upload files" })
    ).toBeVisible();
    await page.keyboard.press("Escape");
    await page.locator("main").getByRole("link", { name: "Upload files", exact: true }).click();
    const folder = page.getByRole("combobox", { name: "Folder", exact: true });
    await expect(folder).toHaveValue(folderId);
    await page.getByLabel("Choose files").setInputFiles(
      ["one.txt", "two.txt"].map((name) => ({
        name,
        mimeType: "text/plain",
        buffer: Buffer.from(name)
      }))
    );
    await page.getByRole("button", { name: "Upload", exact: true }).click();
    const links = page.getByLabel("Share links", { exact: true });
    await expect(links).toBeVisible();
    const urls = (await links.inputValue()).split("\n");
    expect(urls).toHaveLength(2);
    for (const [i, name] of ["one.txt", "two.txt"].entries()) {
      const meta = await (
        await request.get(urls[i]!.replace("/uploads/", "/api/v1/uploads/"))
      ).json();
      expect(meta.filename).toBe(name);
      expect(meta).not.toHaveProperty("folder_id");
      expect((await (await client.get("/api/v1/uploads/" + meta.id)).json()).folder_id).toBe(
        Number(folderId)
      );
      expect(await (await request.get(meta.direct_url)).text()).toBe(name);
    }
    await page.goto("/uploads/new?kind=image");
    const png = await page.locator("h1").screenshot();
    await page
      .getByLabel("Choose files")
      .setInputFiles({ name: "image.png", mimeType: "image/png", buffer: png });
    await expect
      .poll(() =>
        page.locator(".upload-thumb").evaluate((image: HTMLImageElement) => image.naturalWidth)
      )
      .toBeGreaterThan(0);
    await page.getByRole("button", { name: "Upload", exact: true }).click();
    await page.getByLabel("Link format").selectOption("Direct link");
    const direct = await page.getByLabel("Share link", { exact: true }).inputValue();
    expect((await (await request.get(direct)).body()).equals(png)).toBe(true);
    await page.goto("/uploads");
    await page.locator(".upload-card input").first().check();
    await page
      .locator(".upload-card input")
      .last()
      .click({ modifiers: ["Shift"] });
    await expect(page.getByRole("button", { name: "Copy share links" })).toBeVisible();
    await page.getByRole("button", { name: "Move", exact: true }).click();
    await page.getByRole("button", { name: "Project assets 2" }).click();
    await expect(page.getByRole("button", { name: "Move", exact: true })).toBeDisabled();
    await browse.click();
    await page.getByRole("button", { name: "Project assets 3" }).click();
    await expect(page.getByRole("heading", { name: "Project assets" })).toBeVisible();
    await expect(page.locator(".upload-card")).toHaveCount(3);
    expect((await (await request.get(direct)).body()).equals(png)).toBe(true);
    await page.getByLabel("View", { exact: true }).selectOption("list");
    await page.reload();
    await expect(page.getByLabel("View", { exact: true })).toHaveValue("list");
    await grant(false);
    await page.goto("/uploads");
    await expect(page.getByRole("link", { name: "Upload images" })).toHaveCount(0);
    await page.getByRole("link", { name: /image.png/ }).click();
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await expect(folder).toHaveValue(folderId);
    await folder.selectOption("");
    await page.getByLabel("Visibility").selectOption("private");
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expect(page.getByText("Private links require sign-in.")).toBeVisible();
    expect((await request.get(direct)).status()).toBe(404);
    expect((await client.get(direct)).status()).toBe(200);
    await page.setViewportSize({ width: 375, height: 790 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      375
    );
  } finally {
    await grant(false);
    const { items: folders } = await (await client.get("/api/v1/upload-folders")).json();
    for (const item of folders)
      await client.delete("/api/v1/upload-folders/" + item.id, { headers });
    const { items } = await (await client.get("/api/v1/uploads")).json();
    for (const item of items)
      await client.delete("/api/v1/uploads/" + item.id, {
        headers: { ...headers, "If-Match": item.etag }
      });
  }
});
