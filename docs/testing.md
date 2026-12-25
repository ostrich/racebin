# Development and testing

Racebin tests each architectural boundary independently and then exercises the
compiled application as a disposable stack. Commands in this guide are run
from the repository root unless a `cd web` is shown.

## Prerequisites

Install the current stable Rust toolchain, Node.js 24 with npm, and a
Playwright-compatible Chromium build. Install frontend dependencies and the
browser once per checkout:

```bash
npm --prefix web ci
(cd web && npx playwright install chromium)
```

The Playwright install command may require distribution packages when run on a
minimal Linux host; CI uses `playwright install --with-deps chromium`.

After changing Rust or frontend dependencies, regenerate the bundled license
notices with `scripts/generate-third-party-licenses.sh`. This requires
`cargo-about` and the frontend dependencies installed above.

## Browser platform and performance checks

The browser suite includes IME-safe picker interaction, native popover dismissal
and focus restoration, and enlarged-default-text reflow. When changing shared
controls, run `cd web && npx playwright test e2e/platform-behavior.spec.ts` as well
as the accessibility and layout suites. Enlarging the root font in the fixture
models a changed browser default; it is not a substitute for manual OS text
scaling or assistive-technology validation.

For opt-in, disposable large-paste measurements, run from `web/`:

```bash
RACEBIN_PERFORMANCE=1 npx playwright test e2e/performance.spec.ts --workers=1
```

This uses mocked API data and fourfold Chromium CPU throttling (override with
`RACEBIN_CPU_THROTTLE=1` for an already slow host). It produces an editor CPU
profile and attaches render timings as JSON. It measures the application's input
and render pipeline, not native text insertion/undo bookkeeping or network time.
DOM snapshot tracing is disabled because it can distort large-document results.
There is deliberately no machine-dependent millisecond pass threshold. Compare
on the same machine and inspect the profile to distinguish highlighting work
from browser rendering before optimizing.

## Rust quality gates

Run the same formatting, linting, and test options used by CI:

```bash
cargo fmt -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
```

Without `RACEBIN_TEST_POSTGRES_URL`, the complete SQLite-backed suite runs and
the PostgreSQL runner returns without connecting. PostgreSQL setup is described
below.

The Rust suite includes:

- local lifecycle-transition tests for creation states, upload ownership and
  commit ordering, read-capability expiry, and protected account transitions;
- database-infrastructure and schema tests;
- a shared SQLite/PostgreSQL backend contract for pastes, folders, accounts,
  sessions, invitations, password resets, API keys, expiration, and cascades;
- hot-path contracts for empty/nonempty pagination, folder totals, aggregate
  summaries including UTF-8 byte sizes, and activity timestamp refreshes;
- concurrency tests for consuming reads, invitation/reset redemption,
  administrator invariants, ETags, and attachment ordering;
- migration repeatability, checksum, and query-index tests;
- SQLite-to-PostgreSQL copy validation, rollback, attachment checks, and
  identity-sequence continuation;
- HTTP integration tests for sessions, CSRF, scopes, ownership,
  administration, paginated list bounds and filtering, canonical Markdown,
  HTML import, and the attachment lifecycle; and
- OpenAPI structural and behavioral contract assertions.

The authentication hot-path contract temporarily makes every connection in its
disposable pool read-only. Warm bearer authentication must succeed without an
UPDATE; a cold key must fail its genuinely required timestamp write. This tests
the absence of a write, not just the unchanged value after a no-op UPDATE.
Invitation/reset throttling checks must also work read-only and ignore expired
attempts without synchronously pruning them.
The real-stack upload tests check selection order and immediately downloaded
bytes across both multipart creation and later multi-file uploads. Promotion
unit tests also require successful filesystem operations to finish before a
mixed-success batch returns its error and releases cleanup ownership.

### Test placement

Keep focused Rust unit tests inline beside the implementation when they need
private access. Existing directory modules can put a larger private test suite
in a sibling `tests.rs`. Put cross-module contracts and real database or HTTP
workflows under top-level `tests/`, with independently named tests and shared
fixtures where useful. Do not create a directory solely to hold tests for an
otherwise single-file module, and do not move or drop assertions merely to
meet a file-size rule.

Frontend unit tests stay beside their source as `*.test.ts`. Browser scenarios
live under `web/e2e`, with compiled-server scenarios under `web/e2e/real`.
Mocked API routes should fail visibly if a scenario requests an endpoint that
its fixture does not implement. Prefer awaiting observable requests, responses,
or page state over fixed sleeps.

### Diagnostic coverage reports

Run `scripts/coverage.sh frontend` for a Vitest V8 report, or
`scripts/coverage.sh rust` after installing `cargo-llvm-cov` and LLVM tools
matching the Rust compiler. `scripts/coverage.sh` runs both. Reports are
written beneath ignored `target/coverage/`; frontend reports include source
modules that unit tests never import. These reports guide targeted tests, not
a global pass/fail percentage. Browser and disposable-stack workflows are not
represented by Vitest unit coverage, so review their behavioral coverage
separately.

## Frontend gates

Install the repository's pre-push hook once per checkout:

```bash
git config core.hooksPath .githooks
```

The hook runs `scripts/check-before-push.sh`. It checks Rust formatting,
retired naming, the OpenAPI snapshot and generated TypeScript types, frontend
API boundaries, frontend formatting, CSS architecture, Svelte diagnostics,
frontend unit tests, the production bundle, committed generated artifacts, and
a deterministic browser gate. Run the script directly when you want the same
result without pushing.

The main frontend commands are:

- `npm run format` rewrites handwritten frontend sources with Prettier using
  the repository's 100-column soft width.
- `npm run check:format` verifies that handwritten frontend sources are
  formatted. Generated API types, compiled assets, screenshots, and test
  output are excluded.

```bash
cd web
npm run check:format
npm run check
npm run check:css
npm run test:unit
npm run test:e2e:gate
npm run test:e2e
npm run test:visual
npm run build
```

`npm test` runs unit, functional browser, and visual tests. The suites have
different responsibilities:

- Vitest covers route parsing, navigation transactions, access policy,
  readiness holds, superseded navigation, history/scroll state, dirty-form
  ownership, replaceable page requests, query caching, formatting, API
  transport/resource normalization, and Svelte components in jsdom. Lifecycle
  tests cover rejected transitions, partial save recovery, concurrent discard
  prompts, late session responses, and cancelled/disposed request ownership.
- Functional Playwright tests use deterministic API fixtures for editing,
  highlighting, folder/list behavior, caching, back/forward restoration,
  administration, responsive geometry, and WCAG A/AA accessibility scans of
  representative public, authenticated, editor, paste-view, and admin screens.
- Visual Playwright tests compare reviewed automatic/light/dark theme matrices
  at desktop and mobile sizes, plus focused page snapshots.
- Layout-invariant tests express measurable requirements such as common content
  edges, stable filter boundaries, shared control heights, and no horizontal
  page overflow.

Because production pages are split into route-level bundles, browser tests wait
for a page-specific heading, control, or result before measuring layout or
interacting. The compiled real-stack suite directly requests every canonical
route in `web/src/navigation/routes.json`; this checks both route generation and
the Rust server's SPA fallback rather than relying on Vite's development
fallback.

`test:e2e:gate` is the deliberately small, reliable push gate. `test:e2e`
runs the complete functional suite and remains available locally and in the
scheduled broad workflow. Tests must wait for observable application state,
not arbitrary delays. For example, rich-text tests wait for
`data-editor-ready="true"`, and the real-stack server is accepted only after
`/readyz` succeeds.

When an intentional visual change requires new baselines, inspect the failed
images before updating them:

```bash
cd web
npm run test:visual -- --update-snapshots
```

Snapshot updates are review artifacts, not substitutes for diagnosing a diff.
Prefer a geometry assertion when the important behavior can be stated without
depending on a particular rendering host.

If a screenshot fixture needs a layout-changing style, install it before the
layout-stability wait and retain it throughout capture. Applying and removing
such a style inside each screenshot attempt can change the document height
between measurements and make an otherwise static page appear unstable.

## API contract and frontend boundary

The Rust server generates the supported OpenAPI document. A normalized snapshot
and TypeScript wire types are committed, reproducible build artifacts:

```bash
cd web
npm run check:api
npm run check:api-boundary
```

`check:api` regenerates `openapi/openapi.json` and
`web/src/api/generated.ts` into a temporary directory and fails on any diff.
To intentionally update both artifacts after changing the Rust contract, run:

```bash
cd web
npm run generate:api
```

Review the normalized OpenAPI diff; never edit `generated.ts` manually.

`check:api-boundary` rejects direct frontend `fetch` calls outside the private
transport, use of the retired generic request interface, and page/component
imports that bypass the public resource layer. Add a named operation under
`web/src/api` for every new first-party API call.

## Disposable real-stack tests

The real-stack suite builds the production frontend and Rust binary, creates a
temporary SQLite data directory and administrator, starts Racebin on loopback,
and uses Chromium plus direct HTTP clients against the actual server:

```bash
cd web
npm run test:real
```

The harness builds both layers by default. CI first builds them as explicit
verification steps, then sets `RACEBIN_REAL_STACK_PREBUILT=true` so the harness
uses that exact binary instead of compiling both layers a second time.

It covers the compiled frontend login/create/read path and real protocol
behavior including:

- browser cookies and CSRF rejection;
- bearer authentication and API-key scope boundaries;
- idempotent creation and replay headers;
- conditional updates and replacement ETags;
- multipart attachment creation; and
- final-read grants and post-consumption downloads.

The harness uses `${TMPDIR:-/tmp}/racebin-real-stack-playwright`, removes it on
teardown, and never opens the configured development or production database.
Do not run an unrelated service on its test port (`127.0.0.1:4174`).

HTML import examples in `web/e2e/rich-text-fixtures.json` exercise both the
Rust importer and the visual editor. The compiled-stack test edits an unrelated
paragraph before saving, then checks both the persisted source and server HTML.
The opt-in performance suite also reports visual editor open and single-edit
times for 100, 1,000 and 3,000 formatted paragraphs. These are diagnostics, not
CI timing thresholds.

## PostgreSQL tests

Create a dedicated disposable PostgreSQL database and set:

```bash
RACEBIN_TEST_POSTGRES_URL='postgresql://racebin:password@localhost/racebin_test' \
cargo test --locked --all-features
```

The test runner drops and recreates the database's `public` schema. Never point
it at development, staging, production, or a database containing unrelated
objects. The configured role must be able to create and drop objects in that
schema.

## Native Windows and macOS checks

The separate **Native platform checks** workflow runs on the first of each
month at 09:43 UTC, or from Actions → Native platform checks → Run workflow.
It does not run on pushes or pull requests. Each hosted runner builds the
server with the committed frontend and runs the Rust unit and SQLite tests.
PostgreSQL and browser testing remain in Linux CI.

To reproduce on any of the three platforms with stable Rust and Node.js 24,
first ensure `RACEBIN_TEST_POSTGRES_URL` is **unset**. The PostgreSQL test
recreates the public schema if that variable is set.

```sh
cargo build --locked --all-features --bin racebin
cargo test --locked --all-features
node scripts/smoke-native.mjs
```

The smoke test runs the debug binary (or the executable supplied as its first
argument) on loopback with a temporary data directory. It ignores inherited
Racebin settings, creates a disposable administrator, checks readiness, health
and the embedded app shell, then verifies sign-in, a private text paste, and
a byte-for-byte file upload and download. It stops the server and removes the
temporary directory on exit. No npm install or platform-specific service is needed.

## CI workflow

GitHub Actions begins with a small, tested path classifier. It selects broad
areas rather than individual tests and defaults unfamiliar paths to complete
coverage:

- Backend, migration, setup reference and Rust test changes run **Rust**, which
  provisions PostgreSQL 18 and runs naming, formatting, strict Clippy, and the
  complete SQLite/PostgreSQL suite.
- Frontend changes run **Frontend**, which checks the API boundary and CSS
  architecture, builds and verifies `web/dist`, and runs unit tests plus the
  deterministic browser gate.
- HTTP/API and generated-contract changes additionally regenerate the OpenAPI
  snapshot and TypeScript wire types.
- HTTP, frontend API client, shared route/language catalogs and Help changes
  run the disposable real-stack suite. The Help test checks line continuations
  in the displayed commands and sends the example JSON to the test server.
- Cargo manifests and lockfiles run Rust, frontend, contract and real-stack
  checks. npm manifests and lockfiles run frontend, contract, real-stack and
  visual checks. Changes to both select all five.
- Visual source, asset, dependency, test, or baseline changes run **Visual
  regression** after the frontend job succeeds.
- Most prose and package-recipe-only changes stop after **Select checks**.
  This job also validates the Dependabot targets and runs
  `node scripts/check-api-docs.mjs` against the committed OpenAPI snapshot.
  The Rust suite checks the setup option table and configuration example
  against Clap, so editing `docs/setup.md` selects Rust.

Push workflows run only for `master`; proposed branch changes run through the
pull-request event, avoiding duplicate push and pull-request executions.
New commits cancel superseded branch or PR runs, not scheduled or manual runs.

At 07:17 UTC every day, CI runs the broad functional browser suite and Rust
and npm dependency audits. Sunday adds the Rust job and the extended checks
below. A manual dispatch selects every suite, including these checks:

- Run the full optimized Rust suite with `PROPTEST_CASES=1024`, then run
  the optimized integration suite twice more. Each pass uses the same
  disposable PostgreSQL service, resetting its test schema serially.
  Never point `RACEBIN_TEST_POSTGRES_URL` at a persistent database.
- Measure the two editor workloads with `RACEBIN_PERFORMANCE=1` and one
  browser worker. The `editor-performance` artifact retains the Playwright
  JSON report and CPU profile for 14 days. Timings are diagnostic, not
  absolute pass/fail thresholds.

Dependabot alerts and security updates are enabled in the GitHub repository
settings. Routine version PRs are disabled: the required schedule is not a
security-update delay. The `security-fixes` group batches security updates
separately for npm, Cargo and GitHub Actions.

After successful PR CI, `security-lockfiles.yml` can squash-merge a verified
Dependabot group commit modifying only `web/package-lock.json` or `Cargo.lock`.
It checks the actual jobs for that ecosystem and the current base and head.
The privileged workflow uses GitHub metadata only, never PR code or artifacts.
If master moved, ask Dependabot to rebase and rerun CI. Other changes, including
workflow updates, manifest edits and regenerated `web/dist`, require manual
review. Rebuild and commit changed assets before merging. Deployment is manual.

The classifier and its representative path tests live in
`scripts/classify-ci-paths.sh` and `scripts/test-classify-ci-paths.sh`. Update
both when introducing a new source area or changing a directory's ownership.
`scripts/check-before-push.sh` tests the classifier locally.

Playwright emits GitHub annotations for exact failed assertions. A compact
failure summary is added to the workflow run, while traces and page-state
details remain downloadable artifacts. Visual regression is intentionally a
separate downstream job, so functional failures do not get obscured by image
diffs. A local pass without PostgreSQL does not replace the PostgreSQL-backed
CI run.
