//! Shapes shared with the frontend (src/api/types.ts). Keep both files in sync.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadKind {
    File,
    Hls,
    Ytdlp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Merging,
    /// ffmpeg changes the video to a compatible format (H.264 + AAC in MP4).
    Converting,
    Done,
    /// The download finished, but its file is not in the folder anymore (moved or deleted).
    Missing,
    Failed,
    NeedsFfmpeg,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ByteProgress {
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ProgressDetail {
    None,
    Chunks {
        chunks: Vec<ByteProgress>,
    },
    Segments {
        total: u32,
        done: u32,
        in_flight: u32,
        /// One character per segment: '0' waiting, '1' in flight, '2' done.
        states: String,
        encrypted: bool,
    },
    Streams {
        video: ByteProgress,
        audio: ByteProgress,
        video_label: String,
        audio_label: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadError {
    pub message: String,
    pub hint: Option<String>,
}

/// Where the MP4 copy of a finished download is. The row is `Done` with the original file
/// while Siphon saves the copy (see `Core::execute`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CopyState {
    /// Waits for a free download slot.
    Queued,
    Running,
    Failed,
    /// Siphon closed while the copy ran.
    Interrupted,
    /// The user kept the original file.
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibleCopy {
    pub state: CopyState,
    /// 0..1 while it runs.
    pub progress: Option<f64>,
    pub eta_seconds: Option<u64>,
    pub error: Option<DownloadError>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub source_url: String,
    pub host: String,
    pub file_name: String,
    pub folder: String,
    pub kind: DownloadKind,
    pub quality_label: Option<String>,
    pub status: DownloadStatus,
    pub total_bytes: Option<u64>,
    pub total_is_estimate: bool,
    pub done_bytes: u64,
    pub speed: u64,
    pub eta_seconds: Option<u64>,
    pub merge_progress: Option<f64>,
    pub detail: ProgressDetail,
    pub error: Option<DownloadError>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: u64,
    pub finished_at: Option<u64>,
    /// Set on a `Done` row whose MP4 copy runs, waits, failed or was skipped.
    #[serde(default)]
    pub compatible_copy: Option<CompatibleCopy>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResolveStepId {
    Direct,
    Hls,
    Ytdlp,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResolveStepState {
    Found,
    NotFound,
    Skipped,
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveStep {
    pub id: ResolveStepId,
    pub state: ResolveStepState,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quality {
    pub id: String,
    pub label: String,
    pub resolution: Option<String>,
    pub codecs: Option<String>,
    pub bitrate: Option<u64>,
    pub size_bytes: Option<u64>,
    pub size_is_estimate: bool,
    pub separate_audio: bool,
    pub note: Option<String>,
    /// The saved file opens in the default players everywhere (QuickTime, Films & TV).
    pub plays_everywhere: bool,
    /// What the default player cannot open: "VP9", "AV1 and Opus", "WebM". Set only on video
    /// qualities that Siphon can save in a compatible format.
    pub unsupported_format: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    pub id: String,
    pub kind: DownloadKind,
    pub title: String,
    pub url: String,
    pub duration_seconds: Option<f64>,
    pub encrypted: bool,
    pub qualities: Vec<Quality>,
    pub suggested_file_name: String,
    /// Text subtitles that ffmpeg can add to the video. Empty when the site has none.
    pub subtitles: Vec<SubtitleTrack>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    pub id: String,
    /// The site's language code, for example `en` or `pt-BR`.
    pub language: String,
    pub label: String,
    /// Made by speech recognition, not by a person.
    pub auto: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveResult {
    pub resolve_id: String,
    pub url: String,
    pub steps: Vec<ResolveStep>,
    pub streams: Vec<Stream>,
    pub free_space_bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddRequest {
    pub resolve_id: String,
    pub stream_id: String,
    pub quality_id: String,
    pub file_name: String,
    pub folder: String,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    /// A `SubtitleTrack` id of the stream. ffmpeg adds the track to the video.
    #[serde(default)]
    pub subtitle_id: Option<String>,
    /// Save in a compatible format. Used only when the quality has an `unsupported_format`.
    #[serde(default)]
    pub compatible_format: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedLink {
    pub url: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddLinksResult {
    pub added: Vec<Download>,
    pub failed: Vec<FailedLink>,
}

/// The color theme of the window. `System` follows the theme of the operating system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub download_folder: String,
    pub max_downloads: u32,
    pub connections_per_file: u32,
    pub ffmpeg_path: Option<String>,
    pub yt_dlp_path: Option<String>,
    pub clipboard_watch: bool,
    /// Resolve a copied video-site link before the user clicks Add.
    #[serde(default = "default_true")]
    pub smart_prefetch: bool,
    /// More sites for Smart prefetch and the clipboard prompt, as host names
    /// (`example.com` also covers its subdomains). The UI removes the scheme, path and `www.`.
    #[serde(default)]
    pub prefetch_sites: Vec<String>,
    /// Ask yt-dlp for the uploader's English title, when the video has one.
    #[serde(default)]
    pub english_titles: bool,
    /// Default of the "Save in a compatible format" checkbox in Add link.
    #[serde(default = "default_true")]
    pub compatible_format: bool,
    #[serde(default)]
    pub theme: Theme,
    /// Look for a newer Siphon release when the app starts.
    #[serde(default = "default_true")]
    pub check_app_updates: bool,
}

fn default_true() -> bool {
    true
}

impl Settings {
    pub const MAX_DOWNLOADS: std::ops::RangeInclusive<u32> = 1..=10;
    pub const CONNECTIONS: std::ops::RangeInclusive<u32> = 1..=16;
    pub const MAX_PREFETCH_SITES: usize = 100;

    pub fn validate(&self) -> Result<(), String> {
        if self.download_folder.trim().is_empty() {
            return Err("Choose a download folder.".into());
        }
        if !Self::MAX_DOWNLOADS.contains(&self.max_downloads) {
            return Err("Downloads at the same time must be from 1 to 10.".into());
        }
        if !Self::CONNECTIONS.contains(&self.connections_per_file) {
            return Err("Connections per file must be from 1 to 16.".into());
        }
        if self.prefetch_sites.len() > Self::MAX_PREFETCH_SITES {
            return Err("The prefetch list can hold up to 100 sites.".into());
        }
        for (i, site) in self.prefetch_sites.iter().enumerate() {
            if !is_site_name(site) {
                return Err(format!(
                    "\"{site}\" is not a site name. Enter a name like example.com."
                ));
            }
            if self.prefetch_sites[..i].contains(site) {
                return Err(format!("{site} is in the prefetch list twice."));
            }
        }
        Ok(())
    }
}

/// True for a lowercase host name with at least two labels, for example `example.com`.
fn is_site_name(s: &str) -> bool {
    let labels: Vec<&str> = s.split('.').collect();
    s.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| {
            (1..=63).contains(&l.len())
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    /// A development (nightly or git) build, not a release.
    pub dev_build: bool,
    /// Siphon has an official build of this tool for this system, so it can install and update it.
    pub installable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    pub ffmpeg: ToolStatus,
    pub yt_dlp: ToolStatus,
}

/// The newest release of a tool, or why Siphon could not read it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUpdate {
    pub latest: Option<String>,
    pub error: Option<String>,
}

impl From<Result<String, String>> for ToolUpdate {
    fn from(r: Result<String, String>) -> Self {
        match r {
            Ok(latest) => Self {
                latest: Some(latest),
                error: None,
            },
            Err(error) => Self {
                latest: None,
                error: Some(error),
            },
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUpdates {
    pub ffmpeg: ToolUpdate,
    pub yt_dlp: ToolUpdate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub downloads: Vec<Download>,
    pub settings: Settings,
    /// None until the first tool detection ends.
    pub tools: Option<ToolsStatus>,
    /// The version of the running app, for example `0.1.0`.
    pub app_version: String,
}

/// A newer Siphon release on the update server.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdate {
    pub version: String,
    /// Release notes in Markdown. None when the release has none.
    pub notes: Option<String>,
}

/// Download progress of a Siphon update, in bytes.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgress {
    pub downloaded: u64,
    /// None when the server sends no size.
    pub total: Option<u64>,
}

/// What the corner window for a copied link shows.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPrompt {
    /// None after the window was closed.
    pub url: Option<String>,
    pub theme: Theme,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_prefetch_sites() {
        let mut settings = crate::store::default_settings("/tmp".into());
        settings.prefetch_sites = vec!["dood.to".into(), "cdn-1.lulu.st".into()];
        assert!(settings.validate().is_ok());
        for bad in [
            "dood",
            "Dood.to",
            "https://dood.to",
            "dood.to/",
            "-a.to",
            "a..to",
            "",
        ] {
            settings.prefetch_sites = vec![bad.into()];
            assert!(settings.validate().is_err(), "{bad}");
        }
        settings.prefetch_sites = vec!["dood.to".into(), "dood.to".into()];
        assert!(settings.validate().is_err());
        settings.prefetch_sites = (0..=Settings::MAX_PREFETCH_SITES)
            .map(|i| format!("s{i}.test"))
            .collect();
        assert!(settings.validate().is_err());
    }
}
