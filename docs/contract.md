# Contract between Rust and the UI

The shapes, commands, events and permissions that connect `src-tauri/` and `src/`.

## Shapes

`src-tauri/src/model.rs` and `src/api/types.ts` describe the same shapes. Change both files in the same edit. Serde uses camelCase.

## Commands

The UI calls Rust only through `src/api/index.ts`. A new command needs four edits:

1. a method on `Core`
2. a function in `commands.rs`
3. an entry in `generate_handler!` in `lib.rs`
4. a wrapper in `api/index.ts`

Tauri maps camelCase argument keys from JavaScript to snake_case Rust arguments.

Known gap: there is no command to open a web URL or the download folder.

## Events

- `download-updated`: a full `Download`
- `download-removed`: `{id}`
- `tools-changed`
- `clipboard-link`: `{url}`, to the clipboard prompt window
- `clipboard-add`: `{url}`, to the main window
- `tool-install-progress`
- `app-update-progress`: `{downloaded, total}` in bytes, at most once per percent

## Permissions

A JavaScript call to a window API needs its permission in `src-tauri/capabilities/default.json`. Rust-side plugin calls (dialog, opener, clipboard, updater) need no permission.

## App updates

`check_app_update` returns `AppUpdate | null` and keeps the found update in `Core`. `install_app_update` installs that update and restarts the app, so its promise settles only when a step fails. The feed URL and the public key are in `tauri.conf.json` (`plugins.updater`). How to publish a release: `docs/release.md`.
