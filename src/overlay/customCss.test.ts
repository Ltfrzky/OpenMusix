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

test.each([
  'image-set("https://evil.example/a.png" 1x)',
  "-webkit-image-set('//evil/a.png' 1x)",
  String.raw`\69mage-set("https://evil.example/a.png" 1x)`,
  'src("https://evil.example/font.woff2")',
  String.raw`\73rc('//evil/a.png')`,
])("drops and counts remote strings in image functions: %s", (value) => {
  const result = sanitizeCustomCss(`.om-root{background:${value}}`);
  expect(result.urls).toBe(1);
  expect(result.css).not.toContain("evil");
});

test("checks nested image functions and every candidate, retaining local strings and type descriptors", () => {
  const result = sanitizeCustomCss('.x { background: image-set("https://evil/a" 1x, image-set("//evil/b" 2x, url(https://evil/c) 3x), src("https://evil/d"), "data:image/png;base64,AAAA" 4x, "local.png" type("image/png")) }');
  expect(result.urls).toBe(4);
  expect(result.css).not.toContain("evil");
  expect(result.css).toContain('"data:image/png;base64,AAAA"');
  expect(result.css).toContain('"local.png" type("image/png")');
});

test.each([
  String.raw`url("/\\host/a.png")`, String.raw`url(\\host/a.png)`, String.raw`url(\\\\host/a.png)`,
  String.raw`url("/\host/a.png")`,
  String.raw`url("\2f\5c host/a.png")`,
  'url(ftp://evil/a)', 'url(blob:https://evil/id)', 'url(javascript:alert)',
  'url(file:///tmp/image.png)', 'url(custom:resource)',
])("rejects backslash authorities and non-data schemes: %s", (value) => {
  expect(sanitizeCustomCss(`.x{background:${value}}`)).toEqual({ css: '.x{background: }', imports: 0, urls: 1 });
});

test.each(['image-set', '-webkit-image-set', 'src', String.raw`im/**/age-\73 et`])("image resource allow-list also applies to strings in %s", (name) => {
  const result = sanitizeCustomCss(`.x{background:${name}("/\\\\host/a" 1x, "file:///tmp/a" 2x, "data:image/png;base64,AAAA" 3x, "#mask" 4x)}`);
  expect(result.urls).toBe(2);
  expect(result.css).not.toContain("host/a");
  expect(result.css).not.toContain("file:");
  expect(result.css).toContain('"data:image/png;base64,AAAA"');
  expect(result.css).toContain('"#mask"');
});

test.each(['data:image/png;base64,AAAA', '#mask', '/art/key', './local.png', '../font.woff2', 'font.woff2', String.raw`folder\\image.png`])("keeps allowed resource reference %s", (value) => {
  const css = `.x{background:url("${value}")}`;
  expect(sanitizeCustomCss(css)).toEqual({ css, imports: 0, urls: 0 });
});

test.each([
  '.om-root{background-image:image-set(var(--absent, "https://evil.example/a.png") 1x)}',
  '--u:"https://evil.example/a.png"; .om-root{background-image:image-set(var(--u) 1x)}',
  '.om-root{background-image:image-set(var(--outer, var(--inner, "https://evil.example/a.png")) 1x)}',
])("drops and counts disallowed strings before variable substitution: %s", (css) => {
  const result = sanitizeCustomCss(css);
  expect(result.urls).toBe(1);
  expect(result.css).toBe(css.replace('"https://evil.example/a.png"', ' '));
});

test.each([
  'http://evil/a', 'HTTPS://evil/a', '//evil/a', String.raw`/\\host/a`,
  String.raw`\\\\host/a`, String.raw`h\74tps://evil/a`, 'file:///tmp/a', 'custom:resource',
])("filters disallowed quoted references in every context: %s", (value) => {
  const css = `.om-root{--u:"${value}";content:"${value}";font-family:"${value}";background:image-set(var(--u,"${value}") 1x)}`;
  const result = sanitizeCustomCss(css);
  expect(result.urls).toBe(4);
  expect(result.css).toBe('.om-root{--u: ;content: ;font-family: ;background:image-set(var(--u, ) 1x)}');
});

test("keeps ordinary text and font strings in every context", () => {
  const css = '.om-root{content:"hello";font-family:"Inter";--label:"\u266a";--u:"data:image/png;base64,AAAA";background:image-set(var(--u,"local.png") 1x)}';
  expect(sanitizeCustomCss(css)).toEqual({ css, imports: 0, urls: 0 });
});
