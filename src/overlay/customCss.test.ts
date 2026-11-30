import { expect, test } from "vitest";
import { MAX_CUSTOM_CSS_BYTES, sanitizeCustomCss } from "./customCss";

test.each([
  '@import "local.css";', '/**/@IMPORT url("https://host/style");',
  '@\\69mport "x" screen;', '@im/**/port "x";',
])("strips and reports import: %s", (rule) => {
  const result = sanitizeCustomCss(`${rule}\n.om-line { color: red }`);
  expect(result.css).not.toContain("import");
  expect(result.css).toContain(".om-line { color: red }");
  expect(result.imports).toBe(1);
});

test.each([
  'url(http://host/x)', 'URL( "HTTPS://host/x" )', 'url(//host/x)',
  'u\\72l(https://host/x)', 'u/**/rl(https://host/x)',
  'url("h\\74tps://host/x")', 'url(/**/ //host/x /**/)',
  'url("\\2f\\2f host/x")', 'url("https:\\\n//host/x")',
])("strips and reports remote URL: %s", (value) => {
  const result = sanitizeCustomCss(`.om-root { background: ${value}; color: red }`);
  expect(result.css).toBe('.om-root { background:  ; color: red }');
  expect(result.urls).toBe(1);
});

test("keeps data URLs, local references, strings and ordinary CSS", () => {
  const css = '.om-root { background: url("data:image/png;base64,AAAA"); mask: url(#mask); src: url(/font.woff2); content: "@import url(https://example.com)" }';
  expect(sanitizeCustomCss(css)).toEqual({ css, imports: 0, urls: 0 });
});

test("bad strings cannot hide a later remote URL", () => {
  const result = sanitizeCustomCss('.x { content: "bad\n; background: url(https://host/x) }');
  expect(result.urls).toBe(1);
  expect(result.css).not.toContain("https://");
});

test.each(['url(foo"bar)', 'url(foo(bar)', 'url(foo\\\nbar)'])("bad URL cannot hide later remote URL: %s", (bad) => {
  const result = sanitizeCustomCss(`.x { background: ${bad}; mask: url(https://host/x) }`);
  expect(result.urls).toBe(1);
  expect(result.css).not.toContain("https://");
});

test("caps CSS by UTF-8 byte count before injection", () => {
  expect(sanitizeCustomCss("x".repeat(MAX_CUSTOM_CSS_BYTES)).css.length).toBe(MAX_CUSTOM_CSS_BYTES);
  expect(sanitizeCustomCss("x".repeat(MAX_CUSTOM_CSS_BYTES + 1)).css).toBe("");
  expect(sanitizeCustomCss("é".repeat(MAX_CUSTOM_CSS_BYTES / 2 + 1)).css).toBe("");
});

test("dropped rules cannot join surrounding text into a remote URL", () => {
  const result = sanitizeCustomCss('.x { background: u@import "x";rl(https://host/x) }');
  expect(result.css).toBe('.x { background: u rl(https://host/x) }');
  expect(result.imports).toBe(1);
});
