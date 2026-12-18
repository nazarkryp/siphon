# Frontend

How `src/` is built, how the window frame works on each platform, and how to edit the design preview. The visual rules are in `docs/DESIGN.md`.

## Structure

- `src/styles/tokens.css` is the only place that defines colors, sizes, radii and shadows. Components use its variables.
- State: `src/state/reducer.ts` + `store.tsx`. Events update downloads by id. `dialogs.ts` opens Add link, Settings, Options and Remove.
- Screens are in `src/features/<feature>/`, shared controls in `src/components/`.
- The window works from 900 × 600 px, and narrow widths hide the Speed and Time-left columns.

## Themes

`Settings.theme` is `system`, `light` or `dark`. `lib/theme.ts` sets `data-theme` on `<html>`, and `tokens.css` redefines the color and shadow tokens under `:root[data-theme="dark"]`. A new color token needs a value in both blocks. `Core::apply_theme` gives the theme to the native window frame.

## Window frame

- On Windows and Linux the window has no system frame (`decorations: false`), and `WindowBar` draws the caption buttons.
- On macOS, `tauri.macos.conf.json` replaces the whole window entry (Tauri does not merge arrays, so change both files): native frame, `titleBarStyle: "Overlay"`, and traffic lights centred in the 56 px bar. `WindowBar` then draws no buttons (`lib/platform.ts` `isMac`).
- The link form sits in `WindowBar`, so `QueueScreen` renders the bar. The loading and error screens render an empty bar.
- On macOS a `Dialog` with a footer is a sheet (`dialog--sheet`): it hangs from the 56 px bar, has no Close button, and shows the title in the body. So every such dialog needs a Cancel or Close button in its footer.

## Editing the design preview

`docs/Siphon.html` is a bundled export, and Read cannot use it directly. Each screen is a static DOM snapshot (no JS) in a gzip+base64 entry of the `__bundler/manifest` script. The one `__bundler/template` script holds the board page as a JSON string: one section with a title and a 1200 px wide iframe per screen. The iframe height is the app window height, so make it tall enough to show the whole screen. `__bundler/page_order` lists the screens.

1. `scripts/siphon-html.py unpack docs/Siphon.html <dir>`.
2. Edit the body of `<dir>/<id>.html`. Each file starts with a 224 KB `<style>`; skip it.
   For a new screen, add a `<id>.html`, a section in `template.html` and the id in `page_order.json`.
3. `npm run build`, then `scripts/siphon-html.py pack <dir> docs/Siphon.html --css dist/assets/index-*.css`. `--css` puts the current app CSS into every screen.
4. Check the result in a browser: a screen that scrolls inside its iframe hides content.

## Known gaps

The install flow and most screens are not yet tested by hand in the running app.
