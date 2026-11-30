// Single place that knows where the app version lives.
//   node scripts/version.mjs check          fail unless every location agrees
//   node scripts/version.mjs set 0.2.0      write the version to every location
// Files are edited as text so formatting and key order never change.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const read = (f) => readFileSync(join(root, f), "utf8");
const write = (f, s) => writeFileSync(join(root, f), s);

const jsonVersion = /("version"\s*:\s*")([^"]+)(")/g;
// Each location: file, a global regex whose 2nd group is the version, and how many matches count.
const locations = [
  { file: "package.json", re: jsonVersion, count: 1 },
  // Root version, then packages[""].version (the first two "version" keys in the file).
  { file: "package-lock.json", re: jsonVersion, count: 2 },
  { file: "src-tauri/tauri.conf.json", re: jsonVersion, count: 1 },
  // release-please's record of the last release; a manual release must keep it in step.
  { file: ".release-please-manifest.json", re: /("\."\s*:\s*")([^"]+)(")/g, count: 1 },
  { file: "src-tauri/Cargo.toml", re: /(\[package\][^[]*?\nversion\s*=\s*")([^"]+)(")/g, count: 1 },
  { file: "src-tauri/Cargo.lock", re: /(name = "openmusix"\nversion = ")([^"]+)(")/g, count: 1 },
];

function versionsOf({ file, re, count }) {
  const found = [...read(file).matchAll(re)].slice(0, count).map((m) => m[2]);
  if (found.length !== count) throw new Error(`${file}: expected ${count} version(s), found ${found.length}`);
  return found;
}

function setVersion({ file, re, count }, v) {
  let n = 0;
  const out = read(file).replace(re, (all, a, _old, c) => (n++ < count ? `${a}${v}${c}` : all));
  if (n < count) throw new Error(`${file}: version not found`);
  write(file, out);
}

const [cmd, arg] = process.argv.slice(2);

if (cmd === "check") {
  const found = locations.flatMap((l) => versionsOf(l).map((v) => [l.file, v]));
  for (const [file, v] of found) console.log(`${v.padEnd(10)} ${file}`);
  if (new Set(found.map(([, v]) => v)).size !== 1) {
    console.error("\nVersions disagree. Run: npm run version:set -- <x.y.z>");
    process.exit(1);
  }
} else if (cmd === "set") {
  if (!arg || !SEMVER.test(arg)) {
    console.error("Usage: node scripts/version.mjs set <x.y.z>");
    process.exit(1);
  }
  for (const l of locations) setVersion(l, arg);
  console.log(`Set version ${arg} in ${locations.length} files.`);
} else {
  console.error("Usage: node scripts/version.mjs check | set <x.y.z>");
  process.exit(1);
}
