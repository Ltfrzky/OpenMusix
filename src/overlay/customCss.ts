export const MAX_CUSTOM_CSS_BYTES = 32 * 1024;

// CSS escapes consume up to six hex digits and one optional whitespace character.
const ESCAPE = /\\(?:([\da-f]{1,6})(?:\r\n|[\t\n\r\f ])?|(\r\n|[\n\r\f])|([\s\S]))/gi;
const decode = (s: string) => s.replace(ESCAPE, (_, hex: string, newline: string, char: string) =>
  hex ? String.fromCodePoint(Math.min(parseInt(hex, 16) || 0xfffd, 0x10ffff)) : newline ? "" : char);

/** Only inline data, fragments and relative same-origin resources are allowed. */
function allowedResource(raw: string): boolean {
  const token = raw.trim().replace(/^["']|["']$/g, "");
  // Also reject authority-like raw prefixes, rather than depending on how a
  // browser recovers invalid CSS escapes such as a single backslash before h.
  if (token.replace(/\\/g, "/").startsWith("//")) return false;
  const value = decode(token)
    .replace(/[\s\x00-\x1f\x7f]/g, "");
  if (/^data:/i.test(value) || value.startsWith("#")) return true;
  // Special-scheme URL parsers treat backslashes as slashes. Reject leading
  // backslashes conservatively, including ambiguous single-backslash authorities.
  if (value.startsWith("\\")) return false;
  const normalized = value.replace(/\\/g, "/");
  return !normalized.startsWith("//") && !/^[a-z][a-z\d+.-]*:/i.test(normalized);
}

/** Read CSS without invoking a browser parser (which could start fetching resources).
 * Comments are removed outside strings, then escaped identifiers and URL contents are
 * decoded only for comparison. The original escapes remain in the injected text.
 */
export function sanitizeCustomCss(input: string): { css: string; imports: number; urls: number } {
  // Bound work even for a snapshot supplied by an older or third-party backend.
  if (new TextEncoder().encode(input).length > MAX_CUSTOM_CSS_BYTES) return { css: "", imports: 0, urls: 0 };
  const escapeEnd = (s: string, i: number) => {
    const match = s.slice(i).match(/^\\(?:[\da-f]{1,6}(?:\r\n|[\t\n\r\f ])?|\r\n|[\s\S])/i);
    return i + (match?.[0].length ?? 1);
  };
  const stringEnd = (s: string, start: number) => {
    let i = start + 1;
    while (i < s.length) {
      // A raw newline ends a bad CSS string; later declarations still get parsed.
      if (/[\n\r\f]/.test(s[i])) break;
      if (s[i] === "\\") i = escapeEnd(s, i);
      else if (s[i++] === s[start]) break;
    }
    return i;
  };
  let source = "";
  for (let i = 0; i < input.length;) {
    if (input[i] === '"' || input[i] === "'") {
      const end = stringEnd(input, i);
      source += input.slice(i, end); i = end;
    } else if (input.startsWith("/*", i)) {
      const end = input.indexOf("*/", i + 2);
      i = end < 0 ? input.length : end + 2;
    } else if (input[i] === "\\") {
      const end = escapeEnd(input, i);
      source += input.slice(i, end); i = end;
    } else source += input[i++];
  }
  // Imports may have media queries/functions and quoted semicolons.
  const importEnd = (start: number) => {
    let depth = 0;
    for (let i = start; i < source.length;) {
      const char = source[i];
      if (char === '"' || char === "'") { i = stringEnd(source, i); continue; }
      if (char === "\\") { i = escapeEnd(source, i); continue; }
      if (char === "(") depth++;
      if (char === ")") depth = Math.max(0, depth - 1);
      if (char === ";" && depth === 0) return i + 1;
      i++;
    }
    return source.length;
  };
  const urlEnd = (open: number) => {
    let i = open + 1;
    while (i < source.length && /\s/.test(source[i])) i++;
    if (source[i] === '"' || source[i] === "'") {
      i = stringEnd(source, i);
      while (i < source.length && /\s/.test(source[i])) i++;
      return source[i] === ")" ? i + 1 : i;
    }
    // An unquoted bad-url token recovers at the first unescaped closing
    // parenthesis, even when it contains an invalid quote or opening paren.
    while (i < source.length) {
      if (source[i] === "\\") i = escapeEnd(source, i);
      else if (source[i++] === ")") break;
    }
    return i;
  };
  let css = "", imports = 0, urls = 0;
  const functions: string[] = [];
  const stringResources = new Set(["image-set", "-webkit-image-set", "src"]);
  for (let i = 0; i < source.length;) {
    const start = i;
    if (source[i] === '"' || source[i] === "'") {
      i = stringEnd(source, i);
      const token = source.slice(start, i);
      if (stringResources.has(functions.at(-1) ?? "") && !allowedResource(token)) {
        urls++; css += " ";
      } else css += token;
      continue;
    }
    if (source[i] === ")") functions.pop();
    if (source[i] === "(") functions.push("");
    const at = source[i] === "@";
    if (at) i++;
    if (at || /[a-z_\\-]/i.test(source[i])) {
      if (at) while (/\s/.test(source[i] ?? "") && i < source.length) i++;
      const nameStart = i;
      while (i < source.length) {
        if (source[i] === "\\") i = escapeEnd(source, i);
        else if (/[\w-]/.test(source[i])) i++;
        else break;
      }
      const name = decode(source.slice(nameStart, i)).toLowerCase();
      // Leave a separator so removal cannot join tokens into a new url/import.
      if (at && name === "import") { i = importEnd(i); imports++; css += " "; continue; }
      let open = i;
      while (open < source.length && /\s/.test(source[open])) open++;
      if (!at && name === "url" && source[open] === "(") {
        i = urlEnd(open);
        const value = source.slice(open + 1, source[i - 1] === ")" ? i - 1 : i);
        if (!allowedResource(value)) { urls++; css += " "; continue; }
      } else if (!at && source[open] === "(") {
        functions.push(name);
        i = open + 1;
      }
    }
    if (i === start) i++;
    css += source.slice(start, i);
  }
  return { css, imports, urls };
}

/** The only user-CSS DOM sink. No HTML parsing, including for </style> text. */
export function customCss(node: HTMLElement, value: string) {
  let element: HTMLStyleElement | null = null;
  const update = (text: string) => {
    const { css } = sanitizeCustomCss(text);
    if (!css.trim()) { element?.remove(); element = null; return; }
    if (!element) {
      element = node.ownerDocument.createElement("style");
      node.appendChild(element);
    }
    element.textContent = css;
  };
  update(value);
  return { update, destroy() { element?.remove(); } };
}
