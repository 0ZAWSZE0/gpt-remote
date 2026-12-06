import { createElement } from "react";
import ReactMarkdown from "react-markdown";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  localImageRequestUrl,
  markdownUrlTransform,
  normalizeLocalImagePath,
  prepareMarkdownSource,
} from "./local-image";

describe("local image URLs", () => {
  it("recognizes Windows drive, file URL, UNC, and supported Unix image paths", () => {
    expect(normalizeLocalImagePath("D:\\code\\shot.png")).toBe(
      "D:/code/shot.png"
    );
    expect(normalizeLocalImagePath("file:///D:/code/shot.webp")).toBe(
      "D:/code/shot.webp"
    );
    expect(normalizeLocalImagePath("D:%5C%5Ccode%5C%5Cshot.png")).toBe(
      "D:/code/shot.png"
    );
    expect(normalizeLocalImagePath("/D:/code/shot.png")).toBe(
      "D:/code/shot.png"
    );
    expect(normalizeLocalImagePath("\\\\server\\share\\shot.jpg")).toBe(
      "\\\\server\\share\\shot.jpg"
    );
    expect(normalizeLocalImagePath("/home/owner/shot.gif")).toBe(
      "/home/owner/shot.gif"
    );
    expect(normalizeLocalImagePath("D:\\code\\notes.txt")).toBeNull();
    expect(normalizeLocalImagePath("https://example.com/shot.png")).toBeNull();
  });

  it("maps local Markdown images through the authenticated Host image route", () => {
    expect(localImageRequestUrl("host-1", "D:/code/shot one.png")).toBe(
      "/api/hosts/host-1/image?path=D%3A%2Fcode%2Fshot%20one.png"
    );
    expect(markdownUrlTransform("host-1", "D:/code/shot.png", "src")).toBe(
      "/api/hosts/host-1/image?path=D%3A%2Fcode%2Fshot.png"
    );
  });

  it("leaves normal web URLs on the standard safe transform", () => {
    expect(
      markdownUrlTransform("host-1", "https://example.com/shot.png", "src")
    ).toBe("https://example.com/shot.png");
    expect(markdownUrlTransform("host-1", "javascript:alert(1)", "src")).toBe(
      ""
    );
  });

  it("keeps separators before dot-directories in local Markdown images", () => {
    const markdown =
      "![shot](D:\\code\\gpt-remote\\.scratch\\screenshots\\shot.png)";
    const html = renderToStaticMarkup(
      createElement(
        ReactMarkdown,
        {
          urlTransform: (url, key) => markdownUrlTransform("host-1", url, key),
        },
        prepareMarkdownSource(markdown)
      )
    );

    expect(html).toContain(
      "path=D%3A%2Fcode%2Fgpt-remote%2F.scratch%2Fscreenshots%2Fshot.png"
    );
  });
});
