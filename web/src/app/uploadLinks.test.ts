import { describe, expect, it } from "vitest";
import type { Upload } from "../api";
import { formats, uploadLink } from "./uploadLinks";

const item: Upload = {
  id: "example",
  owner_id: 1,
  filename: "photo.jpg",
  kind: "image",
  title: 'A "photo" <&>',
  visibility: "unlisted",
  url: "/uploads/example",
  direct_url: "/i/example.jpg",
  download_url: "/f/example.jpg",
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
  etag: '"1"',
  size_bytes: 120,
  media_type: "image/jpeg",
  can_edit: true,
  can_delete: true
};
describe("upload sharing", () => {
  it("copies an absolute direct link and escapes image markup", () => {
    const link = location.origin + "/i/example.jpg";
    expect(uploadLink(item, "Direct link")).toBe(link);
    expect(uploadLink(item, "BBCode")).toBe("[img]" + link + "[/img]");
    expect(uploadLink(item, "HTML")).toBe(
      '<img src="' + link + '" alt="A &quot;photo&quot; &lt;&amp;&gt;">'
    );
  });
  it("never uses the owner's image filename as a shared label", () => {
    const image = { ...item, title: "" };
    for (const format of formats) expect(uploadLink(image, format)).not.toContain(item.filename);
    expect(uploadLink(image, "HTML")).toContain('alt=""');
    expect(uploadLink(image, "Markdown")).toMatch(/^!\[\]/);
  });
  it("never embeds private links", () => {
    for (const format of formats)
      expect(uploadLink({ ...item, visibility: "private" }, format)).toBe(
        location.origin + "/uploads/example"
      );
  });
  it("links files instead of embedding them", () => {
    const file = { ...item, kind: "file", title: "", direct_url: "/f/example/photo.jpg" };
    expect(uploadLink(file, "Markdown")).toBe(
      "[photo.jpg](<" + location.origin + file.direct_url + ">)"
    );
    expect(uploadLink(file, "BBCode")).toBe(
      "[url=" + location.origin + file.direct_url + "]photo.jpg[/url]"
    );
  });
});
