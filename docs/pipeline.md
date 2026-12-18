# Download pipeline

How `core.rs` and `engine/` add, schedule, run, resume and save a download. A download starts as a `Choice` from the resolve step (`docs/resolve.md`).

## Steps

1. **Add** (`core.rs` `add_download`): the `Choice` becomes a `StoredDownload` with three parts:
   - `view`: the `Download` that the UI shows
   - `spec`: the sources and their headers
   - `parts`: the resume state of each source
2. **Schedule**: `schedule()` starts `Queued` entries until `maxDownloads` jobs run. `start_now` ignores that limit.
3. **Execute** (`core.rs` `execute`): the path depends on the `JobSpec`:

   | `JobSpec` | Engine | Then |
   |---|---|---|
   | one HTTP source | `engine/http.rs` writes `<final>.part` | rename |
   | HLS, separate video + audio, a subtitle, or a compatible format | `engine/hls.rs` / `engine/http.rs` work in `<folder>/.siphon/<id>/` | ffmpeg (copy, or AAC for a compatible format) into `<stem>.siphon-tmp.<ext>`, then rename |
   | a compatible format that re-encodes the video (`convert.video`) | the same | ffmpeg copies the tracks into the original file (`Convert::original_ext`, MKV instead of MP4), the row becomes `Done`, then `make_copy` saves `<stem>.mp4` and deletes the original |

   The ffmpeg steps and the compatible format: `docs/tools.md`.
4. **Finish** (`finish`): the stop reason (`Pause`, `Cancel`, `Remove`) or the result sets the final status. Then the state is saved, the UI gets an event, and `schedule()` runs again.

## State

- **State lock**: `Core.state` is a `std::sync::Mutex`. Take it, change the state, and release it before any `.await`. Engines write progress through `PartSink` (`engine/mod.rs`). Each write takes the lock once.
- **View refresh**: never set byte counts or `detail` by hand. Change `parts`, set `dirty`, and let `StoredDownload::refresh_view` (`job.rs`) compute the view.
- **Events and saving**: the 500 ms ticker (`flush(true)`) emits the dirty entries, and saves `downloads.json` at most every 2 s. Status changes save at once (`after_change`). `SpeedMeter` gives the speed as the average of the last 5 s and changes speed and time left once per second. Data comes in bursts (HLS segments), so a shorter average makes the numbers jump.
- **App data** (`%APPDATA%\dev.siphon.app\`): `settings.json` and `downloads.json`. A file that does not parse is renamed to `*.json.broken`, and Siphon uses the defaults.
- **Startup**: `Downloading`, `Merging` and `Converting` entries come back as `Paused`.

## Running jobs

- **Resume (HTTP)**: the chunks are stored in `downloads.json`. Resume happens only when the server's total size and its ETag/Last-Modified still match. Otherwise the download starts again. A `DlError` with `restart: true` (HTTP 416, or the server stopped accepting ranges) clears the part state, so Retry starts from zero.
- **Resume (HLS)**: a segment counts as done when its file `seg_NNNNNN.bin` exists. Each segment is written to `.tmp` and then renamed, so a partial file never looks done.
- **Connection limit** (`engine::ConnLimit`): HTTP chunks and HLS segments take a slot before each request. A retryable failure with no own data while other requests got data means the server limits connections (DoodStream CDNs allow about 5 per IP). The request then gives its slot up for good (never the last one), waits for a free slot, and the attempt does not count. Without this, the extra chunks failed 6 times and stopped the job, and only a manual Retry continued it.
- **Stopping a job**: set `run.stop` first, then cancel the token. `finish()` reads the reason.
- **Update install** (`Core::stop_for_exit`): before Siphon installs an update, it sets `closing` and stops each running job with `StopReason::Exit`. `finish()` makes such a download `Queued`, so it starts again after the restart. A Done row whose MP4 copy ran gets an interrupted copy. While `closing` is set, `schedule()` and `start_now` start no job. Siphon waits up to 5 s for the jobs, then saves. A job that did not stop in time comes back as `Paused` (see Startup). When the install fails, `closing` is cleared and `schedule()` runs. A download that is removed while it runs stays in the list with `removed = true`, hidden from the UI, until its job ends and cleans up.
- **needsFfmpeg**: `begin()` sets it when `spec.needs_ffmpeg()` is true and ffmpeg is missing. `schedule()` sets it back to `Queued` when ffmpeg is found.
- **Missing files** (`Core::check_files`): a `Done` entry whose file is gone becomes `Missing`, and a `Missing` entry whose file is back becomes `Done` (`core::file_status`). The check runs at startup, on window focus (`lib.rs` `on_window_event`) and in `open_file` / `show_in_folder`, which then open nothing and return a clear message. It reads the disk without the state lock and skips running entries. "Download again" in the UI opens Add link with `sourceUrl` and removes the old row after the add.

## Tests

`test_server.rs` is a local HTTP/1.1 server with `Range` support. Options: ignore ranges, a fixed error status, a delay per chunk, and counters for parallel requests and sent bytes. Engine tests use it with `engine::testing::MemorySink`.

## Known gaps

There is no "retrying" state for segments and no speed for each connection.
