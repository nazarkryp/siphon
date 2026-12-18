# Release

How a Siphon release gets to the users. Siphon updates itself from App Center, a self-hosted
update server at `https://app.nkryp.dev` (app slug `siphon`). The full server guide is
`docs/PUBLISHING.md` in the App Center repository.

## Parts

| Part | Where |
|---|---|
| Feed URL and public key | `src-tauri/tauri.conf.json`, `plugins.updater` (channel `stable`) |
| Update files and `.sig` files | `bundle.createUpdaterArtifacts: true` |
| Check, download, verify, install | `src-tauri/src/app_update.rs`, `Core::check_app_update` / `install_app_update` |
| Upload to App Center | `scripts/publish.sh` and `scripts/publish.ps1`, copies from the App Center repository |
| Build and upload | `scripts/release-mac.sh` (`npm run release:mac`), `scripts/release-win.ps1` (`npm run release:win`) |

## Once per app

1. Make the signing key: `npm run tauri signer generate -- -w ~/.tauri/siphon.key`. Keep
   `siphon.key` and its password secret. Never put them in the repository.
2. Put the text of `~/.tauri/siphon.key.pub` into `plugins.updater.pubkey`. The release scripts stop
   while it starts with `SET-ME`.
3. In the App Center admin UI (`https://app.nkryp.dev/admin`): create the app `siphon` with the
   framework `tauri`, set the same public key, and make an API key.
4. Copy `~/.tauri/siphon.key` to the Windows PC, to the same path.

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

The scripts publish by default. `--draft` (Mac) or `-Draft` (Windows) only uploads to a draft.
Users see a release only after the publish step. A published release cannot change: fix it with a
new version. Both scripts take `--channel beta` / `-Channel beta`, but the app asks only for
`stable` releases.

Check the feed as an old version. Expect `200` and the new version:

```bash
curl -i 'https://app.nkryp.dev/updates/tauri/siphon/darwin/aarch64/0.0.0?channel=stable'
curl -i 'https://app.nkryp.dev/updates/tauri/siphon/windows/x86_64/0.0.0?channel=stable'
```

## Secrets

Both release scripts read `.env` in the repository root. Git ignores it. `.env.example` lists the
names; copy it to `.env` on each machine and fill in the values.

| Name | Value |
|---|---|
| `APP_CENTER_API_KEY` | the API key of the app `siphon` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | the password of `~/.tauri/siphon.key` |
| `TAURI_SIGNING_PRIVATE_KEY` | optional. Without it, the scripts read `~/.tauri/siphon.key` |

- The scripts read the file as `NAME=value` lines. They never run it as a script. `#` starts a
  comment, quotes around a value are removed, and a bad line stops the script.
- A variable that is already set in the environment wins over the file.
- The values are plain text. Never commit `.env`, and never paste its values in a chat or a log.
- Vite also loads `.env`, but it gives only `VITE_` names to the app. Never give a secret a
  `VITE_` name.

## Rules

- A release script builds only when the build of this version is missing, or when a file that
  goes into the build is newer than it. Otherwise it uploads the last build again. `--rebuild`
  (Mac) or `-Rebuild` (Windows) always builds. Not build inputs: the top-level dot folders,
  `*.local`, `node_modules`, `dist`, `publish`, `docs`, `site`, `scripts`, `src-tauri/target`,
  `src-tauri/gen` and Markdown files. Every other file counts, so a new input causes a build, not a
  stale release.
- A development build (`npm run tauri dev`) checks for updates but cannot install them.
- `npm run install:mac` builds without update files, so it needs no signing key.
- The install verifies the signature before Siphon stops the running downloads. A file with a
  wrong signature changes nothing.

## Known gaps

- The app is not signed with an Apple or a Windows code-signing certificate. macOS Gatekeeper and
  Windows SmartScreen warn on the first install from the download page. Updates through the app
  do not get this warning.
- No builds for Intel Macs or Linux.
