// Manual release: npm run release -- 0.2.0
// Bumps every version location, commits, and tags vX.Y.Z locally. Pushing the tag starts release.yml.
import { execFileSync } from "node:child_process";

const version = process.argv[2];
if (!version || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error("Usage: npm run release -- <x.y.z>");
  process.exit(1);
}
const run = (cmd, args) => execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim();

if (run("git", ["branch", "--show-current"]) !== "main") {
  console.error("Releases are cut from main.");
  process.exit(1);
}
if (run("git", ["status", "--porcelain"])) {
  console.error("Working tree is not clean.");
  process.exit(1);
}
const tag = `v${version}`;
if (run("git", ["tag", "--list", tag])) {
  console.error(`Tag ${tag} already exists.`);
  process.exit(1);
}

run("node", ["scripts/version.mjs", "set", version]);
run("node", ["scripts/version.mjs", "check"]);
run("git", ["add", "package.json", "package-lock.json", "src-tauri/tauri.conf.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock", ".release-please-manifest.json"]);
run("git", ["commit", "-m", `chore(release): ${tag}`]);
run("git", ["tag", "-a", tag, "-m", `OpenMusix ${tag}`]);
console.log(`Committed and tagged ${tag}. To publish:\n  git push origin main ${tag}`);
