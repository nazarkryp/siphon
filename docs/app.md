# Siphon — video and file downloader

> "Siphon" is a working name. It can change.

## Description

Siphon is a small desktop app that downloads videos and files from the web.
You paste a link. Siphon finds the video or file behind the link and downloads it to your PC.

Siphon is a lighter alternative to JDownloader 2. It keeps only the parts that a person needs to
download videos and files:

- It finds the stream on a page.
- It downloads fast with parallel connections.
- It continues a download after a stop.
- It joins video streams into one file.

It does not have site accounts, captcha solving, router reconnect, or archive extraction.

### Platform and stack

- Desktop app for Windows and macOS. Linux can follow later.
- On Windows the app draws its own window bar. On macOS it uses the native window frame with the
  traffic lights in the app bar.
- Tauri 2 with a Rust backend. The Rust backend does all the download work.
- React with TypeScript for the window.
- ffmpeg is required. Siphon uses it to join HLS segments, to merge video with audio and to add
  subtitles. It copies the streams. It re-encodes only to save a video in a compatible format.
- Siphon can install and update ffmpeg and yt-dlp from their official builds. It checks the SHA-256
  of each build.
- yt-dlp is optional. Siphon uses it only to find the streams on sites that Siphon cannot read by
  itself, for example YouTube.

## How Siphon gets a download

When you add a link, Siphon tries these steps in this order. It stops at the first step that works.

1. **Direct file.** The server sends a file, for example `.mp4`, `.zip` or `.pdf`. Siphon reads the
   name and size from the HTTP headers.
2. **HLS playlist.** The link is an `.m3u8` playlist. Siphon reads the qualities from the master
   playlist.
3. **yt-dlp.** yt-dlp is installed and knows the site. yt-dlp returns the available formats.
4. **Page scan.** Siphon loads the HTML page and finds `<video>` and `<source>` tags and `.m3u8`
   and `.mp4` links. A DoodStream page has no video link in its HTML. Siphon asks the site's
   `/pass_md5/` address for the video link, as the site's own player does.
   A Lulustream page gives the original file through its download pages. Siphon opens them and
   sends the download form, as JDownloader does. If the site offers no download, Siphon takes the
   player's HLS stream.
   An XVideoSharing page (xvideosharing.com and sites with the same software) often hides the player
   setup in packed JavaScript. Siphon unpacks it and takes the best stream, or opens the site's embed
   page first.

If more than one stream or quality is found, you choose one. The best quality is selected by default.

## Features

### v1 (first version)

**Add links**

1. Paste one or more links (one link per line) and add them to the queue.
   When the list already has the link, Add link says so after Fetch: "You already downloaded
   this link" (with "Show in folder") or "This link is already in the list" (with its status).
   You can still download it again. A row whose file is missing gives no notice.
2. Clipboard watch (on/off). When you copy a link to a video page on a known video site, or to a
   file, Siphon asks you before it adds the link. It asks in a small window in the bottom-right
   corner of the screen, above other apps, also when Siphon is in the background. The window does
   not take the focus. "Add" opens Add link in Siphon. The window closes after 20 seconds, but not
   while the mouse is on it.
   Smart prefetch (on/off): Siphon finds the streams of a copied video-site link before you click
   Add. A list of more sites (for example `dood.to`) extends both: Siphon then also asks about and
   prefetches every link on these sites and their subdomains, except the home page. The list works
   only while Smart prefetch is on.
3. Set a Referer and a User-Agent for each link. Many HLS servers refuse a request without the
   Referer of the page.

**Find the stream**

4. Direct file: get the file name and size from the HTTP headers.
5. HLS: read the master `.m3u8` and show the qualities (resolution, bitrate, estimated size).
6. Page scan: find video links in the HTML of a page.
7. yt-dlp (optional): get the formats for sites that need it.
8. Choose a stream and a quality before the download starts. For each height, Siphon shows the best
   quality that plays everywhere (H.264/AAC in MP4) and the best other one.
9. Subtitles (yt-dlp): choose one subtitle track. ffmpeg adds it to the video.
10. Compatible format (on/off): a video that the default player cannot open (VP9, AV1, Opus, WebM,
    MKV) is saved as H.264/AAC in MP4. Siphon re-encodes only the track that needs it.
    When the video track needs a re-encode, Siphon first saves the original file (WebM, or MKV
    when the original is in MP4) and marks the download Done, so it opens at once. Then it saves
    the MP4 copy in the same row ("Saving as MP4 · 34 %", time left) and deletes the original when
    the copy is ready. "Skip MP4, keep WebM" (row link and menu) keeps the original, and "Save in
    a compatible format" starts the copy later. A failed copy, or a copy that stopped when Siphon
    closed, shows its message in the row with "Try again" and "Keep the original only".
11. English titles (on/off): for YouTube videos, use the uploader's English title in the file name.

**Download engine**

12. Chunked download: split a file into N parts and download them in parallel with HTTP `Range`
   requests. Write into a `.part` file. Rename the file when it is complete.
13. Resume: continue a download after a pause and after an app restart.
14. HLS download:
    - Download the segments in parallel.
    - Decrypt AES-128 segments.
    - Use ffmpeg to join the segments into one MP4 file.
15. Separate video and audio: when yt-dlp returns two streams, download both. Then ffmpeg merges
    them into one file.
    When the video has several audio tracks (YouTube auto-translated dubs), use only the original
    track. A file whose own audio is in another language gets the original audio instead.
16. Retry with a wait time that increases after each failure, for each part and each segment.
    When the server accepts fewer connections than "connections per file", the parts that cannot connect wait for a free connection. They do not fail the download.

**Queue**

17. A limit for the number of downloads at the same time. Other downloads wait in the queue.
18. Pause, resume, cancel, retry and remove a download.
19. The queue stays after an app restart.

**Window**

20. Download list. Each row shows:
    - name, source site and size
    - type: file, HLS or yt-dlp
    - status: queued, downloading, paused, merging, converting, done, file missing, failed or
      needs ffmpeg
    - progress, speed and time left
    - a detailed progress view: one bar for each parallel connection, or the HLS segments, or
      the video and audio streams
    - the error message and a fix hint, when a download fails
    - "File missing" when the file of a finished download was moved or deleted, with "Download
      again" (opens Add link with the saved link and removes the old row) and "Remove from list".
      Siphon checks the files at startup, when the window gets focus, and before it opens a file or
      a folder. A file that comes back makes the row "Done" again.
21. Filter the list by status: all, active, queued, paused, done (also file missing), failed.
    Select many downloads and pause, resume, retry, cancel or remove them together.
22. Total download speed.
23. Open the file, show the file in its folder, and copy the link. Change the Referer and
    User-Agent of a download in its options. When the file or the folder is gone, Siphon opens
    nothing and says so.
24. Settings:
    - download folder
    - downloads at the same time
    - connections per file
    - ffmpeg path and status
    - yt-dlp path and status
    - clipboard watch on/off, smart prefetch on/off, more sites to prefetch
    - English titles on/off
    - save videos in a compatible format on/off
    - install and update ffmpeg and yt-dlp
    - Siphon version, "Check for updates" and "check for updates at start" on/off (see feature 25)
    - theme: system, light or dark
25. App updates. Siphon gets new versions from its App Center update server
    (`app.nkryp.dev`). At start (setting on by default) and on "Check for updates" in Settings,
    Siphon asks the server for a newer release. When one exists, a banner above the list shows the
    version with "What’s new" (Settings, with the release notes) and "Install and restart".
    Siphon installs an update only after this click. It downloads the update, checks its signature,
    stops the running downloads, installs the update and restarts. The stopped downloads wait in
    the queue and continue after the restart. A failed check at start shows only in Settings.
    Releases for macOS (Apple Silicon) and Windows (x64): see `docs/release.md`.

### Later

- Speed limit
- Cookies from a `cookies.txt` file or from a browser, for pages that need a login
- Browser extension ("send to Siphon")
- Beta channel for app updates
- App updates for Intel Macs and Linux

### Not in scope

- Streams with DRM protection (Widevine and similar). Siphon does not try to remove DRM.
- Captcha solving, premium file-host accounts, router reconnect
- Archive extraction, download scheduler, remote control

## Screens

These screens are necessary for v1. The designer decides the layout and the visual style.

1. **Queue (main window)**
   - link field and "Fetch" button
   - filter by status
   - download list (see feature 20)
   - total speed
   - status line: ffmpeg status, yt-dlp status, download folder
2. **Add link**
   - the source link
   - the result of each step: direct file, HLS, yt-dlp, page scan
   - a notice when the list already has the link (see feature 1)
   - the list of streams and qualities to choose from
   - file name, folder, Referer and User-Agent. A file name without an extension gets the
     extension of the suggested name.
   - subtitle track and "save in a compatible format"
   - estimated size, "Cancel" and "Download"
3. **Settings** (see features 24 and 25)
4. **Clipboard prompt.** A small window in the bottom-right corner of the screen that shows the
   copied link, with "Add" and "Ignore".

### States to design

- Empty queue (first start)
- A download in each status: queued, downloading, paused, merging, converting, done, file
  missing, failed, needs ffmpeg
- ffmpeg not found. Downloads that need ffmpeg cannot start.
- yt-dlp not found. Siphon works, but sites that need yt-dlp fail.
- A newer Siphon version: the banner, the download progress, a failed install
- No stream found on a page
- Many streams found on a page

## Design rules

- Do not use the Windows 11 style: no Mica, no acrylic, no Fluent controls, no system title bar.
  On Windows the app draws its own window bar.
- The app window is a desktop window. The smallest window size is about 900 × 600 px.
- Text and controls must be easy to read. Text contrast is at least 4.5:1.
- Do not show a status with color only. Also use text or an icon.
