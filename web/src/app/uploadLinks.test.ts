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
  download_url: "/f/example/photo.jpg",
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
  it("never embeds private links", () => {
    for (const format of formats)
      expect(uploadLink({ ...item, visibility: "private" }, format)).toBe(
        location.origin + "/uploads/example"
      );
  });
  it("links files instead of embedding them", () => {
    const file = { ...item, kind: "file", title: "", direct_url: item.download_url };
    expect(uploadLink(file, "Markdown")).toBe(
      "[photo.jpg](<" + location.origin + item.download_url + ">)"
    );
    expect(uploadLink(file, "BBCode")).toBe(
      "[url=" + location.origin + item.download_url + "]photo.jpg[/url]"
    );
  });
});
