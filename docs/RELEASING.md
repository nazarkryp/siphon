# Releasing Siphon

How a new Siphon version gets to users. For agents and code details, see `docs/release.md`.

## How it works

1. You run a release script on a machine: `release:mac` on the Mac, `release:win` on Windows.
2. The script sets the new version, builds the app and signs the update file with your key.
3. It uploads the files to App Center (<https://app.nkryp.dev>, app `siphon`) and publishes the
   release.
4. Installed apps ask App Center for a newer version at start. They show a banner with "Install
   and restart". The user clicks it, Siphon installs the update and restarts. Running downloads
   continue after the restart.
5. New users get the installer from the download page: <https://app.nkryp.dev/apps/siphon>.

An installed app accepts only updates signed with your key (`~/.tauri/siphon.key`). Without that
key, you can never update the installed apps again. Keep a backup of it and its password.

## Set up once on each machine

1. Copy the signing key to `~/.tauri/siphon.key` (Windows: `%USERPROFILE%\.tauri\siphon.key`).
2. Copy `.env.example` to `.env` in the repo root and fill in:

   ```
   APP_CENTER_API_KEY=<API key of the app in the App Center admin UI>
   TAURI_SIGNING_PRIVATE_KEY_PASSWORD=<password of siphon.key>
   ```

   Git ignores `.env`. Never commit it.

## Release for Mac only

1. Write the release notes in `NOTES.md`: only what changed in this version.
2. Run:

   ```
   npm run release:mac -- --version patch --notes NOTES.md
   git commit -am "Release 1.0.1"
   git push
   ```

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

The Mac uploads its files to a draft. Windows adds its files and publishes. Users on both get the
update at the same time. Do not pass `-Version` on Windows: it already has the new version from
the pull.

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
| `--channel beta` | `-Channel beta` | Beta release. The app gets only `stable` |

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
- **First install warning.** The app has no Apple or Windows code-signing certificate. macOS and
  Windows warn on the first install from the download page. Updates through the app have no
  warning.

## Check a release

The feed must answer `200` with the new version:

```
curl 'https://app.nkryp.dev/updates/tauri/siphon/darwin/aarch64/0.0.0?channel=stable'
curl 'https://app.nkryp.dev/updates/tauri/siphon/windows/x86_64/0.0.0?channel=stable'
```
