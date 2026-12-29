import { describe, expect, it } from "vitest";
import { absoluteFontUrls } from "../print_design/font_urls";

const SHEET = "http://tauri.localhost/_app/immutable/assets/Book.css";

describe("absoluteFontUrls", () => {
  it("counts from the stylesheet, as the built app names its fonts", () => {
    expect(absoluteFontUrls('@font-face { src: url("./roboto.woff2") format("woff2"), url(/x/a.woff); }', SHEET)).toBe(
      '@font-face { src: url("http://tauri.localhost/_app/immutable/assets/roboto.woff2") format("woff2"), url("http://tauri.localhost/x/a.woff"); }'
    );
  });

  it("leaves embedded fonts and other rules as they are", () => {
    const embedded = '@font-face { src: url("data:font/woff2;base64,d09G"); }';
    expect(absoluteFontUrls(embedded, SHEET)).toBe(embedded);
    expect(absoluteFontUrls('.a { background: url("./a.png"); }', SHEET)).toBe('.a { background: url("./a.png"); }');
  });
});
