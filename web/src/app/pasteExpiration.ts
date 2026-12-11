export type ExpirationMode = "never" | "1h" | "12h" | "1d" | "1w" | "30d" | "1y" | "custom";
export function localDateTime(date: Date): string {
  const part = (value: number) => String(value).padStart(2, "0");
  return (
    `${date.getFullYear()}-${part(date.getMonth() + 1)}-${part(date.getDate())}` +
    `T${part(date.getHours())}:${part(date.getMinutes())}`
  );
}

export function initialExpiration(
  source: { expires_at?: number | null } | undefined,
  lifetime: number | null | undefined
) {
  const timestamp = source ? source.expires_at : lifetime ? Date.now() / 1000 + lifetime : null;
  return timestamp == null ? "" : localDateTime(new Date(timestamp * 1000));
}

export function createExpiration(value: string) {
  return value ? { expires_at: new Date(value).toISOString() } : { expires_in: 0 };
}
