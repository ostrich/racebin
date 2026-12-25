# HTTP API

Racebin exposes its supported resource API under `/api/v1`. The discovery
document is available at `/api/v1`, and the generated OpenAPI 3.1 contract is
at `/api/v1/openapi.json`. The API contract version is independent of the
Racebin server release version.

## Authentication

Create an API key from **Account → API keys**, then send it as a bearer token:

```sh
curl -H 'Authorization: Bearer YOUR_API_KEY' \
  https://example.com/api/v1/pastes?owner=me
```

Browser sessions use the session cookie and `X-CSRF-Token`. API clients should
use bearer authentication and do not send CSRF tokens. Creating a paste requires
authentication.

The browser session cookie is HTTP-only, uses path `/` and `SameSite=Lax`, and
is marked `Secure` unless the explicitly unsafe development option is enabled.
Persistent sessions additionally receive a 30-day cookie lifetime. Native and
automation clients should prefer bearer keys rather than emulating browser
cookies.

API keys have explicit scopes. The complete, machine-readable scope requirement
for an ordinary owner API key is exposed as `x-racebin-scopes` in OpenAPI.
Ownership requirements and administrative alternatives are separate from that
list; operations with nontrivial alternatives expose
`x-racebin-authorization`. Discovery also returns the supported scope catalog.
The user-facing scopes are `paste:read`, `paste:write`, `paste:delete`,
`paste:list`, `upload:read`, `upload:list`, `upload:write`, and `upload:delete`;
administrative keys can additionally use `paste:manage`, `upload:manage`,
`user:manage`, `invitation:manage`, and `api_key:manage`. Administrative scopes
require the key owner to remain an enabled administrator. Demotion disables
these keys; they cannot be reactivated while the owner remains non-administrative.

Owner-only endpoints for settings, administrator roles, ownership transfer,
and audit events deliberately accept browser sessions only. They are still
part of the JSON API used by the bundled UI, but there is no owner API-key
scope. `POST /session/reauthenticate` establishes the short recent-password
window required by role changes and ownership transfer.

All `/api/v1` responses use `Cache-Control: private, no-store`, including errors,
one-time credentials, raw content, and attachment downloads. Clients may keep
their own explicitly managed in-memory state, but browser/shared HTTP caches
must not retain API responses. Content-hashed browser assets remain cacheable.

Errors use `application/problem+json` with `type`, `title`, `status`, and
`detail` fields. The `type` is a stable Racebin URN suitable for programmatic
classification; clients should not branch on the human-readable title or
detail.

## Origins and browser routes

Racebin's built-in deployment model is same-origin: it does not emit CORS
headers. A browser application hosted on another origin therefore needs an
operator-controlled reverse proxy policy. Enabling credentialed cross-origin
requests is a deployment security decision and is intentionally not enabled by
Racebin itself. CORS does not restrict native, command-line, or server-side API
clients.

The OpenAPI document covers `/api/v1` resources only. Human-facing routes such
as `/pastes/{id}`, `/login`, and `/help` belong to the bundled web application
and are not stable API operations. The server uses an explicit SPA route
allowlist; unknown web and API routes return 404 rather than silently rendering
the application shell.

## Discovery

- `GET /api/v1/capabilities` reports the server and API versions,
  authentication methods, scopes, accepted formats and upload media types,
  visibility modes, upload limits, and other input limits. When
  `RACEBIN_PUBLIC_URL` is configured, it also reports canonical `web_base_url`
  and `api_base_url` values; otherwise those fields are omitted rather than
  inferred from untrusted request headers.
- `GET /api/v1/languages` lists syntax identifiers, display labels and aliases.
  For example, `bat`, `cmd` and `dos` select `batch` (Windows Batch).
  Listing by language includes older pastes saved using an alias. Use `bash`
  or `shell` for a shell script and `console` for a terminal transcript.
  Unknown identifiers remain valid and display as plain text. Use `plaintext`
  to disable highlighting. `auto` requests best-effort detection, not a search
  across the entire catalog; specify uncommon languages explicitly.
- `GET /healthz` reports whether the process is running.
- `GET /readyz` reports whether the database is available.

The same probes are represented inside the API contract as
`GET /api/v1/health` and `GET /api/v1/readiness`. All four return an empty
`204 No Content` response when successful.

The OpenAPI document describes every supported operation, parameter, request
media type, response status, response header, and named response schema. It is
the authoritative contract for generated clients. Browser-only navigation and
editor state are deliberately absent from it; the Svelte application consumes
the same resource API as any other client.

## Standalone uploads

Hosting is independent of paste attachments. Check `hosting` in a browser
session for grants, per-kind limits and shared quota. A personal bearer key
needs `upload:write` **and** its owner must have the relevant hosting grant.
Each POST creates one independent upload. Use a distinct Idempotency-Key per
file and reuse it for an identical retry while that upload exists.

```sh
curl https://example.com/api/v1/uploads \
  -H "Authorization: Bearer $RACEBIN_API_KEY" \
  -F kind=image -F file=@photo.jpg -F title=Sunset

curl 'https://example.com/api/v1/uploads?kind=file&filename=notes.txt' \
  -H "Authorization: Bearer $RACEBIN_API_KEY" \
  -H 'Content-Type: application/octet-stream' -H 'Accept: text/plain' \
  --data-binary @notes.txt
```

Multipart uses form fields only; binary requests use query metadata. Set
`visibility` to `unlisted` (default) or `private`, and optionally supply
`expires_at` in RFC 3339 format. JSON includes `url` (viewer), `direct_url`
(original inline image or forced file download), `download_url`, and
`thumbnail_url` for images. Accepting text/plain returns just the direct
URL. Set the public URL for absolute links; otherwise resolve paths against
the site origin. For ShareX or Plasma Share Uploader, use a multipart POST
with binary field `file`, static `kind` and a bearer header. Do not put
credentials in shared links.

For hosted images, recipients see `<id>.<extension>` as the filename. The
owner can still search the original name and see it with a session or
`upload:read` key. Use the returned URLs rather than constructing them from
`filename`: image downloads use `/f/<id>.<extension>`, and older download
links containing the original name no longer work. Share pages and inline
image URLs are unchanged. Explicit titles and embedded image metadata remain
visible to recipients. Generic files retain their original download names.

Standalone images and files share a private folder library, independent of
paste folders. Use `GET /upload-folders` with `upload:list` for folders,
per-folder `upload_count`, `total_count` and `unfiled_count` (excluding expired
uploads). Use `POST /upload-folders` or `PATCH /upload-folders/{folder_id}`
with `{"name":"Examples"}` to create or rename one. Folder mutations require
the owner's session or a personal key with `upload:write`.

- On creation, pass `folder_id` as a multipart field or binary request query
  parameter. Omit it for Uncategorized. Identical retries retain the existing
  upload even if it has since been moved.
- Filter the owner's list by `folder_id` or `unfiled=true`, never both.
  Only the owner can organize uploads. Folder assignments aren't shared.
- Set `folder_id` on an individual PATCH to move an upload; null clears it.
  To move 1–100 distinct uploads atomically, use `PATCH /uploads` with
  `{"ids":["IMAGE_ID","FILE_ID"],"folder_id":12}`.
- `DELETE /upload-folders/{folder_id}` leaves its uploads uncategorized.
  Both bulk moves and folder deletion return `{uploads:[{id,etag}]}` with
  replacement entity tags. Bytes, visibility and shared URLs don't change.

- GET `/uploads` with `upload:list` lists your uploads, not other users'
  unlisted links. Use `kind=image` or `kind=file`, `q`, `sort`, and paging.
- GET `/uploads/{id}` reads metadata. Private metadata, thumbnails and bytes
  require the owner's session, the owner's `upload:read` key or management
  access. Unlisted links grant access to anyone who has the URL.
- PATCH `/uploads/{id}` with `upload:write` changes title, visibility or
  expiration (null clears expiration). DELETE requires `upload:delete`.
  Send the quoted ETag verbatim in If-Match for both. Bytes are immutable.
- `upload:manage` permits administrative access, including GET
  `/admin/uploads?owner_id=42`. PUT `/admin/users/{id}/hosting` requires
  user management authority and replaces both switches and the quota.
  Only the site owner can change administrator hosting permissions.

## Create a paste

The canonical JSON representation uses a tagged `body`:

```sh
curl -X POST https://example.com/api/v1/pastes \
  -H 'Authorization: Bearer YOUR_API_KEY' \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: a-new-unique-value' \
  -d '{
    "title": "Example",
    "body": {
      "format": "text",
      "content": "const answer = 42;",
      "language": "javascript"
    },
    "visibility": "unlisted"
  }'
```

Rich text uses canonical GitHub-Flavored Markdown on the wire:

```json
{"body":{"format":"markdown","content":"# Scene\n\nText"}}
```

Markdown source is the canonical stored representation. Responses also include
the server's sanitized `rendered_html` and `plain_text` projection. Raw HTML
other than the `<br>` hard breaks needed inside Markdown table cells and embedded
images are rejected; links support HTTP, HTTPS, email, and relative URLs.

Racebin also accepts `text/plain`, `text/markdown`, `text/html`, URL-encoded
forms, and multipart forms at the same endpoint. Creation query parameters are
accepted only with the three raw text media types; JSON, URL-encoded, and
multipart requests must carry all creation fields in their body. Raw uploads
use their request body as content and can put the remaining metadata in the
query string, which makes a generic uploader
configuration straightforward:

A multipart creation must contain nonempty paste content, at least one file,
or both. Text-only multipart requests remain available when attachment uploads
are disabled; only an actual file part is rejected in that configuration.

```sh
curl -X POST \
  'https://example.com/api/v1/pastes?title=Example&visibility=unlisted&language=javascript' \
  -H 'Authorization: Bearer YOUR_API_KEY' \
  -H 'Content-Type: text/plain' \
  -H 'Accept: text/plain' \
  --data-binary @example.js
```

With `Accept: text/plain`, creation returns only the paste URL. It is absolute
when `RACEBIN_PUBLIC_URL` is set. Otherwise, resolve the returned path against
the server origin. JSON is the default.
`Idempotency-Key` is optional but recommended for retried uploads;
reuse with different content returns `409 Conflict`.
Replays return the current resource, not a snapshot of the original body, and
therefore require current non-consuming content access. A write-only key can
create a private paste but receives `403` when replaying its creation; include
`paste:read` when private creation retries must retrieve the response.

The raw media type determines the representation: `text/plain` creates plain
text and may use the `language` query parameter, `text/markdown` creates
canonical Markdown, and `text/html` imports supported markup into Markdown.
HTML import sanitizes input first. It supports headings, inline formatting,
links, lists and task checkboxes, code blocks, and simple tables with cell
breaks. It does not preserve arbitrary styling, merged cells, or images.
Raw requests therefore do not accept `content`
or `format` query parameters. A new paste must contain non-empty text/rich-text
content or at least one attachment. Create fields may be omitted but may not be
JSON `null`.

Multipart creation is atomic from the caller's perspective and requires
nonempty text or rich-text content, at least one file, or both. Text fields use
the JSON field names and every attachment uses a repeated `file` part:

```sh
curl -X POST https://example.com/api/v1/pastes \
  -H 'Authorization: Bearer YOUR_API_KEY' \
  -F 'title=Build output' \
  -F 'visibility=private' \
  -F 'content=See attached logs.' \
  -F 'file=@build.log' \
  -F 'file=@report.txt'
```

`expires_at` is RFC 3339. `expires_in` is a lifetime in seconds. They
cannot be combined. Zero explicitly disables expiration; omitting both applies
the instance default.

All timestamps returned by the public API use RFC 3339 strings, including
paste, folder, invitation, API-key, and administrative-account timestamps.
Unix timestamps remain an internal storage detail and are never exposed by the
supported wire contract.

## Read a paste

`GET /api/v1/pastes/{id}` returns metadata without incrementing the read count.
It deliberately does not consume a limited paste.

`POST /api/v1/pastes/{id}/reads` normally increments the read count and applies
the paste's read limit. When the paste owner is authenticated through a browser
session, viewing their own paste is non-consuming: it does not change the read
count, last-read timestamp, revision, or read-limit state. API-key reads retain
normal API read semantics.

`POST /api/v1/pastes/{id}/reads` performs a read and returns content. Send an
`Idempotency-Key` when retrying an authenticated read. The retry receipt is
bound to the current browser session or API key; use a fresh key for each
logical read and reuse it only for that read's retries. Anonymous readers must
omit this header: there is no credential to bind a replay to, so an exhausted
anonymous read cannot be retried. Owners and administrators receive a
`source_url`; retrieving that URL does not consume a read.

For a permitted read of a read-limited paste, Racebin returns a short-lived
follow-up grant in the `Read-Token` response header. JSON responses also include
that grant in the raw, attachment, and archive URLs. The header makes it
available to clients requesting `text/plain` or `text/html` as well. It remains
valid for 15 minutes so the reader can retrieve related content after receiving
the paste.

An idempotently replayed consuming read returns the original logical result
without incrementing the read count again. Read keys are scoped to the credential and paste;
the same key on a different paste identifies a separate read.

## Raw content

`GET /api/v1/pastes/{id}/raw` returns native plain text or canonical Markdown
without the Racebin interface. For an ordinary visible paste,
this is a stable, shareable URL and does not increment the read count. Private
pastes still require authentication.

For a read-limited paste, first perform the deliberate `POST .../reads`
operation. Its response includes a `raw_url` containing the same short-lived
`read_token` used for post-read attachment access. This prevents crawlers,
link previews, and browser prefetching from consuming a limited read merely by
following a raw URL. The owner may use the stable raw URL without consuming a
read.

## Attachments, archives, and QR output

Add files to an existing owned paste with
`POST /api/v1/pastes/{id}/attachments`. The request is multipart, every file
uses the repeated `file` field, and `If-Match` is required:

```sh
curl -X POST https://example.com/api/v1/pastes/PASTE_ID/attachments \
  -H 'Authorization: Bearer YOUR_API_KEY' \
  -H 'If-Match: "paste-PASTE_ID-r1"' \
  -F 'file=@example.txt'
```

The response contains the created attachment metadata and a replacement
`ETag`. Attachment deletion also requires `If-Match` and returns the new ETag.
Downloads authorize against the parent paste; a final-read `read_token` grants
temporary access after the paste itself has been consumed.

`GET /api/v1/pastes/{id}/archive` streams the paste content and all attachments
as a ZIP archive; archive input is limited to 64 MiB.
`GET /api/v1/pastes/{id}/qr` returns a PNG QR code when QR output is enabled
and a canonical public URL is configured. Binary response bodies are streams,
not JSON byte arrays. Consult OpenAPI for the precise media types, response
headers, and authorization alternatives.

## Update and delete

Paste responses include an `ETag`. Mutating an existing paste requires
`If-Match`, preventing one client from silently overwriting another client's
changes:

```sh
curl -X PATCH https://example.com/api/v1/pastes/PASTE_ID \
  -H 'Authorization: Bearer YOUR_API_KEY' \
  -H 'If-Match: "paste-PASTE_ID-r3"' \
  -H 'Content-Type: application/json' \
  -d '{"title":"Revised title"}'
```

Use `DELETE /api/v1/pastes/{id}` with the same conditional header. `If-Match: *`
is available when the caller explicitly accepts overwriting the current
revision.

Attachment uploads and deletions return the paste's new `ETag`. Bulk folder
moves and folder deletion return `{pastes:[{id,etag}]}` with a replacement ETag
for every affected paste, so clients can continue with a conditional mutation
without first refetching each resource.

In paste updates, omitted fields remain unchanged. `folder_id: null` makes the
paste unfiled, `expires_at: null` removes expiration, and `read_limit: null`
makes reads unlimited. The `title`, `body`, and `visibility` fields cannot be
`null`; send a replacement value or omit them. Administrative user updates
likewise accept only non-null `enabled` and `role` values.

## Lists and folders

`GET /api/v1/pastes` returns `{items, pagination}`. Common query parameters are:

- `q`, `page`, and `page_size`
- `owner=me`, `visibility`, `format`, and `language`
- `folder_id`, `unfiled`, and `has_attachments`
- `created_after`, `created_before`, `expiration`, and `read_limit`
- `min_reads`, `max_reads`, `min_size_bytes`, and `max_size_bytes`
- `sort` and `direction`

Pages are one-based. `page` defaults to `1`; `page_size` defaults to `30` and
must be between `1` and `100`. Results default to `sort=created&direction=desc`.
Valid sort fields are `created`, `modified`, `title`, `reads`, `expires`, and `size`, and
direction is `asc` or `desc`.

`q` performs a case-insensitive search over paste ID, title, content, language,
and attachment filename; administrative listings also search owner usernames.
Body search and excerpts require content-read permission. Limited-read content
is excluded unless the caller has the owner/administrator non-consuming read
exemption; searches never spend a read or disclose a body through match results.
List-only keys can still retrieve private metadata, but not its body or excerpt.
`owner` currently accepts `me`. Folder filters require `owner=me`, and
`folder_id` cannot be combined with `unfiled=true`. Creation-time and numeric
range endpoints are inclusive. `expiration` accepts `never` or `scheduled`, and
`read_limit` accepts `unlimited` or `limited`. Minimum values cannot exceed
their corresponding maximum values.

Metadata reads return `PasteMetadataResource`, which deliberately has no body.
Creating, updating, consuming, or retrieving source content returns
`PasteResource`, where `body` is required. This distinction lets generated
clients represent an intentionally omitted body without treating it as an
arbitrary missing field.

Folder endpoints are `GET/POST /folders` and `PATCH/DELETE /folders/{id}`. Move
owned pastes as a collection operation:

```http
PATCH /api/v1/pastes
Content-Type: application/json

{"ids":["PASTE_ID"],"folder_id":12}
```

Use `null` as `folder_id` to move pastes out of a folder.

Administrative paste listing uses the same filters, pagination envelope, and
paste summary representation at `GET /api/v1/admin/pastes`. Its summaries add
owner information rather than exposing the server's internal storage model.

The other potentially growing collections use the same `{items, pagination}`
envelope and one-based `page`/`page_size` parameters. User-owned and
administrative API-key lists support `search`, `status`, `sort`, and
`direction`; administrative user lists support username search plus role,
status, sort, and direction; invitation history and the owner audit log support
server-side search. The OpenAPI operation for each list defines its exact enum
values and default order.

The owner-session-only `GET /api/v1/admin/audit-events` includes an `actions`
map of stable identifiers to descriptions alongside `items` and `pagination`.
Use `actor`, `affected`, or `involving` for exact case-insensitive usernames
(the last matches either side), `action` for an identifier, and `category`,
`method`, or `outcome` to narrow results. The RFC 3339 bounds `created_after`
and `created_before` are inclusive and exclusive respectively. Search matches
action labels and IDs, names, targets, client IPs and bulk group IDs. A change
in `details` can be a pair of `before` and `after` values; older records may
contain only a value. Clients should tolerate missing historical metadata.

`GET /api/v1/admin/summary` remains available to external dashboards. Its
storage figure covers pastes and their attachments, not standalone uploads. Clients do not need to download entire user,
invitation, paste, or audit collections to build a dashboard. Administrative
paste results and API-key results include `owner_username`, avoiding a second
unbounded user-list request to label each row.

Folders remain an intentionally small, non-paginated navigation collection.
The per-user maximum applies independently to each library and is published as `max_folders_per_user` by
`GET /api/v1/capabilities`; creation returns `folder_limit` after that bound is
reached.

### Account administration

- `GET /admin/users` also accepts boolean `image_hosting`, `file_hosting` and
  `password_change_required`. Sort by `storage` for paste bytes, `uploads`
  for upload count or `upload_storage` for upload bytes.
- `PATCH /admin/users` accepts e.g. `{"user_ids":[3,4],"action":"enable_images"}`.
  One action applies atomically to 1–100 distinct ordinary accounts. Self,
  administrators and the owner are excluded. Actions are `enable`, `disable`,
  `sign_out`, `enable_images`, `disable_images`, `enable_files` and
  `disable_files`. Quotas are not changed. Requires `user:manage`.
- `GET /admin/users/{id}/sessions` lists active browser sessions with login
  address, browser/OS hint, timestamps and a current-session flag.
  `DELETE /admin/users/{id}/sessions/{session_id}` ends one session.
  Both require a managing administrator's browser session. The existing
  revoke-all operation still accepts authorized bearer keys.
- `GET /admin/api-keys` accepts exact `owner_id` and `scope` filters.
  Paste list items include an `etag` to pass unchanged in `If-Match`.

## Content conversion

`POST /api/v1/content-conversions` converts between plain text and Markdown:

```json
{
  "source":{"format":"text","content":"Scene heading\n\nDialogue"},
  "target_format":"markdown"
}
```

The server validates converted Markdown against the same limits as a saved
paste. Plain-text output keeps list markers, task state, and line breaks;
table cells are separated with tabs. This projection is intended for reading,
not as a lossless way to store or reconstruct the original markup.

Rendered HTML is derived and never becomes a competing stored representation.
