# Siphon

A small desktop downloader for videos and files. Stack: Tauri 2 with a Rust backend (`src-tauri/`) and React + TypeScript (`src/`).

Branches: work on `main`. Create, switch to or push another branch or a worktree only when the user asks for it. When the session starts in a worktree or on another branch, stay there.

## Docs

Before you change an area, read its doc.

| Area | Read when you change |
|---|---|
| **Features**: `docs/app.md` | a feature, a status, a setting or a supported platform |
| **Design**: `docs/DESIGN.md` | anything the UI shows |
| **Frontend**: `docs/frontend.md` | `src/` structure, themes, the window frame, or `docs/Siphon.html` |
| **Contract**: `docs/contract.md` | a shape in `model.rs` / `types.ts`, a command, an event, or a window API call |
| **Resolve**: `docs/resolve.md` | how a link becomes streams: a site, yt-dlp formats, HLS playlists, subtitles |
| **Pipeline**: `docs/pipeline.md` | how a download is added, scheduled, run, resumed, stopped or saved |
| **Tools**: `docs/tools.md` | ffmpeg steps, the compatible format, the output check, or the tool installer |
| **Clipboard**: `docs/clipboard.md` | the clipboard watch, its prompt window, or smart prefetch |
| **Release**: `docs/release.md` | app updates, the signing key, or the release and publish scripts |

## Rust rules for every change

- **External programs**: start them with `tools::command` (no console window on Windows, killed when dropped).
- **User-facing errors**: `DlError { message, hint }` (`net.rs`) becomes `Download.error`. Write the message and the hint for the user, in short plain sentences.
- **Async commands**: their futures must be `Send`. An `async move` block inside `stream.map(|x| ...)` that borrows data fails with "implementation of `FnOnce` is not general enough". Move the body into a named `async fn` (as in `resolve/hls.rs` `load_variant`).
- **Tests**: `Core` needs a Tauri `AppHandle`, so it has no unit tests. Put logic you want to test in plain functions (for example `ffmpeg_args`) and test those.

## Done

A change is done when all of these are true:

| Where | Command |
|---|---|
| `siphon/` | `npm run build` (tsc + vite) |
| `siphon/src-tauri/` | `cargo test --lib`, `cargo clippy --all-targets` (0 warnings), `cargo fmt` |

- Five tests in `core.rs` use the real ffmpeg on PATH. They skip silently when ffmpeg is missing (the conversion test also when ffmpeg has no VP9 or Opus encoder). Check with `-- --nocapture` that they did not print "skipped".
- `docs/app.md` matches the change: a user-facing feature, status, setting or supported platform that you add, change or remove has its entry updated. A finished "Later" item moves into the v1 list. The feature numbers stay in order, and the "see feature N" links are correct.
- `docs/DESIGN.md` lists each token, control or pattern you add.
- `docs/Siphon.html` shows what the components render now: each screen whose control, text, status or row action you changed is edited. A screen whose title promises a row or a state ("Queue — downloads in every status") has it. How to edit it: `docs/frontend.md`.
- The area doc from [Docs](#docs) states each rule that you add or change.

`cargo test --lib -- --ignored` also runs the network test, which installs the real yt-dlp release (18 MB).

## Ask first

- Run the app: `npm run tauri dev` from `siphon/`. It opens a window on the user's PC.
- Install on macOS: `npm run install:mac` builds the release app and replaces `/Applications/Siphon.app`.
