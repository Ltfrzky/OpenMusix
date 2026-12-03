// Single place that knows where the app version lives.
//   node scripts/version.mjs check          fail unless every location agrees
//   node scripts/version.mjs set 0.2.0      write the version to every location
// Files are edited as text so formatting and key order never change.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { locations, versionsOf, setVersions } from "./versionLib.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const read = (f) => readFileSync(join(root, f), "utf8");
const write = (f, s) => writeFileSync(join(root, f), s);

const [cmd, arg] = process.argv.slice(2);

if (cmd === "check") {
  const found = locations.flatMap((l) => versionsOf(l, read(l.file)).map((v) => [l.file, v]));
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
  setVersions(arg, read, write);
  console.log(`Set version ${arg} in ${locations.length} files.`);
} else {
  console.error("Usage: node scripts/version.mjs check | set <x.y.z>");
  process.exit(1);
}
