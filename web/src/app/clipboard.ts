import { showNotice } from "./notices";
export async function copyText(value: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(value);
    return true;
  } catch {
    return false;
  }
}
export async function copyWithNotice(
  value: string,
  success: string,
  failure = "Could not copy to the clipboard."
) {
  if (await copyText(value)) showNotice(success);
  else showNotice(failure, "error");
}
