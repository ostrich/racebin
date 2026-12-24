import type { Page, Route } from "@playwright/test";
import type { Hosting } from "../../src/api";

const createdAt = "2023-11-14T22:13:20Z";
const joinedAt = "2023-07-22T04:26:40Z";
const expiresAt = "2027-01-15T08:00:00Z";

const config = {
  site_name: "Racebin",
  server_version: "0.1.0",
  api_version: "v1",
  web_base_url: "http://127.0.0.1:4173",
  api_base_url: "http://127.0.0.1:4173/api/v1",
  plain_home_enabled: false,
  public_explore_enabled: true,
  invitations_enabled: true,
  default_format: "text",
  default_language: "plaintext",
  default_visibility: "unlisted",
  default_expiration_seconds: null,
  max_attachment_size_bytes: 20 * 1024 * 1024,
  max_attachments_per_paste: 32,
  max_folders_per_user: 200,
  attachments_enabled: true,
  qr_codes_enabled: false,
  formats: ["text", "markdown"],
  markdown_dialect: "CommonMark with GitHub-Flavored Markdown extensions",
  markdown_extensions: ["tables", "task_lists", "autolinks", "strikethrough"],
  visibility_modes: ["public", "unlisted", "private"],
  authentication_methods: ["browser_session", "bearer_api_key"],
  paste_create_media_types: ["application/json", "multipart/form-data"],
  attachment_upload_media_types: ["multipart/form-data"],
  scopes: [
    { id: "paste:read", description: "Read paste content available to the key owner" },
    { id: "paste:write", description: "Create and update pastes, folders, and attachments" },
    { id: "paste:delete", description: "Delete owned pastes" },
    { id: "paste:list", description: "List and search non-public pastes and folders" },
    { id: "paste:manage", description: "Manage every paste" },
    { id: "user:manage", description: "Manage ordinary user accounts" },
    { id: "invitation:manage", description: "Create and revoke invitations" },
    { id: "api_key:manage", description: "Manage ordinary users' API keys" }
  ],
  max_title_characters: 200,
  max_content_size_bytes: 2 * 1024 * 1024,
  max_page_size: 100,
  minimum_password_characters: 12
};
const languages = [
  { id: "plaintext", label: "Plain text", aliases: ["text", "txt"] },
  { id: "javascript", label: "JavaScript", aliases: ["js", "jsx"] }
];
const user = {
  image_hosting: false,
  file_hosting: false,
  upload_quota_bytes: 5368709120,
  upload_bytes: 0,
  upload_count: 0,
  id: 1,
  username: "test-admin",
  role: "owner",
  enabled: true,
  password_change_required: false,
  created_at: joinedAt,
  last_login_at: createdAt,
  paste_count: 3,
  storage_bytes: 4096,
  active_session_count: 1,
  api_key_count: 2,
  active_api_key_count: 1
};
const managedUser = {
  ...user,
  id: 2,
  username: "example-user",
  image_hosting: true,
  file_hosting: false,
  upload_quota_bytes: 1073741824,
  upload_count: 1,
  upload_bytes: 32768,
  role: "user",
  paste_count: 1,
  api_key_count: 0,
  active_api_key_count: 0
};
export const paste = {
  id: "sample-paste",
  url: "/pastes/sample-paste",
  api_url: "/api/v1/pastes/sample-paste",
  read_url: "/api/v1/pastes/sample-paste/reads",
  raw_url: "/api/v1/pastes/sample-paste/raw",
  source_url: "/api/v1/pastes/sample-paste/source" as string | null,
  owner_id: 1,
  owner_username: "test-admin",
  folder_id: null,
  title: "JavaScript example",
  content: "const answer = 42;\nconsole.log(answer);",
  rendered_html: null,
  plain_text: "const answer = 42;\nconsole.log(answer);",
  format: "text" as const,
  body: {
    format: "text" as const,
    content: "const answer = 42;\nconsole.log(answer);",
    language: "javascript"
  },
  language: "javascript",
  visibility: "unlisted",
  created_at: createdAt,
  updated_at: createdAt,
  modified_at: null,
  expires_at: null,
  last_read_at: null,
  read_count: 2,
  read_limit: null,
  attachment_count: 1,
  size_bytes: 1064,
  attachments: [
    {
      id: 7,
      filename: "example.txt",
      size_bytes: 1024,
      url: "/api/v1/pastes/sample-paste/attachments/7"
    }
  ]
};
const folderOverview = {
  items: [
    { id: 5, name: "Scripts", created_at: createdAt, paste_count: 1 },
    { id: 7, name: "sample-folder", created_at: createdAt, paste_count: 18 }
  ],
  total_count: 19,
  unfiled_count: 0
};

function wireMockValue(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(wireMockValue);
  if (!value || typeof value !== "object") return value;
  const object = value as Record<string, unknown>;
  if (typeof object.id === "string" && typeof object.format === "string") {
    const id = object.id;
    const richText = object.format === "markdown";
    return {
      ...object,
      url: `/pastes/${id}`,
      api_url: `/api/v1/pastes/${id}`,
      read_url: `/api/v1/pastes/${id}/reads`,
      raw_url: `/api/v1/pastes/${id}/raw`,
      source_url: object.source_url === null ? null : `/api/v1/pastes/${id}/source`,
      format: object.format,
      body: richText
        ? {
            format: "markdown",
            content: object.content ?? "",
            rendered_html: object.rendered_html ?? "",
            plain_text: object.plain_text ?? object.content ?? ""
          }
        : {
            format: "text",
            content: object.content ?? "",
            language: object.language ?? "plaintext"
          },
      created_at:
        typeof object.created_at === "number"
          ? new Date(object.created_at * 1000).toISOString()
          : object.created_at,
      updated_at:
        typeof object.updated_at === "number"
          ? new Date(object.updated_at * 1000).toISOString()
          : (object.updated_at ?? object.created_at),
      modified_at:
        typeof object.modified_at === "number"
          ? new Date(object.modified_at * 1000).toISOString()
          : (object.modified_at ?? null),
      attachments: Array.isArray(object.attachments)
        ? object.attachments.map((item) => {
            const attachment = item as Record<string, unknown>;
            return {
              ...attachment,
              url: attachment.url ?? `/api/v1/pastes/${id}/attachments/${attachment.id}`
            };
          })
        : []
    };
  }
  return Object.fromEntries(
    Object.entries(object).map(([key, item]) => [key, wireMockValue(item)])
  );
}

async function json(route: Route, value: unknown, status = 200): Promise<void> {
  await route.fulfill({
    status,
    contentType: "application/json",
    body: JSON.stringify(wireMockValue(value))
  });
}

export async function mockApi(
  page: Page,
  authenticated = false,
  options: {
    hosting?: Hosting;
    items?: Array<typeof paste>;
    delay?: number;
    viewPaste?: typeof paste;
    plainHome?: boolean;
    publicExplore?: boolean;
    convertedMarkdown?: string;
    pastePage?: (
      url: URL
    ) =>
      | { items: Array<typeof paste>; delay?: number }
      | Promise<{ items: Array<typeof paste>; delay?: number }>;
    adminPastePage?: (
      url: URL
    ) =>
      | { items: Array<typeof paste>; delay?: number }
      | Promise<{ items: Array<typeof paste>; delay?: number }>;
  } = {}
): Promise<void> {
  const viewPaste = options.viewPaste ?? paste;
  let signedIn = authenticated;
  let folders = structuredClone(folderOverview);
  await page.route("**/api/v1/**", async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === "/api/v1/session") {
      if (route.request().method() === "POST") signedIn = true;
      if (route.request().method() === "DELETE") {
        signedIn = false;
        return route.fulfill({ status: 204 });
      }
      return json(
        route,
        signedIn
          ? {
              authenticated: true,
              hosting: options.hosting,
              user,
              csrf_token: "csrf",
              permissions: [
                "paste:manage",
                "upload:manage",
                "user:manage",
                "invitation:manage",
                "api_key:manage",
                "administrator:manage",
                "instance:configure",
                "ownership:transfer",
                "audit:read"
              ]
            }
          : { authenticated: false, permissions: [] }
      );
    }
    if (url.pathname === "/api/v1/session/reauthenticate") return route.fulfill({ status: 204 });
    if (url.pathname === "/api/v1/capabilities") {
      return json(route, {
        ...config,
        plain_home_enabled: options.plainHome ?? false,
        public_explore_enabled: options.publicExplore ?? true
      });
    }
    if (url.pathname === "/api/v1/languages") return json(route, languages);
    if (url.pathname === "/api/v1/upload-folders")
      return json(route, {
        items: [{ id: 5, name: "Artwork", created_at: createdAt, upload_count: 1 }],
        total_count: 2,
        unfiled_count: 1
      });
    if (url.pathname === "/api/v1/folders") {
      if (route.request().method() === "POST") {
        const body = route.request().postDataJSON() as { name: string };
        const folder = {
          id: 6,
          name: body.name,
          created_at: "2023-11-14T22:13:21Z",
          paste_count: 0
        };
        folders.items.push(folder);
        return json(route, folder, 201);
      }
      return json(route, folders);
    }
    if (url.pathname === "/api/v1/folders/5") {
      if (route.request().method() === "PATCH") {
        const body = route.request().postDataJSON() as { name: string };
        folders.items = folders.items.map((folder) =>
          folder.id === 5 ? { ...folder, name: body.name } : folder
        );
        return json(route, folders.items[0]);
      }
      if (route.request().method() === "DELETE") {
        folders.items = folders.items.filter((folder) => folder.id !== 5);
        return json(route, { pastes: [{ id: paste.id, etag: '"sample-paste:2"' }] });
      }
    }
    if (url.pathname === "/api/v1/pastes" && route.request().method() === "PATCH") {
      return json(route, { pastes: [{ id: paste.id, etag: '"sample-paste:2"' }] });
    }
    if (url.pathname.endsWith("/reads")) return json(route, viewPaste);
    if (url.pathname === "/api/v1/pastes/sample-paste/source") return json(route, viewPaste);
    if (url.pathname === "/api/v1/pastes/sample-paste") {
      if (route.request().method() === "DELETE") return route.fulfill({ status: 204 });
      return json(route, viewPaste);
    }
    if (url.pathname === "/api/v1/content-conversions") {
      const body = route.request().postDataJSON() as {
        source: { format: string; content: string };
        target_format: string;
      };
      return json(
        route,
        body.target_format === "markdown"
          ? {
              body: {
                format: "markdown",
                content: options.convertedMarkdown ?? body.source.content
              }
            }
          : { body: { format: "text", content: paste.content, language: "plaintext" } }
      );
    }
    if (url.pathname === "/api/v1/account/api-keys") {
      const items = [
        {
          id: 4,
          user_id: 1,
          name: "Automation",
          token_prefix: "abcd",
          owner_username: "test-admin",
          scopes: ["paste:read", "paste:write"],
          enabled: true,
          created_at: createdAt,
          last_used_at: null
        }
      ];
      if (route.request().method() === "POST")
        return json(route, { key: items[0], token: "rbk_test_secret" }, 201);
      return json(route, {
        items,
        pagination: { page: 1, page_size: 25, total_items: 1, total_pages: 1 }
      });
    }
    if (
      url.pathname.match(/^\/api\/v1\/admin\/users\/\d+\/sessions$/) &&
      route.request().method() === "GET"
    )
      return json(route, {
        items: [
          {
            id: 5,
            login_ip: "192.0.2.1",
            client_label: "Firefox · Linux",
            current: url.pathname.includes("/1/"),
            created_at: joinedAt,
            last_used_at: createdAt,
            expires_at: createdAt
          }
        ],
        pagination: { page: 1, page_size: 100, total_items: 1, total_pages: 1 }
      });
    if (url.pathname === "/api/v1/admin/users") {
      const items = [user, managedUser];
      return json(route, {
        items,
        pagination: { page: 1, page_size: 25, total_items: items.length, total_pages: 1 }
      });
    }
    if (url.pathname === "/api/v1/admin/users/1") {
      if (route.request().method() === "PATCH") return json(route, {});
      return json(route, user);
    }
    if (url.pathname === "/api/v1/admin/users/2") return json(route, managedUser);
    if (url.pathname === "/api/v1/admin/users/2/role") return route.fulfill({ status: 204 });
    if (url.pathname === "/api/v1/admin/ownership-transfer") return route.fulfill({ status: 204 });
    if (url.pathname === "/api/v1/admin/users/1/password-reset") {
      return json(route, { url: "/password-reset/sample-reset-token" }, 201);
    }
    if (
      ["/api/v1/admin/users/1/sessions", "/api/v1/admin/users/1/api-keys"].includes(url.pathname)
    ) {
      return route.fulfill({ status: 204 });
    }
    if (url.pathname === "/api/v1/password-resets/sample-reset-token")
      return route.fulfill({ status: 204 });
    if (url.pathname === "/api/v1/admin/pastes") {
      const response = (await options.adminPastePage?.(url)) ?? {
        items: options.items ?? [paste],
        delay: options.delay
      };
      if (response.delay) await new Promise((resolve) => setTimeout(resolve, response.delay));
      if (!signedIn) return json(route, { detail: "Authentication required" }, 401);
      return json(route, {
        items: response.items,
        pagination: {
          page: Number(url.searchParams.get("page") ?? 1),
          page_size: 100,
          total_items: response.items.length,
          total_pages: response.items.length ? 1 : 0
        }
      });
    }
    if (url.pathname === "/api/v1/admin/invitations") {
      if (route.request().method() === "POST") {
        return json(route, { token: "new-token", url: "/invitations/new-token" }, 201);
      }
      const active = {
        id: 4,
        token_prefix: "active",
        comment: "For a new teammate",
        created_at: createdAt,
        created_by_username: "test-admin",
        expires_at: expiresAt,
        status: "active",
        url: "/invitations/active-token",
        redeemed_by_username: null
      };
      const redeemed = {
        id: 3,
        token_prefix: "invite",
        comment: "Documentation reviewer",
        created_at: createdAt,
        created_by_username: "test-admin",
        expires_at: expiresAt,
        status: "redeemed",
        url: null,
        redeemed_by_username: "reader",
        redeemed_at: createdAt
      };
      const redeemedWithLink = {
        id: 2,
        token_prefix: "earlier",
        comment: "Release reviewer",
        created_at: createdAt,
        created_by_username: "test-admin",
        expires_at: expiresAt,
        status: "redeemed",
        url: "/invitations/earlier-token",
        redeemed_by_username: "writer",
        redeemed_at: createdAt
      };
      const items =
        url.searchParams.get("view") === "history" ? [redeemed, redeemedWithLink] : [active];
      return json(route, {
        items,
        pagination: { page: 1, page_size: 25, total_items: items.length, total_pages: 1 }
      });
    }
    if (url.pathname.startsWith("/api/v1/admin/invitations/"))
      return route.fulfill({ status: 204 });
    if (url.pathname === "/api/v1/admin/api-keys")
      return json(route, {
        items: [
          {
            id: 4,
            user_id: 1,
            name: "Automation",
            token_prefix: "abcd",
            owner_username: "test-admin",
            scopes: ["paste:read", "paste:write"],
            enabled: true,
            created_at: createdAt,
            last_used_at: null
          }
        ],
        pagination: { page: 1, page_size: 25, total_items: 1, total_pages: 1 }
      });
    if (url.pathname === "/api/v1/admin/settings")
      return json(route, {
        site_name: "Racebin",
        image_limit_mib: 32,
        file_limit_mib: 2048,
        image_megapixels: 40,
        home_mode: "standard",
        public_explore_enabled: true,
        invitations_enabled: true,
        attachments_enabled: true,
        qr_codes_enabled: false,
        default_format: "text",
        default_language: "plaintext",
        default_visibility: "unlisted",
        default_expiration_seconds: null
      });
    if (url.pathname === "/api/v1/admin/audit-events")
      return json(route, {
        actions: {
          "instance.settings_changed": "Changed site settings",
          "user.hosting_changed": "Changed hosting permissions for",
          "auth.login_failed": "Failed sign-in"
        },
        items: [
          {
            id: 3,
            actor_user_id: 1,
            actor_username: "test-admin",
            affected_user_id: 2,
            target_type: "user",
            target_id: "2",
            target_label: "example-user",
            action: "user.hosting_changed",
            method: "session",
            client_ip: "192.0.2.1",
            details: {
              image_hosting: { before: false, after: true },
              upload_quota_bytes: { before: 1073741824, after: 5368709120 }
            },
            created_at: createdAt
          },
          {
            id: 2,
            actor_username: "Anonymous",
            affected_user_id: 2,
            target_type: "user",
            target_id: "2",
            target_label: "example-user",
            action: "auth.login_failed",
            method: "session",
            details: {},
            created_at: createdAt
          },
          {
            id: 1,
            actor_username: "test-admin",
            actor_api_key_id: null,
            action: "instance.settings_changed",
            target_type: "instance",
            target_id: "1",
            target_label: null,
            details: {},
            created_at: createdAt
          }
        ],
        pagination: { page: 1, page_size: 25, total_items: 3, total_pages: 1 }
      });
    if (url.pathname === "/api/v1/pastes") {
      if (route.request().method() === "POST") return json(route, paste, 201);
      const response = (await options.pastePage?.(url)) ?? {
        items: options.items ?? [paste],
        delay: options.delay
      };
      if (response.delay) await new Promise((resolve) => setTimeout(resolve, response.delay));
      return json(route, {
        items: response.items,
        pagination: {
          page: Number(url.searchParams.get("page") ?? 1),
          page_size: 50,
          total_items: response.items.length,
          total_pages: response.items.length ? 1 : 0
        }
      });
    }
    throw new Error(
      `Unmocked API request: ${route.request().method()} ${url.pathname}${url.search}`
    );
  });
}
