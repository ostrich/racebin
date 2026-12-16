import type { AuditEvent } from "../../api";
import type { IconName } from "../../components/icons";
import { formatByteSize } from "../../format";

const icons: Record<string, IconName> = {
  instance: "sliders-horizontal",
  api_key: "key-round",
  invitation: "link",
  paste: "file-text",
  upload: "archive"
};
const bulkActions: Record<string, string> = {
  enable: "Enabled account for",
  disable: "Disabled account for",
  sign_out: "Signed out all sessions for",
  enable_images: "Enabled image hosting for",
  disable_images: "Disabled image hosting for",
  enable_files: "Enabled file hosting for",
  disable_files: "Disabled file hosting for"
};
const fieldNames: Record<string, string> = {
  upload_quota_bytes: "Storage quota",
  image_hosting: "Image hosting",
  file_hosting: "File hosting",
  actor_key_id: "Acting API key ID",
  session_id: "Session ID",
  owner_id: "Owner ID",
  keys_revoked: "API keys revoked",
  qr_codes_enabled: "QR codes",
  default_expiration_seconds: "Default expiration (seconds)"
};
function title(key: string) {
  return fieldNames[key] ?? (key.charAt(0).toUpperCase() + key.slice(1)).replaceAll("_", " ");
}
function display(key: string, value: unknown): string {
  if (value == null) return "None";
  if (typeof value === "boolean") return value ? "Enabled" : "Disabled";
  if (key === "upload_quota_bytes" && typeof value === "number") {
    return value >= 2 ** 30
      ? (value / 2 ** 30).toLocaleString(undefined, { maximumFractionDigits: 2 }) + " GiB"
      : formatByteSize(value);
  }
  if (Array.isArray(value)) return value.join(", ");
  if (typeof value === "object")
    return Object.entries(value)
      .map(([k, v]) => title(k) + ": " + display(k, v))
      .join(" · ");
  if (key.endsWith("_mib")) return value + " MiB";
  return String(value);
}

export function describe(event: AuditEvent, actions: Record<string, string>) {
  const details =
    event.details && typeof event.details === "object"
      ? (event.details as Record<string, unknown>)
      : {};
  const fields = Object.entries(details)
    .filter(([key]) => !["action", "owner_username", "actor_key_id"].includes(key))
    .map(([key, value]) => {
      const change =
        value && typeof value === "object" && "before" in value && "after" in value ? value : null;
      return {
        name: title(key),
        value: change
          ? display(key, change.before) + " → " + display(key, change.after)
          : display(key, value)
      };
    });
  const self = event.actor_user_id != null && event.actor_user_id === event.affected_user_id;
  const owner = typeof details.owner_username === "string" ? details.owner_username : null;
  const target =
    event.target_type === "instance" ||
    (event.target_type === "user" &&
      self &&
      [
        "user.password_changed",
        "user.password_reset_completed",
        "auth.login",
        "auth.logout"
      ].includes(event.action))
      ? null
      : event.target_label ||
        (event.target_id
          ? (event.target_type === "user" ? "User #" : "#") + event.target_id
          : null);
  const icon: IconName =
    event.action === "auth.logout"
      ? "log-out"
      : event.action.startsWith("auth.")
        ? "log-in"
        : (icons[event.target_type] ?? "user-round");
  const verb = event.action === "user.bulk_action" ? bulkActions[String(details.action)] : null;
  const label = verb ?? actions[event.action] ?? title(event.action.replaceAll(".", " "));
  return {
    verb:
      event.action === "auth.login_failed"
        ? target
          ? "Failed sign-in for"
          : "Failed sign-in"
        : label.charAt(0).toLowerCase() + label.slice(1),
    icon,
    target,
    fields,
    owner: !self ? owner : null,
    keyId: event.actor_api_key_id ?? details.actor_key_id
  };
}

const date = new Intl.DateTimeFormat(undefined, { dateStyle: "long" });
const time = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });
export function timeline(items: AuditEvent[]) {
  const today = new Date(),
    yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  const days = new Map<string, { event: AuditEvent; time: string }[]>();
  for (const event of items) {
    const when = new Date(event.created_at * 1000);
    const day = date.format(when);
    const label =
      day === date.format(today) ? "Today" : day === date.format(yesterday) ? "Yesterday" : day;
    const rows = days.get(label) ?? [];
    rows.push({ event, time: time.format(when) });
    days.set(label, rows);
  }
  return [...days];
}
