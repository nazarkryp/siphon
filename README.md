# Siphon

Siphon is a small desktop downloader for videos and files. It uses Tauri 2 with a Rust backend (`src-tauri/`) and a React + TypeScript UI (`src/`).

## Requirements

- Node.js and npm
- Rust (stable) with cargo
- The Tauri system packages for your OS: <https://tauri.app/start/prerequisites/>. On macOS, this is the Xcode Command Line Tools.

## Run

```sh
npm install
npm run tauri dev
```

The first run compiles all Rust crates and takes some minutes.

## Build

```sh
npm run tauri build
```

The installers go to `src-tauri/target/release/bundle/`. This command makes no update files, so it needs no signing key. For a release, use the release scripts (see [Release](#release)).

On macOS, this command builds the app and puts it in `/Applications`. It replaces an older `Siphon.app` there. Quit Siphon first.

```sh
npm run install:mac
```

## Release

Siphon updates itself from NKryp (`dl.nkryp.dev`, product `siphon`). Releases are managed at <https://admin.nkryp.dev>. Installers of the latest stable release:

- Windows: <https://dl.nkryp.dev/siphon/latest/windows-x64.exe>
- macOS (Apple Silicon): <https://dl.nkryp.dev/siphon/latest/macos-arm64.dmg>

Once on each machine: copy `.env.example` to `.env` and fill in the API key. Put the signing key at `~/.tauri/siphon.key`. It has no password. Git ignores `.env`.

Release a new version on the Mac:

```sh
npm run release:mac -- --version patch --notes NOTES.md
```

| Mac | Windows | Meaning |
|---|---|---|
| `--version patch` | `-Version patch` | New version: 1.0.0 → 1.0.1 |
| `--version minor` | `-Version minor` | 1.0.0 → 1.1.0 |
| `--version major` | `-Version major` | 1.0.0 → 2.0.0 |
| `--version 2.0.0` | `-Version 2.0.0` | Exactly this version |
| `--notes FILE` | `-Notes FILE` | Release notes. Used only when the release is created |
| `--draft` | `-Draft` | Upload, but do not publish |
| `--rebuild` | `-Rebuild` | Build even if nothing changed |

Without `--version`, the version stays. If a run fails after it set the version, run again without `--version`.

Without `--draft`, the script publishes the release. Users get it after you promote it to `stable` in the NKryp admin. A published release cannot change. To fix it, publish a new version.

Mac and Windows in one release: run the Mac with `--draft`, then pull the version change on the Windows PC and run `npm run release:win` there, without `-Version`.

Guide: `docs/RELEASING.md`.

## External tools

- Siphon uses yt-dlp to resolve links from video sites.
- Siphon uses ffmpeg to join HLS segments and separate video and audio streams. It only copies the streams and never re-encodes them.

Install both from the Settings screen, or put them on your PATH. A download that needs ffmpeg waits until Siphon finds it.

## App data

Siphon keeps `settings.json`, `downloads.json` and the installed tools in its app data folder:

| OS | Folder |
|---|---|
| Windows | `%APPDATA%\dev.siphon.app\` |
| macOS | `~/Library/Application Support/dev.siphon.app/` |
| Linux | `~/.local/share/dev.siphon.app/` |

## Docs

- `docs/app.md`: requirements and the feature list.
- `docs/Siphon.html`: the design source.
- `docs/DESIGN.md`: the design rules.
- `docs/frontend.md`, `docs/contract.md`, `docs/resolve.md`, `docs/pipeline.md`, `docs/tools.md`, `docs/clipboard.md`: architecture and rules for each area.
- `docs/RELEASING.md`: how to release a new version.
- `docs/release.md`: app updates, the signing key and the release scripts.
- `CLAUDE.md`: the index of these docs, and the checks a change must pass.
