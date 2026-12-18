# Clipboard watch and smart prefetch

How Siphon reacts to a copied link: the prompt, its window, and the background resolve.

## Clipboard watch

`clipboard.rs` `link_in`: a copied link gives a prompt only when one of these is true:

- it is a video page on a known video site (`resolve::is_video_page`)
- it is a page on a site from `Settings.prefetchSites` (`resolve::is_listed_site_page`: the site or a subdomain, not the home page; only while `smartPrefetch` is on)
- its path ends with an extension in `FILE_EXTENSIONS`

Home pages, profiles, articles and links without an extension give no prompt. Detection makes no network request. Adding a known video site: `docs/resolve.md`.

## Prompt window

`clipboard.rs` `show_prompt`: the prompt is a second window (`clipboard-prompt`), not a part of the main window. It is always on top, has no frame and no taskbar button, and sits in the bottom-right corner of the primary monitor's work area. `main.tsx` renders `ClipboardPromptWindow` for this label.

- Siphon makes the window for each prompt and destroys it on close, because only a new window shows without focus (`focused(false)`; a later `show()` takes the focus).
- A copy while it is open goes to it as `clipboard-link`.
- Add (`add_clipboard_link`) brings the main window forward and sends it `clipboard-add`.
- The UI closes the window after 20 s (not while the mouse is on it).
- The main window's `Destroyed` event closes it, so it does not keep the app running.

## Smart prefetch

`Core::prefetch`: when the clipboard watcher sees a new link, it resolves it in the background, but only when `smartPrefetch` is on, yt-dlp is found, and `resolve::is_video_page` or `resolve::is_listed_site_page` accepts the link. Other links can work only once (password reset, login), so never prefetch them.

- The user adds sites to `prefetchSites` in Settings. The UI turns a link into its host without `www.`, and `Settings::validate` checks the names.
- One prefetch runs at a time. A new copy or Ignore (`cancel_prefetch`) stops it.
- `resolve_link` without a Referer and User-Agent takes the prefetch for the same URL, and resolves again if it failed.
