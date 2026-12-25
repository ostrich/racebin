# <img src="web/public/assets/apple-touch-icon.png" width="36" alt=""> Racebin

[![CI](https://github.com/ostrich/racebin/actions/workflows/ci.yml/badge.svg)](https://github.com/ostrich/racebin/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-08766e)](LICENSE)

Racebin is a self-hosted pastebin with a Markdown editor, image and file
hosting, and a searchable library of your pastes.

Say you're sending someone a script that processes a CSV. Attach the sample
data to the code and send one link. They can read the highlighted source,
copy it without the line numbers, or download the whole thing as a ZIP.
If you spot a bug tomorrow, edit the paste. The link still works.

[Quick start](#quick-start) · [Screenshots](#screenshots) · [API example](#paste-from-the-terminal) · [Production setup](docs/setup.md)

![A JavaScript paste that counts meteors by hour, with observations.csv attached](docs/screenshots/code.png)

## What you can share

- **Code and logs.** Choose from 200 languages and formats, ask Racebin to
  detect the language, or stick with plain text. Readers can wrap long lines,
  open the raw source, or print a listing with syntax highlighting.
- **Formatted documents.** Paste formatted text into the visual editor or
  write Markdown directly. You can switch between the two as you work.
  Racebin stores Markdown, including tables, task lists, and fenced code blocks.
- **Images and files.** Upload an image to embed it in a forum post, or send a
  direct download link to a file without creating a paste. Image links serve
  the original bytes, including any embedded metadata.

Pastes can be private, unlisted, or public. An unlisted paste is readable by
anyone with the link. You can set an expiration date or limit the number of
views. Standalone uploads are private or unlisted and never appear in Explore.

## Screenshots

**My pastes** lets you search by title, contents, language, or attachment
name. Filter the results, switch to a compact list, or select several pastes
and move them into a private folder.

![My pastes with code, field notes, and camera settings in the same library](docs/screenshots/library.png)

<details>
<summary>Visual Markdown editor</summary>

![Editing an observing plan with a table and checklist](docs/screenshots/editor.png)

</details>

<details>
<summary>Image and file library</summary>

**My uploads** has its own folders. You can browse images and files together
or filter by type.

![My uploads showing three sky charts and a ZIP file](docs/screenshots/uploads.png)

</details>

<details>
<summary>Mobile paste view</summary>

<img src="docs/screenshots/mobile.png" width="390" alt="The same JavaScript paste on a phone with line wrapping enabled">

</details>

<details>
<summary>Administration</summary>

Invite users, manage sessions and API keys, and review the audit log.
You can enable image and file hosting separately for each account and set
a storage quota.

![User administration showing active sessions, storage use, and hosting permissions](docs/screenshots/admin.png)

</details>

## Quick start

You'll need current stable Rust and the [native build tools](docs/setup.md)
for your platform. The repository includes the compiled browser app.
Cargo builds a single executable that serves both the UI and the API,
so you don't need Node.js to try Racebin.

```bash
git clone https://github.com/ostrich/racebin.git
cd racebin
cargo run --release -- account create admin --admin --data-dir ./racebin_data
```

Choose a password of at least 12 characters when prompted. The first
administrator becomes the site owner. Start the server:

```bash
cargo run --release -- \
  --data-dir ./racebin_data \
  --bind 127.0.0.1 \
  --port 7042 \
  --public-url http://127.0.0.1:7042 \
  --insecure-cookie
```

Open [http://127.0.0.1:7042](http://127.0.0.1:7042), sign in as `admin`,
and create a paste. The `--insecure-cookie` flag is for local HTTP testing.
For a public installation, follow the [HTTPS setup guide](docs/setup.md).

SQLite is the default. You can also use PostgreSQL. With either database,
back up the attachment and upload files in the data directory along with
the database.

## Paste from the terminal

The browser uses the same [HTTP API](docs/api.md) as external clients.
Create a key with the `paste:write` scope in your account and set
`RACEBIN_API_KEY` in your shell. This example prints the URL of an unlisted
paste. On the local setup, the link works only on your machine.

```bash
printf 'print(6 * 7)\n' | curl --fail --silent --show-error \
  -H "Authorization: Bearer $RACEBIN_API_KEY" \
  -H 'Content-Type: text/plain' \
  -H 'Accept: text/plain' \
  --data-binary @- \
  'http://127.0.0.1:7042/api/v1/pastes?language=python&visibility=unlisted'
```

Open **Help** for examples using your server's address. The OpenAPI
description is available at `/api/v1/openapi.json`.

## Documentation

| Guide | Topics |
| --- | --- |
| [Setup](docs/setup.md) | Building, systemd, reverse proxies, TLS, and upgrades |
| [Accounts](docs/accounts.md) | Invitations, roles, and account management |
| [HTTP API](docs/api.md) | Authentication, uploads, paste formats, and examples |
| [Databases](docs/database.md) | Backup, restore, and moving from SQLite to PostgreSQL |
| [Architecture](docs/architecture.md) | Rust server, embedded Svelte app, and storage |
| [Development and testing](docs/testing.md) | Local checks, browser tests, and CI |

## License

Racebin is available under the [MIT License](LICENSE). Licenses for bundled
third-party components are collected in
[THIRD_PARTY_RUST_LICENSES.md](THIRD_PARTY_RUST_LICENSES.md) and
[THIRD_PARTY_FRONTEND_LICENSES.md](THIRD_PARTY_FRONTEND_LICENSES.md).
