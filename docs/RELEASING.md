# Releasing Siphon

How a new Siphon version gets to users. For agents and code details, see `docs/release.md`.

## How it works

1. You run a release script on a machine: `release:mac` on the Mac, `release:win` on Windows.
2. The script sets the new version, builds the app and signs the update file with your key.
3. It uploads the files to NKryp (<https://admin.nkryp.dev>, product `siphon`) and publishes the
   release.
4. You promote the release to `stable` in the admin. Before that, no user gets it.
5. Installed apps ask NKryp for a newer version at start. They show a banner with "Install and
   restart". The user clicks it, Siphon installs the update and restarts. Running downloads
   continue after the restart.
6. New users get the installer of the latest stable release from
   <https://dl.nkryp.dev/siphon/latest/windows-x64.exe> or
   <https://dl.nkryp.dev/siphon/latest/macos-arm64.dmg>.

An installed app accepts only updates signed with your key (`~/.tauri/siphon.key`). Without that
key, you can never update the installed apps again. Keep a backup of it in a safe place: it has no
password, so anyone who has the file can sign an update.

## Set up once on each machine

1. Copy the signing key to `~/.tauri/siphon.key` (Windows: `%USERPROFILE%\.tauri\siphon.key`).
2. Copy `.env.example` to `.env` in the repo root and fill in:

   ```
   NKRYP_API_KEY=<API key of the product in the NKryp admin>
   ```

   `siphon.key` has no password, so leave `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` empty. Git ignores
   `.env`. Never commit it.
3. Install `jq`. On Windows, also install Git for Windows: its bash runs the upload script.

## Release for Mac only

1. Write the release notes in `NOTES.md`: only what changed in this version.
2. Run:

   ```
   npm run release:mac -- --version patch --notes NOTES.md
   git commit -am "Release 1.0.1"
   git push
   ```
3. Promote the release to `stable` in the admin.

## Release for Mac and Windows

Mac:

```
npm run release:mac -- --version patch --notes NOTES.md --draft
git commit -am "Release 1.0.1"
git push
```

Windows (PowerShell):

```
git pull
npm run release:win
```

The Mac uploads its files to a draft. Windows adds its files and publishes. Then promote the
release to `stable` in the admin. Users on both get the update at the same time. Do not pass
`-Version` on Windows: it already has the new version from the pull.

NKryp deletes a draft that is not published within 7 days.

## Macs that still have 1.0.0

Siphon 1.0.0 for macOS asks the old server, App Center (`app.nkryp.dev`), and accepts only files
signed with the old key. So sign the first new release again with the old key and upload it to App
Center, once:

1. Before you copy the new `siphon.key` to the Mac, rename the old one. Without the old key, these
   Macs need an install by hand:

   ```
   mv ~/.tauri/siphon.key ~/.tauri/siphon-1.0.0.key
   ```
2. After `npm run release:mac`, run this on the Mac, with the version of that release and the path
   of the App Center repository. The first command replaces the `.sig` file in `publish/`, so the
   upload to NKryp must be done before:

   ```
   npm run tauri -- signer sign -f ~/.tauri/siphon-1.0.0.key -p '<old password>' \
     --app-version 1.0.1 publish/macos-arm64/update/Siphon_1.0.1_aarch64.app.tar.gz
   APP_CENTER_API_KEY=<old API key> bash ../app-center/scripts/publish.sh \
     --server https://app.nkryp.dev --app siphon --version 1.0.1 --os macos --arch arm64 \
     --dir publish/macos-arm64 --notes NOTES.md --publish
   ```

After this update, the app asks NKryp and accepts only the new key. Keep App Center on until all
Macs have it.

## Options

| Mac | Windows | Meaning |
|---|---|---|
| `--version patch` | `-Version patch` | 1.0.0 → 1.0.1 (fixes) |
| `--version minor` | `-Version minor` | 1.0.0 → 1.1.0 (new features) |
| `--version major` | `-Version major` | 1.0.0 → 2.0.0 (big changes) |
| `--version 2.0.0` | `-Version 2.0.0` | Exactly this version |
| `--notes FILE` | `-Notes FILE` | Release notes. Only the run that creates the release uses them |
| `--draft` | `-Draft` | Upload, but do not publish |
| `--rebuild` | `-Rebuild` | Build even if nothing changed |

## Good to know

- **Version.** Without `--version`, the version stays. Installed apps offer an update only when
  the release version is higher than theirs.
- **Published is final.** A published release cannot change. To fix a bad release, publish a new
  version.
- **No rebuild without changes.** The script builds only when a file of the app changed since the
  last build. Otherwise it uploads the last build again.
- **Failed run.** Run the same command again, without `--version`. With `--version`, it would set
  the next number again.
- **A draft that never got published.** Run the script again without `--draft`. It uploads the same
  files and publishes.
- **No user gets the update.** Look in the admin if the release is promoted to `stable`.
- **First install warning.** The app has no Apple or Windows code-signing certificate. macOS and
  Windows warn on the first install of a downloaded installer. Updates through the app have no
  warning.

## Check a release

After the promotion, the feed must answer `200` with the new version. `204` means that no stable
release has a build for that system:

```
curl 'https://dl.nkryp.dev/siphon/updates?platform=darwin&arch=aarch64&version=0.0.0&channel=stable'
curl 'https://dl.nkryp.dev/siphon/updates?platform=windows&arch=x86_64&version=0.0.0&channel=stable'
```
