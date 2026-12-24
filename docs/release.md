# Release

How a Siphon release gets to the users. Siphon updates itself from NKryp, a self-hosted update
server (product slug `siphon`). The admin and the upload API are at `https://admin.nkryp.dev`. The
update feed and the files are at `https://dl.nkryp.dev`.

## Parts

| Part | Where |
|---|---|
| Feed URL and public key | `src-tauri/tauri.conf.json`, `plugins.updater` (channel `stable`) |
| Update files and `.sig` files | `bundle.createUpdaterArtifacts: true` in `src-tauri/tauri.release.conf.json`. Only the release scripts use this file |
| Check, download, verify, install | `src-tauri/src/app_update.rs`, `Core::check_app_update` / `install_app_update` |
| Upload to NKryp | `scripts/nkryp-release.sh`, a copy from the NKryp release guide. Do not edit it here |
| Build and upload | `scripts/release-mac.sh` (`npm run release:mac`), `scripts/release-win.ps1` (`npm run release:win`) |

## Once per app

1. Make the signing key: `npm run tauri signer generate -- -w ~/.tauri/siphon.key`. Keep
   `siphon.key` secret. It has no password, so the file alone can sign an update. Never put it in
   the repository.
2. Put the text of `~/.tauri/siphon.key.pub` into `plugins.updater.pubkey`. The release scripts stop
   while it starts with `SET-ME`.
3. In the NKryp admin (`https://admin.nkryp.dev`): create the product `siphon` with app
   distribution, set the same public key, and make an API key.
4. Copy `~/.tauri/siphon.key` to the Windows PC, to the same path.
5. Install `jq` on both machines, and Git for Windows on the Windows PC. `release-win.ps1` runs
   `nkryp-release.sh` with the bash of Git for Windows.

## Each release

1. Give the new version to the first release script: `--version patch|minor|major|X.Y.Z` (Mac) or
   `-Version ...` (Windows). It writes the version into `tauri.conf.json`, `package.json`,
   `package-lock.json` and `Cargo.toml`. The update feed compares it with the version of the
   installed app. A lower version stops the script. Without the option the version stays. So when
   a run fails after it set the version, run again without it.
2. Write the release notes in a Markdown file. Only the first run uses them.
3. The secrets are in `.env` in the repository root, one file on each machine (see
   [Secrets](#secrets)). Fill it once. Later releases need no typing.
4. Mac only: `npm run release:mac -- --version patch --notes NOTES.md`. It builds the app and the
   `.dmg`, uploads them and publishes the release.
5. Mac and Windows: run the Mac with `--draft` added, so it only uploads. Then on the Windows PC
   (after it has the new version): `npm run release:win`. It builds the NSIS `-setup.exe`, uploads
   it as the update file and as the installer, and publishes the release.
6. Promote the release to `stable` in the NKryp admin. Users get it only after this step.

The scripts publish by default. `--draft` (Mac) or `-Draft` (Windows) only uploads to a draft.
NKryp deletes a draft that is not published within 7 days. A published release cannot change: fix
it with a new version. NKryp takes the channel from the version: `X.Y.Z-beta.1` goes to `beta` at
once. The release scripts take only `X.Y.Z`, because the app asks only for `stable` releases.

After the promotion, check the feed as an old version. Expect `200` and the new version. `204`
means no stable release for that system. `404` means a wrong product slug:

```bash
curl -i 'https://dl.nkryp.dev/siphon/updates?platform=darwin&arch=aarch64&version=0.0.0&channel=stable'
curl -i 'https://dl.nkryp.dev/siphon/updates?platform=windows&arch=x86_64&version=0.0.0&channel=stable'
```

## Secrets

Both release scripts read `.env` in the repository root. Git ignores it. `.env.example` lists the
names; copy it to `.env` on each machine and fill in the values.

| Name | Value |
|---|---|
| `NKRYP_API_KEY` | the API key of the product `siphon` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | not needed, because `~/.tauri/siphon.key` has no password. An empty value also works |
| `TAURI_SIGNING_PRIVATE_KEY` | optional. Without it, the scripts read `~/.tauri/siphon.key` |

- The scripts read the file as `NAME=value` lines. They never run it as a script. `#` starts a
  comment, quotes around a value are removed, and a bad line stops the script.
- A variable that is already set in the environment wins over the file.
- The values are plain text. Never commit `.env`, and never paste its values in a chat or a log.
- Vite also loads `.env`, but it gives only `VITE_` names to the app. Never give a secret a
  `VITE_` name.

## Rules

- Never change the feed URL or the signing key. Installed apps keep the URL and the public key of
  their build.
- `nkryp-release.sh` uploads every `<os>-<arch>` folder in `publish/`. A release script clears
  `publish/` first, so files of an old build never go into a release.
- A release script builds only when the build of this version is missing, or when a file that
  goes into the build is newer than it. Otherwise it uploads the last build again. `--rebuild`
  (Mac) or `-Rebuild` (Windows) always builds. Not build inputs: the top-level dot folders,
  `*.local`, `node_modules`, `dist`, `publish`, `docs`, `site`, `scripts`, `src-tauri/target`,
  `src-tauri/gen` and Markdown files. Every other file counts, so a new input causes a build, not a
  stale release.
- A development build (`npm run tauri dev`) checks for updates but cannot install them.
- `npm run tauri build` and `npm run install:mac` build without update files, so they need no signing
  key. `release-win.ps1` builds again when the installer is newer than its `.sig` file.
- The install verifies the signature before Siphon stops the running downloads. A file with a
  wrong signature changes nothing.

## Known gaps

- Siphon 1.0.0 for macOS asks the old server, App Center (`app.nkryp.dev`), and has the old public
  key. It gets NKryp releases only after an update through App Center that is signed with the old
  key. How to do it once: `docs/RELEASING.md`.
- The app is not signed with an Apple or a Windows code-signing certificate. macOS Gatekeeper and
  Windows SmartScreen warn on the first install of a downloaded installer. Updates through the app
  do not get this warning.
- No builds for Intel Macs or Linux.
