// Check documented requests without executing shell snippets or contacting a site.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL("../" + path, import.meta.url), "utf8");
const guide = read("docs/api.md");
const { paths } = JSON.parse(read("openapi/openapi.json"));
const canonical = (path) => path.replace(/\{[^}]+\}|PASTE_ID/g, "{}");
const routes = new Map(Object.entries(paths).map(([path, item]) => [canonical(path), item]));

function check(method, url) {
  const { pathname, searchParams } = new URL(url, "https://example.com");
  const path = canonical(decodeURIComponent(pathname.slice("/api/v1".length)));
  const operation = routes.get(path)?.[method.toLowerCase()];
  assert(operation, `Undocumented operation in docs/api.md: ${method} ${pathname}`);
  for (const name of searchParams.keys()) {
    assert(
      operation.parameters?.some((p) => p.in === "query" && p.name === name),
      `Unknown query parameter on ${method} ${pathname}: ${name}`
    );
  }
}

const references = [...guide.matchAll(/\b(GET|POST|PUT|PATCH|DELETE) (\/api\/v1\/[\w/{}-]+)/g)];
assert(references.length, "No API references found");
for (const [, method, path] of references) check(method, path);

const examples = [...guide.matchAll(/^```sh\n([\s\S]*?)^```/gm)];
assert(examples.length, "No shell examples found");
for (const [, block] of examples) {
  for (const command of block.split(/^curl /m).slice(1)) {
    const url = command.match(/https:\/\/example\.com\/api\/v1\/[^\s'"]+/)?.[0];
    assert(url, "Expected an example.com API URL in: " + command);
    const explicit = command.match(/-X (\w+)/)?.[1];
    const posts = /\s(-F|-d|--data-binary)\s/.test(command);
    check(explicit ?? (posts ? "POST" : "GET"), url);
    for (const [, data] of command.matchAll(/-d '([^']+)'/g)) JSON.parse(data);
  }
}
for (const [, body] of guide.matchAll(/^```json\n([\s\S]*?)^```/gm)) JSON.parse(body);
console.log("API documentation matches the committed OpenAPI routes and query parameters.");
