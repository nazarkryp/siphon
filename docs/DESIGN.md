# Siphon design

Siphon follows the Notion design system: warm greys, one blue accent, soft layered shadows, flat
controls and quiet borders. When this file says nothing about a case, do what Notion does.

The code is the source of truth. This file gives the rules that the code does not show.

- Values: `src/styles/tokens.css`. Do not copy values into this file or into components.
- Shared controls: `src/components/`.
- Screens with example data: `docs/Siphon.html`. It is a preview made from the app, not a spec.

## Style

- Text is warm grey, not pure black: `--color-text` for titles, `--color-text-body` for body text,
  `--color-text-secondary` for meta lines, and `--color-text-muted` only for placeholders and
  disabled text.
- Surfaces: `--color-surface` for content, `--color-surface-alt` for bars, footers, empty-state
  panels and secondary buttons.
- One accent: blue `--color-accent`. Use it for the primary action, the selection and links. Use no
  other decoration colors. Colors other than the accent and the greys mean a status.
- Lines are thin and light (`--color-border`). Prefer space or a surface change to a line.
- Shadows: `--shadow-card` for cards and popups, `--shadow-deep` for dialogs, `--shadow-sheet` for
  macOS sheets. No shadow on items in a list.
- Radii: `--radius-sm` for small badges, `--radius-md` for controls and cards, `--radius-lg` for
  dialogs, `--radius-pill` for status pills and switches.
- Font: Inter (`--font-sans`). Use the size and weight tokens. Body text is `--font-size-md`, meta
  lines `--font-size-sm` or `--font-size-xs`. Use semibold for titles and medium for labels. Do not
  use bold for body text.
- Spacing: only the `--space-*` scale.
- Icons: `components/icons.tsx`, thin line icons in the text color. Add a new icon there.

## Controls

| Need | Use |
|---|---|
| The main action of a screen or a dialog (one per view) | `Button variant="primary"` |
| Other actions | `Button` (secondary) |
| A quiet action in a toolbar or a row | `Button variant="ghost"` or `IconButton` |
| An action inside a sentence | `Button variant="link"` |
| An action on a row that is not shown all the time | `Menu` (the "…" button) |
| On/off setting | `Switch` with the "On"/"Off" text next to it |
| A number with a small range | `NumberStepper` |
| A short list of names the user adds and removes (sites to prefetch) | `TextField` with an "Add" button (Enter adds too), then a bordered list with one `IconButton size="sm"` "Remove <name>" per row. Save also adds a name that is still in the field |
| Two to four exclusive choices | `SegmentedControl` |
| Filter of a list | `Tabs` with a count |
| A problem that blocks part of the app (a tool is missing) | `Banner tone="warning"` above the list |
| Information that the user can dismiss | `Banner tone="neutral"` |
| A newer Siphon version | `Banner tone="neutral"` above the tool banners, with "What’s new" and the primary "Install and restart". While it installs, the banner shows the progress and has no Dismiss |
| Information inside a dialog that does not block the task ("You already downloaded this link") | `Banner tone="neutral"` without Dismiss |
| A short result of an action ("Link copied.") or an error that has no place | `Notices` |
| A task that needs input | `Dialog` |
| Download status | `StatusPill`. Download type: `KindBadge` |

- An `IconButton` always has a label. The label is also the tooltip.
- A field has a visible label above it. A hint goes below it in `--font-size-xs`.
- Disabled controls use `--color-disabled-bg` and `--color-disabled-text`. Say why a control is
  disabled when the reason is not clear.

## Status

- Each download status has its own token group (`--status-<status>-bg`, `-fg`, `-bar`). A new
  status needs a new group in both themes.
- Never show a status with color only. A pill has an icon and a word. A progress bar has a text line
  below it.
- Blue means active, grey queued or waiting, brown paused, purple ffmpeg work (merging, converting,
  with a striped bar), green done, orange failed. Orange is the error color. Siphon uses no red,
  except the Windows Close button on hover.
- "File missing" (a finished file that was moved or deleted) uses the failed tone and has no token
  group of its own, as converting uses the merging tone. Its row is a message row like a failed
  row: the message, a hint, and link buttons ("Download again", "Remove from list") in
  `.queue-row__links`.
- An error shows the message in `--status-failed-fg` and the fix hint below it in the body color.
- A tool pill in Settings uses the download tones: grey "Checking…", green "Ready" or "Up to date",
  brown "Update available" (a newer release exists, with a download icon), orange "Not found" for
  a required tool and grey "Not found" for an optional one. The pill shows the found version.
- The MP4 copy of a finished download (`compatibleCopy`) keeps the row Done with its green pill,
  because the original file is already there. While it runs, the progress cell shows the merging
  tone with stripes and the Time-left column its estimate. A failed or interrupted copy uses the
  message row of a failed download, with the pill still Done.
- An app update uses the tool install pattern: the progress text and a blue bar
  (`UpdateProgress`), or the error in the failed tone. Release notes show as plain text in a
  bordered box (`.app-update__notes`), 160 px high at most, and scroll inside it.
- A link after a text in a progress cell (`.queue-row__sub--wrap`) goes to the next line when
  both do not fit. Never let "…" cut off a link.

## Layout

- The window works from 900 × 600 px. Below 1000 px the Speed and Time-left columns are hidden.
  Check every screen at 900 px wide.
- The queue columns use the `--col-*` tokens, so the header and every row line up. A new column
  needs a token.
- The window bar holds the logo, the link form and the Settings button. On Windows and Linux it also
  draws the caption buttons. On macOS it leaves `--window-traffic-lights-width` free for the native
  buttons.
- On macOS a dialog with a footer is a sheet: it hangs from the window bar, has no Close button, and
  shows its title in the body. So every dialog footer has a Cancel or Close button.
- `Dialog lightDismiss` closes the dialog on a click outside it, as Cancel does. Settings uses it.
  Do not use it on a dialog where a stray click loses typed input (Add link).
- The clipboard prompt is its own window, 420 × 146 px, 16 px from the bottom-right corner of the
  screen's work area (`clipboard.rs`). The card fills the window, and the system frame draws the
  border and the shadow. It has no window bar. A taller card needs a new window height.
- The primary button is the last button in a dialog footer. A secondary text (size, free space)
  goes on the left side of the footer.

## Themes

- Themes: system, light and dark. Each color and shadow token has a value in `:root` and in
  `:root[data-theme="dark"]`. A token with only one value is a bug.
- Do not write a color in a component. Use a token, also in dark-only cases.
- Text contrast is at least 4.5:1 in both themes. On a grey or tinted surface, use
  `--color-link-strong` for links.

## Interaction

- Focus is visible on every control: `--focus-ring` for buttons, `--focus-field-shadow` for fields.
- Every action works with the keyboard. Escape closes a dialog. Enter submits the link form.
- Motion is short (`--duration-fast`, `--ease-out`). Only a sheet uses `--duration-sheet`. Do not
  animate the layout of the list.
- A dialog animates out before it unmounts: it fades out (`--duration-fast`), and a sheet plays its
  enter animation backwards, so it leaves on the same path. A sheet enters with a short drop: it
  moves 24 px down from the bar and fades in (`--duration-sheet`, 220 ms). The dialog host in `App.tsx` keeps it
  mounted through `DialogExitContext` until the animation ends.
- Hover uses `--color-hover`, a pressed control `--color-pressed`.
- UI text is not selectable. Only URLs, file paths and error messages are (`.selectable`).

## Text

- Use short, plain sentences. Write one idea in one sentence. Say what the user can do.
- Use sentence case for titles, buttons and labels ("Add link", not "Add Link").
- Name the tools as "ffmpeg" and "yt-dlp", in lower case.
- Say "save in a compatible format", not "convert".
- Use "…" in a status that is still in progress ("Loading downloads…").
- Write sizes with the unit and a space ("1.4 GB"). Write an estimate with "≈".
