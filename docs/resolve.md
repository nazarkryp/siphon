# Resolve: from a link to streams

How `src-tauri/src/resolve/` turns a link into streams and qualities.

## Resolve chain

`resolve/mod.rs` runs four steps in this order. The first step that finds streams wins, and the later steps are marked `skipped`.

1. `direct.rs`: a `Range: bytes=0-0` probe classifies the response as file, playlist or page.
2. `hls.rs`: reads a master or media playlist and gives one quality per variant.
3. `ytdlp.rs`: runs `yt-dlp -J` and pairs video-only formats with audio.
4. `page.rs`: scans the HTML for media links. Three site families go to their own resolver first (see [Site resolvers](#site-resolvers)).

The result holds a `Choice` (a `JobSpec`) for each stream and quality. `Core` caches it by `resolveId` for 1 hour. The download pipeline (`docs/pipeline.md`) starts from the `Choice`.

## Site resolvers

- **DoodStream** (`dood.rs`), detected from its HTML, not from a domain list: `/d/` page → iframe `/e/` page → `GET /pass_md5/…` (Referer, `X-Requested-With`, the page's Set-Cookie) → `<answer>?token=<t>&expiry=<ms>`. The CDN source keeps `Referer: <site origin>/`. A captcha page fails with a clear message.
- **Lulustream** (`lulustream.rs`), detected from a known domain, or the "© LuluStream" footer or title, plus a 12-character file id in the path. As in JDownloader, it asks for the original file first: `/d/<id>` → best of `/d/<id>_x|o|h|n|l` → the form `op=download_orig` → the "Direct Download Link". When the site offers no download, it takes the player source (`file:"…m3u8"`, also inside packed `eval(function(p,a,c,k,e,d)…)` JavaScript) from the page or from `/e/<id>` and gives it to `hls.rs`. The sources keep `Referer: <site origin>/`. A removed, processing or captcha page fails with a clear message.
- **XVideoSharing** (XFileSharing Pro video, `xvideosharing.rs`), detected from a known domain or from links to its own 12-character file id (`/e/<id>`, `/embed-<id>.html`, `<id>_h`, `download_video('<id>'`, `file_code=<id>`). It unpacks `eval(function(p,a,c,k,e,d)…)` scripts and takes the highest `sources:` entry (else `file:"…"`). A file page (`/<id>`) or `/d/<id>` page without a player opens its linked embed page (Referer, Set-Cookie). An `.m3u8` goes through `hls::resolve`. The sources keep `Referer: <page URL>`. Only GET requests: the official "download original" form (POST, sometimes with a captcha) is not used.

A new site in `resolve::VIDEO_SITES` needs its video page paths in `is_video_page`, or the clipboard watch never matches it (`docs/clipboard.md`).

## yt-dlp sources

- Siphon uses only `http`, `https`, `m3u8` and `m3u8_native` formats and skips DASH fragments. yt-dlp URLs expire after some hours, so an old queued job can fail with HTTP 403.
- Each height gets at most two rows: the best that `resolve::plays_everywhere` accepts (H.264/AAC in MP4, which QuickTime opens) and the best other one (VP9, AV1, Opus, WebM, MKV). The Add link dialog selects the first (best) row; rows that are not `playsEverywhere` show a "Not for QuickTime" note.
- Audio uses only the formats with the highest yt-dlp `language_preference` (YouTube: 10 original, 5 default, -1 other dubs, -10 audio description). Without this, the highest bitrate won and an auto-translated dub was picked. A video file with audio in another language is treated as video-only and paired with the original audio (`-map 0:v:0`).
- `resolve::compatible_convert` marks the qualities that need a compatible format: `docs/tools.md`.

## Subtitles (yt-dlp only)

`ytdlp.rs` `subtitle_tracks` offers the uploaded tracks and the speech-to-text tracks in the video's own language. It skips machine translations (`tlang=` in the URL), HLS caption playlists, and the duplicate `en` of `en-orig` (same URL). It takes SRT before VTT, because YouTube's speech-to-text VTT repeats each line. Only video choices in MP4, WebM or MKV get the tracks. `add_download` puts the chosen track in `JobSpec.subtitle`. `execute` downloads it in one GET in the merge step (no progress row). MP4 needs three-letter language codes (`ffmpeg` drops `en`), so `iso639_2` converts them. One track per file.

## HLS

- Always parse playlists with `engine/hls.rs` `parse_media_playlist`. It fixes an m3u8-rs 6.0.1 bug that drops `#EXT-X-KEY:METHOD=NONE`.
- Out of scope: live HLS and DRM (SAMPLE-AES, key formats other than identity, yt-dlp `has_drm`) fail with a clear message. Keep it that way.
