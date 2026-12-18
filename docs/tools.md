# Tools: ffmpeg and yt-dlp

How Siphon installs ffmpeg and yt-dlp, runs ffmpeg, saves a compatible format, and checks the output.

## Installer

`tools_install.rs` downloads the official builds (yt-dlp from GitHub; ffmpeg from gyan.dev on 64-bit Windows and from martin-riedl.de on macOS and Linux, x86_64 and arm64) and checks the SHA-256 from the release's hash file. martin-riedl.de answers a GET on `/redirect/latest/...` with a redirect to the newest build (a HEAD gives 404). Siphon reads the target without following it, then downloads the build and `<build>.sha256` from it. The old program is replaced only after the check passes. Tools go to `<app data>/tools/`. `ToolStatus.installable` is false on a system with no source: the UI then shows no Install or Update button, and the update check is skipped.

Known gap: no Browse button for the tool paths. The Tools button in Settings ("Check for updates" or "Detect again") checks only saved paths.

## ffmpeg

It remuxes (`-c:v copy -c:a copy`). A text subtitle track is converted to the container's format (`mov_text` for MP4, `webvtt` for WebM, `srt` for MKV). Build arguments with `core::ffmpeg_args` (output part: `tools::output_args`) and run it with `tools::run_ffmpeg`. The temporary output keeps the real extension, because ffmpeg picks the container from it.

## Compatible format

The only re-encode. UI texts say "save in a compatible format", not "convert".

- A video quality that the default player cannot open (VP9, AV1, Opus, WebM, MKV) gets `Quality.unsupportedFormat` and a `Choice.convert` from `resolve::compatible_convert` (yt-dlp and HLS). An unknown codec counts as compatible.
- When `AddRequest.compatibleFormat` is true (Add link checkbox; default from `Settings.compatibleFormat`, on), `add_download` copies it to `JobSpec.convert` and the output becomes `.mp4`.
- `execute` re-encodes only the incompatible track. Audio or container only: one step with the `Converting` status. Video: the original file first, then the MP4 copy on the `Done` row (`Download.compatibleCopy`: queued, running, failed, interrupted, skipped).
- The copy runs in a download slot, `schedule()` starts a queued one, `skip_compatible_copy` / `make_compatible_copy` stop or queue it, `pause` and `cancel` refuse a `Done` row, and startup turns a running copy into `interrupted`.
- Video goes to H.264 at `core::h264_bitrate` (twice the source, with a minimum per height, max 20 Mbps). The source bitrate is the downloaded file's size ÷ duration (`core::file_bitrate`), because yt-dlp `tbr` and HLS `BANDWIDTH` can be the peak; the declared value is only a fallback. Audio goes to AAC 192k.
- `tools::h264_encoder` picks the first encoder that passes a test encode (macOS `h264_videotoolbox`, Windows `h264_nvenc`/`h264_qsv`/`h264_amf`, then `libx264`) and caches it per ffmpeg file.
- HDR is not tone-mapped.

## Output check

After each ffmpeg step, `tools::check_output` decodes the first 10 s of the video. More than 20 error lines fail the job. This exists because an ffmpeg development build (`N-124294`, May 2026) wrote MP4 files with a broken H.264 track: the sound played, the video did not, and the file had the full size. Settings warns about development builds (`ToolStatus.devBuild`).
