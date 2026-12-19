import { expect, request as createRequest, test, type APIRequestContext } from "@playwright/test";

const credentials = {
  username: "test-admin",
  password: "correct horse battery staple"
};

async function login(client: APIRequestContext): Promise<string> {
  const response = await client.post("/api/v1/session", { data: credentials });
  expect(response.ok()).toBe(true);
  return (await response.json()).csrf_token;
}

async function createKey(
  client: APIRequestContext,
  csrf: string,
  scopes: string[]
): Promise<string> {
  const response = await client.post("/api/v1/account/api-keys", {
    headers: { "X-CSRF-Token": csrf },
    data: { name: `real-stack-${crypto.randomUUID()}`, scopes }
  });
  expect(response.status()).toBe(201);
  return (await response.json()).token;
}

test("browser authentication enforces CSRF and bearer scopes", async ({ request }) => {
  const csrf = await login(request);

  const rejected = await request.post("/api/v1/account/api-keys", {
    data: { name: "missing-csrf", scopes: ["paste:read"] }
  });
  expect(rejected.status()).toBe(403);
  expect(await rejected.json()).toMatchObject({ status: 403 });

  const token = await createKey(request, csrf, ["paste:read", "paste:list"]);
  const bearer = await createRequest.newContext({
    baseURL: "http://127.0.0.1:4174",
    extraHTTPHeaders: { Authorization: `Bearer ${token}` }
  });
  try {
    expect((await bearer.get("/api/v1/pastes?owner=me")).ok()).toBe(true);
    const denied = await bearer.post("/api/v1/pastes", {
      headers: { "Idempotency-Key": crypto.randomUUID() },
      data: { body: { format: "text", content: "denied", language: "plaintext" } }
    });
    expect(denied.status()).toBe(403);
    expect(await denied.json()).toMatchObject({ status: 403 });
  } finally {
    await bearer.dispose();
  }
});

test("owner settings stay behind a browser-session boundary and produce audit history", async ({
  request
}) => {
  const csrf = await login(request);
  const settingsResponse = await request.get("/api/v1/admin/settings");
  expect(settingsResponse.ok()).toBe(true);
  const original = await settingsResponse.json();

  const token = await createKey(request, csrf, ["user:manage"]);
  const bearer = await createRequest.newContext({
    baseURL: "http://127.0.0.1:4174",
    extraHTTPHeaders: { Authorization: `Bearer ${token}` }
  });
  try {
    expect((await bearer.get("/api/v1/admin/settings")).status()).toBe(403);
  } finally {
    await bearer.dispose();
  }

  const withoutCsrf = await request.put("/api/v1/admin/settings", {
    data: { ...original, site_name: "Disposable Racebin" }
  });
  expect(withoutCsrf.status()).toBe(403);

  const updated = await request.put("/api/v1/admin/settings", {
    headers: { "X-CSRF-Token": csrf },
    data: { ...original, site_name: "Disposable Racebin" }
  });
  expect(updated.ok()).toBe(true);
  expect((await updated.json()).site_name).toBe("Disposable Racebin");

  const audit = await request.get("/api/v1/admin/audit-events");
  expect(audit.ok()).toBe(true);
  expect(await audit.json()).toEqual(
    expect.objectContaining({
      items: expect.arrayContaining([
        expect.objectContaining({ action: "instance.settings_changed", target_type: "instance" })
      ])
    })
  );

  const restored = await request.put("/api/v1/admin/settings", {
    headers: { "X-CSRF-Token": csrf },
    data: original
  });
  expect(restored.ok()).toBe(true);
});

test("Help examples form complete commands and their JSON works against Racebin", async ({
  page
}) => {
  const csrf = await login(page.request);
  const token = await createKey(page.request, csrf, ["paste:read", "paste:write"]);
  await page.goto("/help");
  const commands = page.locator("article pre code");
  await expect(commands.first()).toBeVisible();
  for (const command of await commands.allTextContents()) {
    const lines = command.split("\n");
    expect(lines[0]).toContain("curl ");
    for (const line of lines.slice(0, -1)) expect(line.endsWith("\\")).toBe(true);
    expect(lines.at(-1)?.endsWith("\\")).toBe(false);
  }
  // Never execute documentation as shell code or send credentials to an example URL.
  async function body(title: string) {
    const example = page
      .locator("article")
      .filter({ has: page.getByRole("heading", { name: title, exact: true }) });
    const text = await example.locator("code").innerText();
    const data = text.match(/-d '([^']+)'/);
    if (!data) throw new Error("Missing JSON in Help: " + title);
    return JSON.parse(data[1]);
  }
  const client = await createRequest.newContext({
    baseURL: "http://127.0.0.1:4174",
    extraHTTPHeaders: { Authorization: `Bearer ${token}` }
  });
  try {
    const created = await client.post("/api/v1/pastes", { data: await body("Create a paste") });
    expect(created.status()).toBe(201);
    const updated = await client.patch("/api/v1/pastes/" + (await created.json()).id, {
      headers: { "If-Match": "*" },
      data: await body("Update a paste")
    });
    expect(updated.ok()).toBe(true);
  } finally {
    await client.dispose();
  }
});

test("idempotent creation and conditional updates preserve protocol state", async ({ request }) => {
  const csrf = await login(request);
  const token = await createKey(request, csrf, ["paste:read", "paste:write", "paste:delete"]);
  const bearer = await createRequest.newContext({
    baseURL: "http://127.0.0.1:4174",
    extraHTTPHeaders: { Authorization: `Bearer ${token}` }
  });
  try {
    const idempotencyKey = crypto.randomUUID();
    const input = {
      title: "Protocol state",
      body: { format: "text", content: "initial", language: "plaintext" },
      visibility: "private"
    };
    const created = await bearer.post("/api/v1/pastes", {
      headers: { "Idempotency-Key": idempotencyKey },
      data: input
    });
    expect(created.status()).toBe(201);
    const paste = await created.json();
    const etag = created.headers().etag;
    expect(etag).toMatch(/^".+"$/);

    const replay = await bearer.post("/api/v1/pastes", {
      headers: { "Idempotency-Key": idempotencyKey },
      data: input
    });
    expect(replay.ok()).toBe(true);
    expect(replay.headers()["idempotency-replayed"]).toBe("true");
    expect((await replay.json()).id).toBe(paste.id);

    const stale = await bearer.patch(`/api/v1/pastes/${paste.id}`, {
      headers: { "If-Match": '"stale"' },
      data: { title: "Changed" }
    });
    expect(stale.status()).toBe(412);

    const updated = await bearer.patch(`/api/v1/pastes/${paste.id}`, {
      headers: { "If-Match": etag },
      data: { title: "Changed" }
    });
    expect(updated.ok()).toBe(true);
    expect(updated.headers().etag).not.toBe(etag);
    expect((await updated.json()).title).toBe("Changed");
  } finally {
    await bearer.dispose();
  }
});

test("multipart attachment creation supports final-read download grants", async ({ request }) => {
  const csrf = await login(request);
  const token = await createKey(request, csrf, ["paste:read", "paste:write"]);
  const bearer = await createRequest.newContext({
    baseURL: "http://127.0.0.1:4174",
    extraHTTPHeaders: { Authorization: `Bearer ${token}` }
  });
  const anonymous = await createRequest.newContext({ baseURL: "http://127.0.0.1:4174" });
  try {
    const created = await bearer.post("/api/v1/pastes", {
      headers: { "Idempotency-Key": crypto.randomUUID() },
      multipart: {
        title: "Final read attachment",
        format: "text",
        content: "download once",
        language: "plaintext",
        visibility: "unlisted",
        read_limit: "1",
        file: {
          name: "example.txt",
          mimeType: "text/plain",
          buffer: Buffer.from("attachment body")
        }
      }
    });
    expect(created.status()).toBe(201);
    const paste = await created.json();
    expect(paste.attachments).toHaveLength(1);

    const rejectedRetryKey = await anonymous.post(`/api/v1/pastes/${paste.id}/reads`, {
      headers: { "Idempotency-Key": crypto.randomUUID() }
    });
    expect(rejectedRetryKey.status()).toBe(400);
    const consumed = await anonymous.post(`/api/v1/pastes/${paste.id}/reads`);
    expect(consumed.ok()).toBe(true);
    expect(consumed.headers()["read-token"]).toBeTruthy();
    const finalRead = await consumed.json();
    expect(finalRead.attachments[0].url).toContain("read_token=");

    const download = await anonymous.get(finalRead.attachments[0].url);
    expect(download.ok()).toBe(true);
    expect(await download.text()).toBe("attachment body");

    const exhausted = await anonymous.post(`/api/v1/pastes/${paste.id}/reads`);
    expect(exhausted.status()).toBe(404);
  } finally {
    await bearer.dispose();
    await anonymous.dispose();
  }
});

test("multi-file creation and later uploads publish complete bytes in selection order", async ({
  request
}) => {
  const csrf = await login(request);
  function batch(start: number, count: number) {
    const form = new FormData();
    const expected = Array.from({ length: count }, (_, offset) => {
      const index = start + offset;
      const filename = `example-${index}.txt`;
      const content = `${index}: ${"x".repeat((index + 1) * 8192)}`;
      form.append("file", new Blob([content], { type: "text/plain" }), filename);
      return { filename, content };
    });
    return { form, expected };
  }

  // Exceed the promotion concurrency bound to exercise more than one batch.
  const initial = batch(0, 7);
  initial.form.set("visibility", "private");
  const created = await request.post("/api/v1/pastes", {
    headers: { "X-CSRF-Token": csrf, "Idempotency-Key": crypto.randomUUID() },
    multipart: initial.form
  });
  expect(created.status()).toBe(201);
  const paste = await created.json();
  expect(paste.attachments.map((file: { filename: string }) => file.filename)).toEqual(
    initial.expected.map((file) => file.filename)
  );

  const additional = batch(7, 3);
  const uploaded = await request.post(`/api/v1/pastes/${paste.id}/attachments`, {
    headers: { "X-CSRF-Token": csrf, "If-Match": created.headers().etag },
    multipart: additional.form
  });
  expect(uploaded.status()).toBe(201);
  const metadata = await request.get(`/api/v1/pastes/${paste.id}`);
  expect(metadata.status()).toBe(200);
  expect(metadata.headers().etag).toBe(uploaded.headers().etag);
  const current = await metadata.json();
  const expected = [...initial.expected, ...additional.expected];
  expect(current.attachments.map((file: { filename: string }) => file.filename)).toEqual(
    expected.map((file) => file.filename)
  );
  await Promise.all(
    current.attachments.map(async (file: { url: string }, index: number) => {
      const downloaded = await request.get(file.url);
      expect(downloaded.status()).toBe(200);
      expect(await downloaded.text()).toBe(expected[index].content);
    })
  );
  const [administrative, personal] = await Promise.all([
    request.get("/api/v1/admin/pastes", { params: { q: paste.id } }),
    request.get("/api/v1/pastes", { params: { owner: "me", q: paste.id } })
  ]);
  expect(administrative.status()).toBe(200);
  expect(personal.status()).toBe(200);
  const [adminPage, personalPage] = await Promise.all([administrative.json(), personal.json()]);
  expect(adminPage.items).toHaveLength(1);
  expect(adminPage.items[0].owner_username).toBe(credentials.username);
  expect(personalPage.items).toHaveLength(1);
  expect(personalPage.items[0]).not.toHaveProperty("owner_username");
});
test("administrators can inspect and revoke individual browser sessions", async ({ request }) => {
  const csrf = await login(request);
  const { user } = await (await request.get("/api/v1/session")).json();
  const path = "/api/v1/admin/users/" + user.id + "/sessions";
  const list = await request.get(path);
  expect(list.status()).toBe(200);
  const { items } = await list.json();
  const current = items.find((item: { current: boolean }) => item.current);
  expect(current.login_ip).toBeTruthy();
  expect(current.client_label).toBeTruthy();
  expect(JSON.stringify(items)).not.toMatch(/token|csrf/);
  const url = path + "/" + current.id;
  expect((await request.delete(url)).status()).toBe(403);
  expect((await request.delete(url, { headers: { "X-CSRF-Token": csrf } })).status()).toBe(204);
  expect((await (await request.get("/api/v1/session")).json()).authenticated).toBe(false);
});
