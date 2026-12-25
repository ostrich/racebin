// No npm install or browser required. Always use a fresh local SQLite instance.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const binary = resolve(
  process.argv[2] ??
    (process.platform === "win32" ? "target/debug/racebin.exe" : "target/debug/racebin"),
);
const bind = "127.0.0.1";
const probe = createServer().listen(0, bind);
await once(probe, "listening");
const { port } = probe.address();
await new Promise((resolve) => probe.close(resolve));
const origin = `http://${bind}:${port}`;
const dir = await mkdtemp(join(tmpdir(), "racebin native "));
const env = Object.fromEntries(
  Object.entries(process.env).filter(([key]) => !/^RACEBIN_/i.test(key)),
);
Object.assign(env, {
  RACEBIN_DATA_DIR: dir,
  RACEBIN_BIND: bind,
  RACEBIN_PORT: String(port),
  RACEBIN_PUBLIC_URL: origin,
  RACEBIN_INSECURE_COOKIE: "true",
});

async function check(path, status, options = {}) {
  const url = new URL(path, origin);
  assert.equal(url.origin, origin);
  const response = await fetch(url, {
    redirect: "error",
    signal: AbortSignal.timeout(10000),
    ...options,
  });
  assert.equal(response.status, status, `${path}: expected HTTP ${status}, got ${response.status}`);
  return response;
}

async function smoke(server, credentials) {
  for (let attempt = 0; ; attempt++) {
    assert.equal(server.exitCode, null, "Server exited before readiness");
    try {
      await check("/readyz", 204);
      break;
    } catch (error) {
      if (attempt >= 100 || error.cause?.code !== "ECONNREFUSED") throw error;
      await delay(100);
    }
  }
  await check("/healthz", 204);
  assert.match(await (await check("/", 200)).text(), /id="app"/);

  const json = { "Content-Type": "application/json" };
  const login = await check("/api/v1/session", 200, {
    method: "POST",
    headers: json,
    body: JSON.stringify(credentials),
  });
  const cookie = login.headers
    .getSetCookie()
    .map((value) => value.split(";")[0])
    .join("; ");
  const { user, csrf_token } = await (
    await check("/api/v1/session", 200, { headers: { cookie } })
  ).json();
  const headers = { cookie, "X-CSRF-Token": csrf_token };
  const content = "Native paste: café\nSecond line";
  const paste = await (
    await check("/api/v1/pastes", 201, {
      method: "POST",
      headers: { ...headers, ...json },
      body: JSON.stringify({ visibility: "private", body: { format: "text", content } }),
    })
  ).json();
  const source = await check(`/api/v1/pastes/${paste.id}/source`, 200, { headers });
  assert.equal((await source.json()).body.content, content);

  await check(`/api/v1/admin/users/${user.id}/hosting`, 204, {
    method: "PUT",
    headers: { ...headers, ...json },
    body: JSON.stringify({
      file_hosting: true,
      image_hosting: false,
      upload_quota_bytes: 104857600,
    }),
  });
  const bytes = Buffer.from([0, 10, 13, 10, 26, 128, 255]);
  const body = new FormData();
  body.set("kind", "file");
  body.set("file", new Blob([bytes]), "native test.bin");
  const upload = await (
    await check("/api/v1/uploads", 201, { method: "POST", headers, body })
  ).json();
  const download = await check(upload.download_url, 200);
  assert.deepEqual(Buffer.from(await download.arrayBuffer()), bytes);
  console.log("Health, frontend, authentication, paste and binary upload round trips passed.");
}

try {
  const credentials = { username: "test-admin", password: randomUUID() };
  const passwordFile = join(dir, "password");
  await writeFile(passwordFile, credentials.password, { mode: 0o600 });
  execFileSync(
    binary,
    ["account", "create", credentials.username, "--admin", "--password-file", passwordFile],
    { env, stdio: "inherit", timeout: 30000 },
  );
  await rm(passwordFile);
  const server = spawn(binary, [], { env, stdio: "inherit" });
  const closed = once(server, "close");
  try {
    await smoke(server, credentials);
  } finally {
    server.kill("SIGKILL");
    await closed;
  }
} finally {
  await rm(dir, { recursive: true, force: true, maxRetries: 5 });
}
