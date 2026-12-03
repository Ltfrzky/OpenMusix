import { describe, expect, it } from "vitest";
import { locations, versionsOf, setVersion, setVersions } from "./versionLib.mjs";

describe("version text helpers", () => {
  for (const file of ["src-tauri/Cargo.lock", "src-tauri/Cargo.toml"]) {
    for (const [label, eol] of [["LF", "\n"], ["CRLF", "\r\n"]]) {
      it(`reads and replaces ${file} with ${label}, preserving formatting`, () => {
        const location = locations.find((entry) => entry.file === file);
        const prefix = file.endsWith(".lock") ? "[[package]]" : "[package]";
        const before = `${prefix}${eol}name = "openmusix"${eol}version = "0.1.1"${eol}`;
        const after = `${prefix}${eol}name = "openmusix"${eol}version = "0.2.0"${eol}`;

        expect(versionsOf(location, before)).toEqual(["0.1.1"]);
        expect(setVersion(location, before, "0.2.0")).toBe(after);
        expect(versionsOf(location, before)).toEqual(["0.1.1"]);
      });
    }
  }

  it("changes only the two app versions in package-lock.json", () => {
    const location = locations.find((entry) => entry.file === "package-lock.json");
    const text = '{"version":"0.1.1","packages":{"":{"version":"0.1.1"},"dependency":{"version":"9.0.0"}}}';
    expect(versionsOf(location, text)).toEqual(["0.1.1", "0.1.1"]);
    expect(setVersion(location, text, "0.2.0")).toBe(
      '{"version":"0.2.0","packages":{"":{"version":"0.2.0"},"dependency":{"version":"9.0.0"}}}',
    );
  });
});

describe("setVersions", () => {
  const validInputs = () => new Map([
    ["package.json", '{"version":"0.1.1"}'],
    ["package-lock.json", '{"version":"0.1.1","packages":{"":{"version":"0.1.1"}}}'],
    ["src-tauri/tauri.conf.json", '{"version":"0.1.1"}'],
    [".release-please-manifest.json", '{".":"0.1.1"}'],
    ["src-tauri/Cargo.toml", '[package]\r\nname = "openmusix"\r\nversion = "0.1.1"\r\n'],
    ["src-tauri/Cargo.lock", '[[package]]\r\nname = "openmusix"\r\nversion = "0.1.1"\r\n'],
  ]);

  it("throws before any write when the last location has no match", () => {
    const inputs = validInputs();
    inputs.set("src-tauri/Cargo.lock", 'name = "another-package"\nversion = "0.1.1"\n');
    const original = new Map(inputs);
    const writes = [];
    const write = (file, text) => {
      writes.push(file);
      inputs.set(file, text);
    };

    expect(() => setVersions("0.2.0", (file) => inputs.get(file), write))
      .toThrow("src-tauri/Cargo.lock: version not found");
    expect(writes).toEqual([]);
    expect(inputs).toEqual(original);
  });

  it("reads every input before writing all updated versions", () => {
    const inputs = validInputs();
    const reads = [];
    const writes = [];
    setVersions("0.2.0", (file) => {
      reads.push(file);
      return inputs.get(file);
    }, (file, text) => {
      expect(reads).toHaveLength(locations.length);
      writes.push(file);
      inputs.set(file, text);
    });

    expect(writes).toEqual([...inputs.keys()]);
    expect([...inputs.values()]).toEqual([
      '{"version":"0.2.0"}',
      '{"version":"0.2.0","packages":{"":{"version":"0.2.0"}}}',
      '{"version":"0.2.0"}',
      '{".":"0.2.0"}',
      '[package]\r\nname = "openmusix"\r\nversion = "0.2.0"\r\n',
      '[[package]]\r\nname = "openmusix"\r\nversion = "0.2.0"\r\n',
    ]);
  });
});
