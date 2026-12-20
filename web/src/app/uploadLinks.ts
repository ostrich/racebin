import type { Upload } from "../api";
export const formats = ["Share page", "Direct link", "Markdown", "BBCode", "HTML"] as const;
export function uploadLink(item: Upload, format: (typeof formats)[number]) {
  const page = new URL(item.url, location.origin).href;
  const url = new URL(item.direct_url, location.origin).href;
  if (format === "Share page" || item.visibility === "private") return page;
  const image = item.kind === "image";
  // The owner's filename is private even when copying an unlisted image.
  const title = (item.title || (image ? "" : item.filename)).replace(/[\r\n]/g, " ");
  if (format === "Markdown")
    return (image ? "!" : "") + "[" + title.replace(/[\\\[\]]/g, "\\$&") + "](<" + url + ">)";
  if (format === "BBCode")
    return image
      ? "[img]" + url + "[/img]"
      : "[url=" + url.replaceAll("]", "%5D") + "]" + title.replace(/[\[\]]/g, "") + "[/url]";
  if (format === "HTML") {
    const text = title
      .replaceAll("&", "&amp;")
      .replaceAll('"', "&quot;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;");
    const href = url.replaceAll("&", "&amp;").replaceAll('"', "&quot;");
    return image
      ? '<img src="' + href + '" alt="' + text + '">'
      : '<a href="' + href + '">' + text + "</a>";
  }
  return url;
}
