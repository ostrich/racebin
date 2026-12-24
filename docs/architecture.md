# Architecture

This document describes how Racebin is structured, how its major components
interact, and where new behavior belongs. It reflects the current
implementation rather than a future design.

## Design goals

Racebin is designed as a small, self-hosted application with a simple
operational footprint. The architecture favors:

- one deployable server binary;
- a stable HTTP API shared by the browser application and other clients;
- SQLite for small installations and PostgreSQL for installations that need
  it;
- explicit authorization and transactional invariants in the backend;
- a frontend that can provide an application-like editing experience without
  requiring a separate JavaScript server; and
- portable, inspectable storage rather than mandatory external services.

The application is intentionally not divided into independently deployed
services. Its internal layers provide separation of concerns while remaining
part of one process.

### Lifecycle modeling

Racebin uses small, local state models rather than a shared state-machine
framework. Persisted SQL states and public API representations are unchanged by
these internal models. Independent dimensions, such as an account's role and
password-change requirement, should not be flattened into a giant global enum.

| Workflow | State owner and transition rules |
| --- | --- |
| Paste creation and idempotency | `pastes/lifecycle.rs` distinguishes complete, owned pending, and replayed creations. Only pending creations carry rollback/completion ownership. `pastes/publication.rs` coordinates staged uploads and rollback. Completed replays are read-only; only pending operations can recover publication. Persisted idempotency states are parsed as a closed set. |
| Attachment lifecycle | `upload_storage.rs` owns staged, promoted, and committed uploads. A lease is either on one path or transferring between two protected paths. Only promoted uploads can commit; dropping an uncommitted upload removes its bytes. |
| Editor saving | `app/editorWorkflow.ts` models saving content, uploading attachments, partial attachment failure, completion, and failure. Partial failure retains the saved paste/revision; retry must not create another paste. |
| Limited reads and capabilities | `pastes/lifecycle.rs` decides exempt versus counted/final reads. Capability expiry belongs to the logical read, so a receipt replay cannot extend its lifetime. SQL transactions continue to own consumption and grant revocation. |
| Navigation | `navigation/transaction.ts` owns resolving, publishing, waiting, finalizing, complete, and cancelled phases. Only publication accepts readiness holds; sealing waits for all outstanding holds. Superseded transactions release their waiters without finalizing another route. |
| Editor conversion | `ConversionState` distinguishes conversion, preview confirmation, and visual-editor validation. Conversion and save operations cannot start over each other; cancelled or failed conversion preserves the original content and format. |
| Browser authentication | `app/session.ts` owns bootstrap, stable anonymous/authenticated state, authentication, refresh, and logout. Operation generations prevent an obsolete response from resurrecting a replaced session. Changing identities clears cached data. |
| Dirty forms | `navigation/guards.ts` owns idle, armed, and confirming states. Concurrent navigation requests share a confirmation. An old form's response cannot authorize discarding a replacement form, and acceptance alone does not disarm the mounted form. |
| Requests and cached queries | `app/pageLoader.ts` distinguishes pending, cancelled, and settled requests and permanently disposes component-owned loaders. `app/queryCache.ts` distinguishes ready values from in-flight loads with optional previous values. Cache invalidation and request replacement retain separate generation ownership. |
| Account security | `accounts/lifecycle.rs` models active/disabled accounts and user/admin/owner roles. Domain transitions validate owner protection and administrator succession before SQL changes; session/reset-token revocation and privileged-key disabling remain in the same transaction as the account update. |

New transitions should have focused tests for valid paths, rejected ordering,
stale completion, and cleanup ownership. Database/filesystem and browser tests
remain necessary: testing a local transition model alone does not establish
cross-resource correctness.

### Async work and hot paths

Independent count and page queries run concurrently for paste, folder, user,
invitation, API-key, and audit listings. API-key page scope loading depends on
the selected IDs, but does not wait for the independent total count. These
listings are not transactional snapshots: concurrent mutations can change a
page and its count, just as with separate sequential queries. The administration
summary instead uses one aggregate statement for one snapshot and round trip.
Administrative paste pages select owner names with the page itself rather than
issuing a follow-up owner lookup; ordinary listings do not populate that field.

Authentication reads API-key metadata and scopes in one statement. Session and
key activity timestamps are refreshed at most once per five-minute interval;
recent credentials skip the UPDATE entirely, rather than issuing a write that
SQL will discard. Conditional UPDATE predicates still protect concurrent
refreshes. Identity and policy reads can overlap, but resource access remains
behind the authorization and feature checks. `owner=me` listings skip the
irrelevant public-discovery settings lookup entirely. Paste creation uses one multipart
settings snapshot; raw-body parsing overlaps its independent settings read.
Invitation and reset throttling checks filter out expired attempts without
first deleting them; scheduled cleanup owns physical pruning.

File promotions use bounded concurrency (four files), retain selection order,
and drain every started operation before returning an error. File writes must
flush before promotion; metadata publication follows successful promotion.
Ordinary error handling must not cancel a filesystem future and then remove
paths while its underlying operation may still be running.

Do not parallelize SQL operations on one transaction, read-limit consumption,
credential verification and session issuance, authorization-dependent resource
access, ordered multipart streaming, or mutation-then-refresh workflows.
Frontend bootstrap, workspace/dashboard reads, and independent highlighting
already run concurrently; their readiness and stale-result guards remain
separate from request scheduling. Increasing concurrency is not a substitute
for removing redundant queries, and should not require unbounded task spawning.

## System overview

```mermaid
flowchart TB
    subgraph Clients
        Browser["Browser<br/>Svelte application"]
        Client["CLI, desktop,<br/>uploader, or other<br/>API client"]
    end

    subgraph Binary["Racebin server binary"]
        direction TB
        Boundary["Actix HTTP boundary<br/>Routing and middleware<br/>Authentication"]
        Assets["Embedded browser app<br/>HTML, CSS, JavaScript<br/>Fonts"]
        Handlers["API handlers<br/>Request and response<br/>translation"]
        Domain["Domain services<br/>Authorization and<br/>business rules"]
        Persistence["Database infrastructure<br/>Transactions and<br/>SQLx queries"]

        Boundary -->|browser routes and assets| Assets
        Boundary -->|/api/v1| Handlers
        Handlers --> Domain
        Domain --> Persistence
    end

    Database[("SQLite or PostgreSQL")]
    Files[("Attachment data directory")]

    Browser -->|same-origin HTTP| Boundary
    Client -->|HTTP with bearer key| Boundary
    Persistence --> Database
    Handlers -->|upload and download streams| Files
    Domain -->|transactional promotion and cleanup| Files
```

The box around the server components is an important boundary: all of them are
compiled into or run within one process. They are modules, not separately
deployed services. The database and attachment directory together are the
persistent data set.

The browser application never accesses storage directly. After Actix serves
the embedded application, it uses the same `/api/v1` endpoints exposed to
external clients. Actix also serves attachment downloads, archives, and
optional QR codes after the domain layer authorizes the request.

### Request lifecycle

The system diagram shows ownership; the following sequence shows how a normal
API operation moves through those boundaries:

```mermaid
sequenceDiagram
    participant C as Browser or API client
    participant H as Actix boundary and handler
    participant S as Domain service
    participant R as Database infrastructure
    participant D as Database
    participant F as Attachment directory

    C->>H: HTTP request
    H->>H: Parse input and resolve principal
    H->>S: Typed operation
    S->>S: Validate authorization and invariants
    S->>R: Query or transactional write
    R->>D: Backend-specific SQL through SQLx
    D-->>R: Rows or commit result
    R-->>S: Domain data
    opt Upload or download includes attachment bytes
        H->>F: Stream staged upload or authorized download
    end
    opt Mutation promotes or removes attachment bytes
        S->>F: Coordinate file change with metadata transaction
    end
    S-->>H: Domain result or typed error
    H-->>C: JSON, file stream, or problem details
```

Not every request touches every participant. Static assets stop at the HTTP
boundary, metadata-only operations do not touch attachment storage, and CLI
commands may call repository or account operations without passing through
HTTP. The authorization and data invariants remain in the domain/account
layers so these alternate entry points cannot bypass them.

## Runtime composition

`src/main.rs` is deliberately minimal: it installs the asynchronous runtime
and delegates to the library application. `src/app.rs` is the composition
root. The application startup sequence:

1. Dispatches a requested database or account CLI command, if present.
2. Validates server configuration and creates the data directory.
3. Opens the configured database and selects its backend.
4. Applies the matching SQLx migrations.
5. Purges expired records and orphaned attachment directories.
6. Starts an hourly expiration-cleanup task.
7. Constructs one shared `PasteService`.
8. Starts the Actix HTTP server with the configured worker count.

Actix owns the asynchronous runtime. The service and repository are cheap,
cloneable handles shared with each worker; SQLx owns the underlying connection
pool.

The server applies request logging, trailing-slash normalization, JSON and
query parsing limits, and common security headers at the application
boundary.

## Backend layers

The Rust backend is divided by responsibility:

| Layer | Location | Responsibility |
| --- | --- | --- |
| Process and composition | `src/main.rs`, `src/lib.rs`, `src/app.rs`, `src/args.rs` | Minimal executable entry point, reusable library boundary, configuration, server construction, and periodic cleanup |
| HTTP transport | `src/http/` | Routing, request parsing, authentication extraction, status codes, cookies, uploads, downloads, and response serialization |
| Folders | `src/folders.rs` | Private paste and upload libraries, counts, folder management, and bulk moves |
| Paste domain | `src/pastes/` | Paste rules, visibility, ownership, validation, conversion, read limits, attachments, search, and transactional operations |
| Upload domain | `src/uploads/` | Hosting permissions, quota checks, image processing, ownership, listing, publication and reconciliation |
| Accounts and credentials | `src/accounts/` | Users, passwords, sessions, invitations, API keys, scopes, administration, and throttling |
| Instance operations | `src/instance/` | Audit records and runtime settings |
| Database infrastructure | `src/database/` | Backend selection, connection pooling, migrations, database copy, and shared storage primitives |
| Operator CLI | `src/cli/` | Account administration, database copy, and OpenAPI export commands |

HTTP handlers should remain transport adapters. Rules that must also hold for
future transports or CLI callers belong in a paste, account, or instance
operation, not solely in a handler. Database-specific setup and migration
selection belong in the database layer.

`PasteService` is currently the main application service. It owns a
`Database` and accepts a `Principal` representing an anonymous request,
browser session, or API key. This keeps authorization decisions close to the
operations they protect.

### Error boundaries

Domain services and account operations return `DomainResult<T>`. A
`DomainError` retains its category, stable API code, and safe client-facing
message until the HTTP layer converts it to a problem-details response.
Transport handlers must use the common `domain_error` conversion rather than
reconstructing a status or code from an error string.

Raw string errors are limited to boundaries where they are the natural local
representation, including request parsing, rich-text parsing, operator CLI
commands, and repository startup or copy operations. Callers classify those
errors explicitly when they enter the domain layer. There is deliberately no
implicit `String` to `DomainError` conversion, so accidentally discarding a
typed error is a compile-time failure.

## HTTP and API design

The supported resource API lives below `/api/v1`. Conventional liveness and
readiness probes are also exposed as `/healthz` and `/readyz`. API routes are
grouped by resource:

- metadata and runtime configuration;
- sessions and accounts;
- pastes and rich-text conversion;
- attachments, archives, and QR output;
- user-owned API keys; and
- administrative users, invitations, API keys, and paste management.

The API uses JSON for ordinary requests and responses, accepts raw text and
forms for generic uploader compatibility, and uses multipart bodies for atomic
paste-and-file creation. Errors use RFC 9457-style problem details. The
Rust-generated OpenAPI 3.1 contract is exposed at `/api/v1/openapi.json`; a
normalized copy is committed at `openapi/openapi.json` for review and client
generation.

Unknown API routes return JSON errors. Known browser routes receive the SPA
entry document, while unknown non-API paths return a 404. This explicit
allowlist prevents the SPA fallback from disguising arbitrary missing paths.
Those browser routes are an implementation detail of the bundled client rather
than part of the public HTTP API contract.

See [api.md](api.md) for the endpoint contract.

## Authentication and authorization

Racebin supports two authentication mechanisms:

- Browser sessions use an HTTP-only `racebin_session` cookie. The stored
  session contains a separate CSRF token that the frontend sends in the
  `X-CSRF-Token` header for mutations.
- API clients use bearer tokens. Each API key has an explicit set of scopes,
  and bearer-authenticated requests do not use browser CSRF protection.

Racebin does not emit CORS headers and assumes its browser client is served from
the same origin. Cross-origin browser access, when deliberately required, is an
operator-owned reverse-proxy policy. Session cookies are HTTP-only,
`SameSite=Lax`, scoped to `/`, and secure except in explicit insecure-cookie
development mode.

The API scope applies `Cache-Control: private, no-store` to every response,
including authentication failures and file responses, independently of each
handler. Embedded static assets retain their separate cache policy.

The audit writer snapshots usernames and key names rather than depending on
live joins for display. Account access, roles, hosting, bulk operations,
ownership transfers, site settings and invitation redemption write their
events inside the mutation transaction. Other handlers record successful
operations after the mutation and log write failures without replaying the
mutation. The audit log is not a tamper-proof ledger. Never pass credentials,
request bodies, or paste contents to event details.

Passwords are hashed with Argon2id. Session, invitation, and API-key secrets
are random values, and their hashes are used for authentication. Session and
API-key plaintext secrets are never retained. Active invitations additionally
retain their token so an administrator can copy the URL again; the token is
cleared on redemption or revocation, or during the first cleanup after expiry.

Authorization is enforced by both the HTTP and domain layers:

- transport helpers require authentication, CSRF validation, or an
  administrative scope;
- service validation enforces visibility and ownership;
- API-key scopes constrain individual operations; and
- transactional account operations protect the single owner and prevent
  disabling or demoting the last enabled administrator.

The owner is a strict superset of the administrator role. Routine
administration can use browser sessions or explicitly scoped API keys.
Instance configuration, administrator-role changes, ownership transfer, and
audit access are browser-session-only; the most sensitive changes require a
password confirmation no older than ten minutes.

Disabled users cannot authenticate, and disabling an account or changing its
password revokes its sessions. A forced password change limits the session to
the session and password endpoints until the password is replaced.

Session issuance and password changes recheck the exact verified password hash
under the account write lock, so a concurrent reset cannot leave a session from
superseded credentials. Login throttle subjects are bounded, case-sensitive
digests; expired buckets are removed by routine cleanup. Administrative API-key
scopes require a currently enabled administrator both at creation/activation and
authentication. Delegated keys cannot activate scopes they do not hold.

## Data model

The main relational entities are:

| Entity | Purpose and relationships |
| --- | --- |
| `users` | Account identity, password hash, role, owner marker, enabled state, forced-password-change state, and last login |
| `sessions` | Expiring browser credentials and recent-authentication state owned by users; deleted with their user |
| `password_reset_tokens` | One-time, one-hour password recovery hashes created by administrators |
| `invitations` | Expiring, revocable account invitations with creator and redeemer attribution |
| `api_keys` | Hashed bearer credentials, optionally owned by a user |
| `api_key_scopes` | Many-to-one scope assignments deleted with their API key |
| `pastes` | Literal text or canonical Markdown, owner, visibility, expiration, revision, and read-limit state |
| `folders` | Private, flat organizational containers owned by users |
| `attachments` | Ordered attachment metadata owned by a paste |
| `uploads` | Standalone images and files owned by an account, with immutable storage keys, editable metadata and retry fingerprints |
| `idempotency_records` | Expiring create-request results used to make retries safe |
| `paste_read_receipts` | Expiring replay records for idempotent read requests |
| `paste_read_grants` | Short-lived capabilities for raw content and attachment downloads after limited reads |
| `auth_attempts` | Expiring authentication-failure records used for rate limiting |
| `auth_buckets` | Bounded login-attempt reservations with expiring account/address windows |
| `instance_settings` | Singleton database-owned site identity, feature switches, and new-paste defaults |
| `audit_events` | Administrative and credential history; 90-day sign-in/out history |

Rich text is stored as canonical GitHub-Flavored Markdown. Comrak validates it
and derives sanitized HTML and plain text on demand. The visual editor uses Tiptap with a ProseMirror
schema that limits table cells to paragraphs. The Markdown serializer handles
GFM tables, task lists, links and fenced code. Focus and selection do not rewrite
the source. Switching modes retains the editor and undo history until the
Markdown source changes; a changed source is validated before rebuilding the
visual document. The editor model is never persisted.

The browser imports clipboard HTML through Tiptap, using matching Markdown
clipboard text to recover missing table breaks only when the cell text agrees.
For the HTTP API, HTML input is limited to 2 MiB and checked iteratively before
and after Ammonia sanitization (64 levels, 100,000 nodes). htmd converts it
directly to Markdown with handlers for task checkboxes, strikethrough,
zero-based numbering, and breaks inside cells. The same Markdown validation
applies as for authored source. Only legacy database migration reads stored
ProseMirror JSON.

Foreign keys implement ownership cleanup where possible. A deleted user
leaves their pastes intact with a null owner, while their sessions and
user-owned API keys are removed. Deleting a paste removes its attachment
metadata.

Each paste or hosted upload can belong to one private folder. A library
discriminator separates paste folders from upload folders; images and files
share the latter. Names and limits are independent per owner and library.
Moving items or deleting a folder changes their revisions but never their
visibility, URLs, or stored bytes. Folder deletion uncategorizes the items.

## Database abstraction

SQLx's `Any` driver provides the common query interface for SQLite and
PostgreSQL. `Database::open` identifies the backend from the URL and
configures its pool:

- SQLite uses foreign-key enforcement, WAL mode, and a busy timeout.
- PostgreSQL uses its normal transactional and row-locking behavior.

Each backend has a parallel migration directory under `migrations/`. The
migration sets represent the same logical schema while allowing backend
syntax and identity behavior to differ.

Operations with concurrency-sensitive invariants use transactions. The
repository also provides a process-local write lock to serialize critical
write sequences consistently, while PostgreSQL operations use row locks where
appropriate. Examples include consuming a read-limited paste, redeeming an
invitation, preserving the last administrator, and assigning attachment
ordering.

The database-copy command migrates an empty destination, copies all
application rows transactionally, verifies attachment references and row
counts, and resets PostgreSQL identity sequences before committing.

See [database.md](database.md) for backend selection, backups, and migration.

## Standalone hosting

`src/uploads/` owns immutable originals and editable metadata. It shares
streaming and path leases with attachments, not paste rows, read grants,
visibility rules or discovery. The shared quota covers original bytes for
both hosting kinds. A grant authorizes creation, never access to an existing
object. Account authority and API-key scopes still apply after revocation.

The server streams into `uploads/.staging`. Image decoding and orientation
handling for previews run on bounded blocking workers, not request threads.
The original is never re-encoded. Leased promotion to `uploads/originals`
and `uploads/thumbnails` precedes publication. The database insert checks
quota and permissions under the write lock and stores the request fingerprint
and per-owner retry key with the row. Expiration and deletion revoke database
access before file cleanup. Reconciliation reclaims aged orphan files without
touching active leases; a missing thumbnail is rebuilt from the original.

The SPA has separate upload form, viewer and library routes. Administrative
and personal libraries share a page and filtering contract. The transport
uses XMLHttpRequest for per-file progress, sharing the same CSRF, session
recovery, cache invalidation and error handling as fetch requests.

## Attachment storage

Attachment metadata lives in the database, but bytes live below:

```text
<data-dir>/attachments/<paste-id>/<storage-key>
```

User-provided filenames are display metadata and are not used as filesystem
paths. Storage keys are generated identifiers, and path construction rejects
unsafe components.

Uploads are streamed into temporary files while enforcing per-request limits.
After all fields are valid, files are renamed to their final storage keys and
their metadata is inserted. Multipart pastes remain in a durable `pending`
state throughout this process and are invisible to every list, read, search,
download, and administrative aggregate until attachment completion commits.
Cleanup guards remove staged or promoted files when a later step fails.
An in-process upload lease follows each file from staging through promotion and
the attachment-metadata commit. Reconciliation must claim a path before
removing it and skips any path owned by a live upload. After a crash destroys
those leases, reconciliation waits an hour before treating an unreferenced file
as abandoned; promotion also refreshes the final file timestamp so the grace
period begins at promotion rather than at the start of a slow upload. Directory
cleanup rechecks paste existence immediately before removal. Downloads re-check
paste visibility and ownership before opening a file.

The database and attachment directory therefore form one logical data set.
Backups must include both. PostgreSQL does not make attachment storage
external or replicated automatically.

## Frontend architecture

The browser interface is a Svelte 5 single-page application in `web/src`.
TypeScript is used for application code and component scripts.

Racebin does not use SvelteKit. It has a deliberately application-specific
navigation runtime under `web/src/navigation`. The implementation is divided
by responsibility:

- `routes.json` is the canonical browser-route manifest shared with the Rust
  SPA fallback, while `routes.ts` provides typed matching, titles, and access
  metadata;
- `components.ts` is the exhaustive route-to-component registry, loads route
  pages on demand, and prefetches an internal destination after intentional
  pointer or keyboard focus unless the browser requests reduced data use or
  reports a 2G connection;
- `guards.ts` owns the active form's unsaved-change guard and the common
  discard prompt used by links, back/forward navigation, logout, and browser
  unloads;
- `scroll.ts` owns Racebin's namespaced History API state and scroll
  positions; and
- `runtime.ts` executes navigation transactions, access-policy redirects,
  page readiness, history updates, title updates, focus, and scroll
  restoration in a fixed order.

A navigation is resolved before it is published. Authentication,
administrator access, and forced-password-change redirects therefore happen
before a protected page can mount. Once the destination is published, the
route outlet holds its navigation while the page bundle loads and hands that
hold to the mounted page. A page may call `holdNavigation()` while its initial
data loads.
The transaction restores scroll and completes only after all holds are
released and Svelte has rendered. Holds and asynchronous policy decisions are
transaction-scoped, so stale work cannot complete or overwrite a newer
navigation.

Each browser history entry carries its own navigation index and scroll
position without replacing unrelated `history.state` fields. Internal
push/replace navigation starts at the top and moves focus to the page heading;
back/forward navigation restores the saved position without stealing focus.

`App.svelte` is the frontend composition root. It bootstraps application state,
provides the route access policy, and mounts the route outlet. Route identity
normally excludes query parameters, so filter and pagination changes update an
existing page rather than destroying it. New Paste and New Upload deliberately
include their queries in component identity because folder query changes describe
a new form and a confirmed discard must reset the old draft. Route parameters
that identify a different resource also create a new page instance. The home
route's authenticated editor, plain login, and public landing variants are
part of component identity and are loaded independently. Session changes can
therefore replace the home page without redundant navigation or downloading
the other home variants.
`Shell.svelte` owns the shared navigation and page frame. Pages compose
reusable controls from `web/src/components`.

Dirty forms use one lifetime-owned helper. Confirmation does not disarm a
mounted form: the component unregisters only when it is actually destroyed, or
explicitly disarms itself after a successful save. Replaceable page requests
use one generation-aware loader that suppresses stale successes and errors,
coordinates loading state, participates in navigation readiness, and owns
cancellation of both reactive and imperative reloads for the component
lifetime.

Application-wide session and configuration state lives in a small Svelte
store. Initial application bootstrap, session refresh, capabilities refresh,
and language refresh are separate operations so a secondary metadata failure
cannot turn a successful login into an apparent authentication failure. Stable
session-expiration problem types reconcile the global session and redirect to
login; ordinary credential errors do not.

The browser API boundary is divided into generated wire types,
resource-specific normalization, named resource operations, and one private transport under
`web/src/api`. The transport alone performs network requests and owns JSON and
multipart serialization, CSRF, conditional and idempotency headers, protocol
response headers, problem-details errors, and query invalidation. Pages call
named operations and do not construct API paths or wire requests.

The committed, normalized OpenAPI snapshot is generated from the Rust routing
contract, and the TypeScript wire types are generated from that snapshot. CI
regenerates both artifacts, rejects stale output, and rejects direct frontend
network access outside the transport. This makes an API change a coordinated
change to the runtime, contract, generated types, resource client, and tests.

The editor keeps one draft in memory when the server reports an expired
session. `app/pasteDraft.ts` hands it back only to the same account and form
URL after login in that tab. Reloading the tab loses the draft; browser storage
is never used for draft content or files. `app/pasteSubmission.ts` keeps the
creation key stable for an unchanged payload and file selection. An edit that
gets a precondition failure can retry once using a freshly fetched source ETag,
only when views increased and all editable fields, modification time and
attachment IDs match. Upload retries after a successful edit skip the content
update unless the user has made further changes.

The query cache is kept separate from navigation: it deduplicates and retains
resource reads, treats successful reads as fresh for a short bounded interval,
invalidates them after mutations, and lets list pages render cached data while
refreshing stale entries. It trims settled entries to a 64-entry budget without
interrupting outstanding loads. The shared page loader prevents an older
response or error from replacing a newer query, while navigation readiness
determines only when the new page is structurally ready for focus and scroll
restoration. Collection pages own their page envelope, totals, pagination, and
selection; row components emit mutations instead of maintaining shadow copies.

Growing collection endpoints return a common page envelope and perform search,
filtering, ordering, counting, and slicing in SQL. The browser stores those
parameters in the route query string and renders the shared pagination control.
Administrative rows carry the display data they require, such as an owner
username, rather than making the UI fetch an unbounded related collection and
join it in memory. Administration opens on Users. The section layout, filter controls and
page-local selection are shared across management routes. The aggregate summary
remains available for API clients. Account batches run in one transaction,
whereas independent per-resource mutations report partial failures. Session
details require a managing browser session; listing paginates the capped set of
20 active sessions. Only the login address and coarse client label are stored,
not the original user-agent string. Small navigation collections, currently folders, are capped and
publish their limit through server capabilities.

Notable browser-side technologies are:

- **Tiptap/ProseMirror** for structured rich-text editing;
- **Comrak** for server-side CommonMark/GFM validation and rendering;
- **Highlight.js** for syntax highlighting and language detection, loaded
  separately from the lightweight language catalog only when highlighting is
  requested;
- **Inter 4.1** as a bundled variable font for consistent layout across hosts;
- **Vite** for bundling and code splitting;
- **Vitest** with jsdom for unit and component tests; and
- **Playwright** for browser-level workflows.

The shared syntax catalog is `web/src/languages.json`. Rust embeds it for
discovery, alias normalization, and list filtering. The API exposes only
`id`, `label`, and `aliases`. A language's stored ID can differ from its
Highlight.js grammar (for example, HTML uses XML). The browser applies the same
catalog to the picker, editor, viewer, printed code, and Markdown fences.

`web/grammarPlugin.ts` generates literal imports at build time from the catalog.
Entries use the matching Highlight.js grammar unless `grammar` or `module`
overrides it. Use `requires` for additional lazy sublanguages. Only the
`autoDetect` set loads with the highlighter; the editor also recognizes the
Batch prologue `@echo off` and requests its grammar on demand. API detection
uses lightweight server heuristics. Neither executes a server-side JS engine.
When adding syntax, check aliases for conflicts, test representative tokens
and update third-party notices for any new packages.

Large optional features, including rich-text components and uncommon syntax
grammars, are loaded as separate JavaScript chunks. There is still one
application deployment: chunking reduces initial browser work rather than
creating separately deployed frontend services.

### Styling system

`web/src/style.css` is the stylesheet manifest. It declares an explicit CSS
cascade order: `reset`, `tokens`, `foundations`, `components`, `utilities`,
then `overrides`. Import order within a layer cannot accidentally outrank a
later architectural layer.

1. `web/src/styles/base.css` supplies the reset, typography, and document
   frame.
2. `web/src/styles/tokens.css` defines semantic colors, spacing, control
   geometry, radii, page dimensions, sticky offsets, and stacking levels.
   Dark mode changes these tokens rather than restyling individual components.
3. `web/src/styles/primitives.css` defines reusable layout and interaction
   primitives such as stacks, headings, buttons, labeled fields,
   and the control surface used by both native fields and composite widgets.
4. `web/src/styles/shell.css`, `administration.css`, `paste-view.css`, and
   `paste-controls.css` define feature-owned page compositions in explicit
   cascade order.
5. `web/src/styles/code.css`, `rich-text.css`, `uploads.css`, and
   `paste-library.css` contain focused feature styling.
6. `web/src/styles/utilities.css` contains the small, documented set of
   utilities allowed to override component declarations.
7. `web/src/styles/responsive.css` applies the final cross-feature responsive
   adaptations in the `overrides` layer. `print.css` owns print layout.

New UI should use semantic tokens and existing primitives before adding a
component-specific rule. Foundations own baseline geometry and appearance;
component rules describe real variants instead of cancelling foundation
properties. Components own their internal layout, while pages own only the
arrangement between components. Fixed dimensions and sticky offsets must come
from tokens when they participate in shared alignment. This keeps layout
behavior consistent and prevents page-specific overrides from becoming a
second design system. Primary route pages use the shared `page-layout` and
`page-heading` contract so their title origin and
first-content boundary remain consistent even when the content itself uses a
sidebar.

`npm run check:css` applies standards linting and project-specific boundaries:
literal colors and theme selectors are confined to the token sheet,
`!important` is confined to utilities, duplicate declarations and conflicting
property ownership for the same selector are rejected, and the global layer
order is verified. Visual tests exercise the
representative paste workspace in automatic, light, and dark themes at desktop
and mobile sizes. Functional tests additionally assert semantic invariants,
such as a primary action retaining its filled accent treatment.

## Frontend build and embedding

The production build has two stages:

1. Vite compiles the Svelte application into `web/dist`.
2. Cargo builds the server after the frontend exists.

`build.rs` enumerates every file below `web/dist/assets`, determines its
content type, and generates Rust source containing `include_bytes!` entries.
The SPA entry document is included directly by `src/http/assets.rs`. The
resulting executable contains the HTML, CSS, JavaScript, and lazy-loaded
chunks needed by the browser.

Vite content-hashes executable, stylesheet, font, and lazy-chunk names. The
server gives those immutable assets long-lived cache headers, keeps the SPA
entry uncached so deployments are discovered promptly, and compresses
compressible HTTP responses according to the client's accepted encodings.

This provides a single deployable binary and prevents runtime asset-version
mismatches. The tradeoff is that every frontend change requires rebuilding
the Rust binary. Development still uses Vite's local server and mocked API
responses for fast browser tests.

## Content flow

A typical paste creation follows this path:

1. A Svelte form collects plain text or canonical GFM Markdown and optional files.
2. The frontend sends one JSON or multipart request to `/api/v1/pastes`.
3. The HTTP handler resolves the principal and validates CSRF or API-key
   authentication.
4. `PasteService` validates content, visibility, language, expiration, read
   limits, ownership, and Markdown structure.
5. The multipart parser streams files to staging while calculating their
   digests and enforcing configured size, field, and attachment-count limits.
6. SQLx records the paste as pending, independently records any idempotency
   state, and records attachment metadata after promotion.
7. Completion atomically makes the paste visible and completes any keyed retry
   record. Equivalent completion attempts are successful no-ops.
8. The browser navigates to the paste view and reads it through the same
   API available to other clients.

`GET /api/v1/pastes/{id}` is metadata-only.
`POST /api/v1/pastes/{id}/reads` atomically updates the read count. Authenticated
browser-session owners are exempt when viewing their own pastes, so routine
owner previews do not affect analytics or consume read limits. A final read
tombstones the paste instead of immediately deleting its row and issues a
15-minute capability for its files; an idempotent replay may reproduce that
capability but cannot extend its original deadline. Cleanup later removes the
tombstone and storage. Owner and administrator source reads do not consume the
paste.
Revisions and ETags protect update and delete operations from lost updates.
Paste edits and attachment mutations revoke earlier read grants and read replay
receipts in the same transaction. Grant-based retrieval validates the grant and
loads content/attachments under the mutation lifecycle lock. A saved grant
therefore cannot expose a later private revision. List excerpts and body search
follow the same non-consuming content policy, independently of metadata-list
permission. Idempotent creation replays require current content access because
they return the current resource rather than an immutable response snapshot.

## Background work and cleanup

Racebin performs a cleanup pass at startup and then hourly. It:

- deletes expired pastes;
- deletes abandoned pending paste creations and their attachment data;
- deletes consumed paste tombstones after the attachment-grant window;
- deletes expired idempotency records, read receipts, and follow-up read grants;
- deletes expired sessions and password-reset tokens;
- deletes stale authentication-attempt records and 90-day-old login/logout audit events;
- clears expired invitation tokens while retaining invitation history indefinitely;
- removes stale upload-staging and unreferenced promoted files after a grace
  period; and
- removes attachment directories belonging to deleted or unknown pastes after
  rechecking current database state.

This is an in-process task rather than a separate worker service. If Racebin
is stopped, cleanup resumes at the next startup.

## Deployment model

The normal production topology is:

```text
HTTPS reverse proxy
        |
Racebin system service
        |
        +-- SQLite file or PostgreSQL server
        |
        +-- local attachment data directory
```

The reverse proxy terminates TLS and forwards requests without rewriting paths.
Racebin remains a single service even when it uses PostgreSQL; attachments
continue to live in the configured data directory.

The repository includes a systemd unit and example environment file under
`packaging/`, plus an Arch `PKGBUILD`. They are packaging examples rather
than requirements of the runtime architecture.

Running multiple Racebin replicas would require shared attachment storage and
careful review of operations that currently rely on a process-local write
lock. The supported simple deployment is one Racebin process with multiple
Actix workers.

See the [setup guide](setup.md) for build and installation instructions,
configuration, systemd, Nginx and Caddy examples, trusted-proxy behavior, TLS,
upgrades, and troubleshooting.

## Testing strategy

Tests are organized around architectural boundaries:

- database unit tests cover storage helpers and query behavior;
- a shared backend contract runs against SQLite and PostgreSQL;
- concurrency tests exercise read limits, invitations, one-time password
  resets, administrator invariants, and attachment ordering;
- migration tests verify startup and schema behavior;
- copy tests cover complete transfers, validation, rollback, and PostgreSQL
  sequence continuation;
- HTTP integration tests cover sessions, CSRF, API-key scopes, visibility,
  ownership, administration, and files;
- Vitest covers frontend routing, formatting, and components; and
- Playwright covers critical browser workflows with deterministic API
  fixtures and exercises authentication, CSRF, API-key scopes, idempotency,
  ETags, multipart uploads, and final-read grants through a disposable real
  server.

PostgreSQL tests require a dedicated disposable database and reset its
`public` schema. See [testing.md](testing.md) for commands and safety details.

## Source-tree map

```text
src/
  accounts/             identity, session, invitation, API-key, and administration logic
  app.rs                server composition and process lifecycle
  cli/                  operator commands
  database/             backend selection, migrations, copy, and persistence tests
  http/                 Actix routes, resource contracts, OpenAPI, and transport concerns
  instance/             audit and runtime settings
  lib.rs                reusable crate boundary
  main.rs               minimal executable entry point
  pastes/               paste domain model, authorization, operations, and rich text
tests/
  integration/          backend, concurrency, migration, copy, and HTTP suites
web/
  src/app/              shared session, state, cache, notices, and preferences
  src/api/              the enforced HTTP client boundary and generated types
  src/components/       reusable Svelte controls
  src/navigation/       routes, guards, history/scroll, and navigation runtime
  src/pages/            route-level Svelte components
    admin/              administrative route components
  src/rich-text/        rich-text editor, viewer, and paste normalization
  src/styles/           ordered design layers and feature-owned layouts
  e2e/                  Playwright browser workflows
  dist/                 compiled frontend embedded by Cargo
openapi/                normalized generated API contract
migrations/
  sqlite/               SQLite schema history
  postgres/             PostgreSQL schema history
docs/                   operator, API, testing, and architecture guides
packaging/               service configuration and package recipes
scripts/                 reproducibility, naming, and architecture checks
```

## Adding or changing functionality

Use the existing boundaries when extending Racebin:

- Add or change an API contract in `src/http`, but place reusable business
  rules in `src/pastes`, `src/accounts`, or `src/instance`.
- Keep SQLite and PostgreSQL migrations logically equivalent.
- Treat database rows and attachment files as a coordinated data set.
- Enforce authorization on the server even when the frontend hides a control.
- Add backend contract coverage for storage behavior shared by both
  databases.
- Add HTTP tests for authorization and error semantics.
- Update the OpenAPI contract and regenerate its snapshot and TypeScript wire
  types for every API change; frontend callers go through a named API resource.
- Add Playwright coverage when behavior depends on real browser layout,
  navigation, editing, or file interaction.
- Rebuild `web/dist` before compiling a production binary after frontend
  changes.
