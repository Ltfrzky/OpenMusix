# Releasing OpenMusix

The version is **not** bumped in feature or fix PRs. It changes only when a release is cut, so
PRs never conflict on version lines.

## Where the version lives

`package.json`, `package-lock.json`, `src-tauri/tauri.conf.json` (what the installer shows),
`src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `.release-please-manifest.json`.
`scripts/version.mjs` is the only code that knows this list. CI runs `npm run version:check` and
fails if any of them disagree.

## What bump to choose (pre-1.0)

| Change since last release | Bump |
| --- | --- |
| Only fixes, docs, chores | patch (`0.2.0` → `0.2.1`) |
| Any new user-visible feature or setting | minor (`0.2.1` → `0.3.0`) |
| Breaking change to the overlay URL, WebSocket API (`/api/v1`) or settings file | minor, and call it out in the notes |
| Stable and ready to call 1.0 | major, a deliberate decision |

Use Conventional Commit prefixes (`feat:`, `fix:`, `feat!:`); the automated path reads them.

## Path A: release PR (normal)

`release-please.yml` keeps a **chore(release)** PR open on `main`. It collects `feat`/`fix`
commits, proposes the next version and updates `CHANGELOG.md` plus every version file.

1. Merge the release PR when you want to ship.
2. release-please tags `vX.Y.Z` and creates the GitHub release, then starts `release.yml`, which
   builds the Windows, Linux and macOS installers and uploads them to that release.

While the release PR is open you can edit the proposed version by adding a commit with a
`Release-As: x.y.z` footer.

## Path B: by hand

From a clean `main`:

```powershell
npm run release -- 0.2.0
git push origin main v0.2.0
```

`npm run release` bumps every location, commits `chore(release): v0.2.0` and tags it. Pushing the
tag starts `release.yml`. Use this only if the release PR is unavailable, and merge nothing else
to `main` in between.

## Check by hand

```powershell
npm run version:check
npm run version:set -- 0.2.0   # writes all locations without committing
```
