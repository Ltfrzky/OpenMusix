const jsonVersion = /("version"\s*:\s*")([^"]+)(")/g;
// Each location: file, a global regex whose 2nd group is the version, and how many matches count.
export const locations = [
  { file: "package.json", re: jsonVersion, count: 1 },
  // Root version, then packages[""].version (the first two "version" keys in the file).
  { file: "package-lock.json", re: jsonVersion, count: 2 },
  { file: "src-tauri/tauri.conf.json", re: jsonVersion, count: 1 },
  // release-please's record of the last release; a manual release must keep it in step.
  { file: ".release-please-manifest.json", re: /("\."\s*:\s*")([^"]+)(")/g, count: 1 },
  { file: "src-tauri/Cargo.toml", re: /(\[package\][^[]*?\r?\nversion\s*=\s*")([^"]+)(")/g, count: 1 },
  { file: "src-tauri/Cargo.lock", re: /(name = "openmusix"\r?\nversion = ")([^"]+)(")/g, count: 1 },
];

export function versionsOf({ file, re, count }, text) {
  const found = [...text.matchAll(re)].slice(0, count).map((m) => m[2]);
  if (found.length !== count) throw new Error(`${file}: expected ${count} version(s), found ${found.length}`);
  return found;
}

export function setVersion({ file, re, count }, text, version) {
  let n = 0;
  const out = text.replace(re, (all, a, _old, c) => (n++ < count ? `${a}${version}${c}` : all));
  if (n < count) throw new Error(`${file}: version not found`);
  return out;
}

export function setVersions(version, read, write) {
  // Validate every replacement before the first write so a missing match cannot
  // leave earlier files bumped. Keep each file's original text formatting.
  const updates = locations.map((location) => [
    location.file, setVersion(location, read(location.file), version),
  ]);
  for (const [file, text] of updates) write(file, text);
}
