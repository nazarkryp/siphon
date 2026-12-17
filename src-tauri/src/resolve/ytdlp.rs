//! Step 3: ask yt-dlp for the formats of a site that Siphon cannot read by itself.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use super::{Choice, compatible_convert, name_from, plays_everywhere};
use crate::job::{JobSpec, MediaSource, SourceKind, SubtitleSource};
use crate::model::{DownloadKind, Quality, Stream, SubtitleTrack};
use crate::tools;

const TIMEOUT: Duration = Duration::from_secs(120);
const MAX_QUALITIES: usize = 12;

pub enum Outcome {
    Found {
        stream: Stream,
        choices: Vec<Choice>,
        summary: String,
    },
    NotFound(String),
    Failed(String),
}

#[derive(Deserialize)]
struct Info {
    #[serde(rename = "_type")]
    kind: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
    extractor_key: Option<String>,
    webpage_url: Option<String>,
    url: Option<String>,
    ext: Option<String>,
    protocol: Option<String>,
    http_headers: Option<HashMap<String, String>>,
    formats: Option<Vec<Format>>,
    subtitles: Option<HashMap<String, Vec<SubtitleFormat>>>,
    automatic_captions: Option<HashMap<String, Vec<SubtitleFormat>>>,
}

#[derive(Deserialize)]
struct SubtitleFormat {
    url: Option<String>,
    ext: Option<String>,
    name: Option<String>,
    protocol: Option<String>,
    http_headers: Option<HashMap<String, String>>,
}

impl SubtitleFormat {
    /// A plain file in `ext` format. YouTube also lists HLS caption playlists and machine
    /// translations (`tlang=`); Siphon does not offer those.
    fn usable(&self, ext: &str) -> bool {
        let plain = matches!(self.protocol.as_deref(), None | Some("http" | "https"));
        let translated = self
            .url
            .as_deref()
            .and_then(|u| url::Url::parse(u).ok())
            .is_none_or(|u| u.query_pairs().any(|(k, _)| k == "tlang"));
        self.ext.as_deref() == Some(ext) && plain && !translated
    }
}

#[derive(Deserialize, Clone, Debug)]
struct Format {
    format_id: Option<String>,
    url: Option<String>,
    ext: Option<String>,
    vcodec: Option<String>,
    acodec: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    tbr: Option<f64>,
    abr: Option<f64>,
    filesize: Option<u64>,
    filesize_approx: Option<f64>,
    protocol: Option<String>,
    http_headers: Option<HashMap<String, String>>,
    has_drm: Option<serde_json::Value>,
    language_preference: Option<i32>,
}

impl Format {
    /// yt-dlp's rank of the audio language. YouTube: 10 = original track, 5 = default,
    /// -1 = other (for example an auto-translated dub), -10 = audio description.
    /// A site without language tracks gives no value; yt-dlp then uses -1.
    fn language_rank(&self) -> i32 {
        self.language_preference.unwrap_or(-1)
    }

    fn usable(&self) -> bool {
        let protocol_ok = matches!(
            self.protocol.as_deref(),
            None | Some("http" | "https" | "m3u8" | "m3u8_native")
        );
        let drm = matches!(self.has_drm, Some(serde_json::Value::Bool(true)));
        protocol_ok
            && !drm
            && self.url.is_some()
            && self.ext.as_deref() != Some("mhtml")
            && (self.has_video() || self.has_audio())
    }

    /// An absent codec means yt-dlp does not know. Treat it as present.
    fn has_video(&self) -> bool {
        self.vcodec.as_deref() != Some("none")
    }

    fn has_audio(&self) -> bool {
        self.acodec.as_deref() != Some("none")
    }

    fn size(&self) -> (Option<u64>, bool) {
        match (self.filesize, self.filesize_approx) {
            (Some(s), _) => (Some(s), false),
            (None, Some(a)) => (Some(a as u64), true),
            _ => (None, false),
        }
    }

    fn ext(&self) -> &str {
        self.ext.as_deref().unwrap_or("mp4")
    }

    fn source(
        &self,
        label: String,
        fallback_headers: &Option<HashMap<String, String>>,
    ) -> MediaSource {
        let kind = match self.protocol.as_deref() {
            Some(p) if p.starts_with("m3u8") => SourceKind::Hls,
            _ => SourceKind::Http,
        };
        let headers = self
            .http_headers
            .as_ref()
            .or(fallback_headers.as_ref())
            .map(sorted_pairs)
            .unwrap_or_default();
        MediaSource {
            kind,
            url: self.url.clone().unwrap_or_default(),
            headers,
            label,
            size_hint: self.size().0,
        }
    }
}

fn sorted_pairs(map: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut v: Vec<_> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    v.sort();
    v
}

fn short_codec(c: Option<&str>) -> Option<&str> {
    c.filter(|c| *c != "none")
        .map(|c| c.split('.').next().unwrap_or(c))
}

pub async fn resolve(
    yt_dlp: &Path,
    url: &str,
    referer: Option<&str>,
    user_agent: Option<&str>,
    english_titles: bool,
) -> Outcome {
    let mut cmd = tools::command(yt_dlp);
    cmd.args([
        "-J",
        "--no-playlist",
        "--no-warnings",
        "--no-progress",
        "--no-color",
    ]);
    if let Some(r) = referer.filter(|s| !s.trim().is_empty()) {
        cmd.args(["--referer", r.trim()]);
    }
    if let Some(ua) = user_agent.filter(|s| !s.trim().is_empty()) {
        cmd.args(["--user-agent", ua.trim()]);
    }
    if english_titles {
        // Only the uploader's own translation. Without one, yt-dlp keeps the original title.
        cmd.args(["--extractor-args", "youtube:lang=en"]);
    }
    cmd.args(["--", url]);
    let output = match tokio::time::timeout(TIMEOUT, cmd.output()).await {
        Err(_) => return Outcome::Failed("yt-dlp did not answer in 2 minutes.".into()),
        Ok(Err(e)) => return Outcome::Failed(format!("Siphon could not start yt-dlp: {e}.")),
        Ok(Ok(o)) => o,
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("Unsupported URL") {
            return Outcome::NotFound("yt-dlp does not support this site.".into());
        }
        let line = stderr
            .lines()
            .rev()
            .find(|l| l.contains("ERROR"))
            .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or("yt-dlp failed without a message.");
        let line = line.trim().trim_start_matches("ERROR:").trim();
        return Outcome::Failed(line.chars().take(240).collect());
    }
    match serde_json::from_slice::<Info>(&output.stdout) {
        Ok(info) => from_info(info, url),
        Err(e) => Outcome::Failed(format!("Siphon could not read the yt-dlp answer: {e}.")),
    }
}

struct Candidate {
    video: Format,
    audio: Option<Format>,
    height: u32,
    tbr: f64,
    container: &'static str,
    plays_everywhere: bool,
}

fn from_info(info: Info, input_url: &str) -> Outcome {
    if info.kind.as_deref() == Some("playlist") {
        return Outcome::NotFound("The link is a playlist. Add a link to one video.".into());
    }
    let mut formats: Vec<Format> = info.formats.clone().unwrap_or_default();
    if formats.is_empty()
        && let Some(u) = &info.url
    {
        formats.push(Format {
            format_id: Some("0".into()),
            url: Some(u.clone()),
            ext: info.ext.clone(),
            vcodec: None,
            acodec: None,
            width: None,
            height: None,
            fps: None,
            tbr: None,
            abr: None,
            filesize: None,
            filesize_approx: None,
            protocol: info.protocol.clone(),
            http_headers: info.http_headers.clone(),
            has_drm: None,
            language_preference: None,
        });
    }
    let usable: Vec<Format> = formats.into_iter().filter(Format::usable).collect();
    if usable.is_empty() {
        return Outcome::NotFound("yt-dlp found no format that Siphon can download.".into());
    }

    // A video with several audio tracks (YouTube auto-translated dubs) lists each track as its
    // own format. Use only the best-ranked language: the original track.
    let best_language = usable
        .iter()
        .filter(|f| f.has_audio())
        .map(Format::language_rank)
        .max()
        .unwrap_or(-1);
    let other_language = |f: &Format| f.has_audio() && f.language_rank() < best_language;
    let audio_only: Vec<&Format> = usable
        .iter()
        .filter(|f| !f.has_video() && f.has_audio() && !other_language(f))
        .collect();
    let best_audio_for = |video_ext: &str| -> Option<Format> {
        let rate = |f: &&Format| f.abr.or(f.tbr).unwrap_or(0.0);
        let preferred = if video_ext == "webm" { "webm" } else { "m4a" };
        audio_only
            .iter()
            .filter(|f| f.ext() == preferred)
            .max_by(|a, b| rate(a).total_cmp(&rate(b)))
            .or_else(|| audio_only.iter().max_by(|a, b| rate(a).total_cmp(&rate(b))))
            .map(|f| (*f).clone())
    };

    let mut candidates: Vec<Candidate> = Vec::new();
    for f in usable.iter().filter(|f| f.has_video()) {
        // A video with audio in another language takes the original audio as a separate
        // stream. ffmpeg then keeps only the video track of this file (`0:v:0`).
        let video_only = f.acodec.as_deref() == Some("none") || other_language(f);
        let audio = if video_only {
            match best_audio_for(f.ext()) {
                Some(a) => Some(a),
                None => continue,
            }
        } else {
            None
        };
        let tbr =
            f.tbr.unwrap_or(0.0) + audio.as_ref().and_then(|a| a.tbr.or(a.abr)).unwrap_or(0.0);
        let container = container_for(f.ext(), audio.as_ref().map(Format::ext));
        let acodec = audio
            .as_ref()
            .map_or(f.acodec.as_deref(), |a| a.acodec.as_deref());
        let plays_everywhere = plays_everywhere(
            container,
            [f.vcodec.as_deref(), acodec].into_iter().flatten(),
        );
        candidates.push(Candidate {
            video: f.clone(),
            audio,
            height: f.height.unwrap_or(0),
            tbr,
            container,
            plays_everywhere,
        });
    }
    candidates.sort_by(|a, b| b.height.cmp(&a.height).then(b.tbr.total_cmp(&a.tbr)));
    // Each height gets at most two rows: the best file that plays everywhere (H.264 + AAC
    // in MP4) and the best other one (VP9 or AV1, often a higher bitrate or resolution).
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|c| seen.insert((c.height, c.plays_everywhere)));
    candidates.truncate(MAX_QUALITIES);

    let title = info.title.clone().unwrap_or_else(|| "video".into());
    let subtitles = subtitle_tracks(&info);
    let subtitle_choices: Vec<(String, SubtitleSource)> = subtitles
        .iter()
        .map(|(t, s)| (t.id.clone(), s.clone()))
        .collect();
    let mut qualities = Vec::new();
    let mut choices = Vec::new();
    for (i, c) in candidates.iter().enumerate() {
        let container = c.container;
        let label = video_label(&c.video);
        let (vs, va) = c.video.size();
        let (asz, aa) = c
            .audio
            .as_ref()
            .map(Format::size)
            .unwrap_or((Some(0), false));
        let size = vs.zip(asz).map(|(a, b)| a + b);
        let acodec = c
            .audio
            .as_ref()
            .map_or(c.video.acodec.as_deref(), |a| a.acodec.as_deref());
        let (convert, unsupported_format) = compatible_convert(
            container,
            c.video.vcodec.as_deref(),
            acodec,
            c.video.tbr.map(|t| (t * 1000.0) as u64),
            c.video.height,
        )
        .unzip();
        let codecs = [short_codec(c.video.vcodec.as_deref()), short_codec(acodec)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" + ");
        qualities.push(Quality {
            id: format!("q{}", i + 1),
            label: label.clone(),
            resolution: c
                .video
                .width
                .zip(c.video.height)
                .map(|(w, h)| format!("{w}×{h}")),
            codecs: (!codecs.is_empty()).then_some(codecs),
            bitrate: (c.tbr > 0.0).then_some((c.tbr * 1000.0) as u64),
            size_bytes: size,
            size_is_estimate: va || aa,
            separate_audio: c.audio.is_some(),
            note: Some(container.to_uppercase()),
            plays_everywhere: c.plays_everywhere,
            unsupported_format,
        });
        let audio = c
            .audio
            .as_ref()
            .map(|a| a.source(format!("Audio · {}", a.ext()), &info.http_headers));
        choices.push(Choice {
            kind: DownloadKind::Ytdlp,
            spec: JobSpec {
                primary: c
                    .video
                    .source(format!("Video · {label}"), &info.http_headers),
                audio,
                subtitle: None,
                duration: info.duration,
                encrypted: false,
                convert: None,
            },
            quality_label: Some(label),
            output_ext: Some(container.into()),
            file_ext: None,
            subtitles: if matches!(container, "mp4" | "webm" | "mkv") {
                subtitle_choices.clone()
            } else {
                Vec::new()
            },
            convert,
        });
    }

    // Audio only: the best AAC file (it opens in QuickTime and Music) and the best other one
    // (usually Opus in WebM), higher bitrate first.
    let rate = |f: &Format| f.abr.or(f.tbr).unwrap_or(0.0);
    let audio_plays = |a: &Format| plays_everywhere(a.ext(), a.acodec.as_deref());
    let mut audio_rows: Vec<&Format> = [true, false]
        .into_iter()
        .filter_map(|want| {
            audio_only
                .iter()
                .copied()
                .filter(|a| audio_plays(a) == want)
                .max_by(|a, b| rate(a).total_cmp(&rate(b)))
        })
        .collect();
    audio_rows.sort_by(|a, b| rate(b).total_cmp(&rate(a)));
    for a in audio_rows {
        let (size, approx) = a.size();
        // Audio-only downloads are not remuxed, so the file keeps the source container.
        let ext = a.ext().to_string();
        qualities.push(Quality {
            id: format!("q{}", qualities.len() + 1),
            label: "Audio only".into(),
            resolution: None,
            codecs: short_codec(a.acodec.as_deref()).map(str::to_string),
            bitrate: a.abr.or(a.tbr).map(|r| (r * 1000.0) as u64),
            size_bytes: size,
            size_is_estimate: approx,
            separate_audio: false,
            note: Some(ext.to_uppercase()),
            plays_everywhere: audio_plays(a),
            unsupported_format: None,
        });
        choices.push(Choice {
            kind: DownloadKind::Ytdlp,
            spec: JobSpec {
                primary: a.source(format!("Audio · {}", a.ext()), &info.http_headers),
                audio: None,
                subtitle: None,
                duration: info.duration,
                encrypted: false,
                convert: None,
            },
            quality_label: Some("Audio only".into()),
            output_ext: Some(ext),
            file_ext: None,
            subtitles: Vec::new(),
            convert: None,
        });
    }
    if qualities.is_empty() {
        return Outcome::NotFound("yt-dlp found no format that Siphon can download.".into());
    }

    let first_ext = choices[0]
        .output_ext
        .clone()
        .unwrap_or_else(|| "mp4".into());
    let site = info
        .extractor_key
        .clone()
        .unwrap_or_else(|| "yt-dlp".into());
    let summary = format!("{site}: {} formats.", qualities.len());
    let stream = Stream {
        id: String::new(),
        kind: DownloadKind::Ytdlp,
        title,
        url: info.webpage_url.clone().unwrap_or_else(|| input_url.into()),
        duration_seconds: info.duration,
        encrypted: false,
        qualities,
        suggested_file_name: name_from(info.title.as_deref(), input_url, &first_ext),
        subtitles: subtitles.into_iter().map(|(t, _)| t).collect(),
    };
    Outcome::Found {
        stream,
        choices,
        summary,
    }
}

/// Text subtitles for the video: the uploaded tracks, then the speech-to-text tracks in the
/// video's own language. Each track uses SRT when the site has it. YouTube's VTT
/// speech-to-text files repeat every line for the rolling display; its SRT files do not.
fn subtitle_tracks(info: &Info) -> Vec<(SubtitleTrack, SubtitleSource)> {
    let mut out: Vec<(SubtitleTrack, SubtitleSource)> = Vec::new();
    let mut seen_urls = HashSet::new();
    for (auto, map) in [(false, &info.subtitles), (true, &info.automatic_captions)] {
        let mut langs: Vec<_> = map.iter().flatten().collect();
        // YouTube lists the original speech-to-text track twice: as `en-orig` with a name,
        // and as `en` without one. Take `-orig` first, so the URL check drops the copy.
        langs.sort_by_key(|(code, _)| (!code.ends_with("-orig"), code.as_str()));
        let mut group = Vec::new();
        for (code, formats) in langs {
            let Some(file) = ["srt", "vtt"]
                .into_iter()
                .find_map(|ext| formats.iter().find(|f| f.usable(ext)))
            else {
                continue;
            };
            let (Some(url), Some(ext)) = (&file.url, &file.ext) else {
                continue;
            };
            if !seen_urls.insert(url.clone()) {
                continue;
            }
            let language = code.strip_suffix("-orig").unwrap_or(code);
            let name = formats
                .iter()
                .find_map(|f| f.name.as_deref())
                .map(|n| n.trim_end_matches(" (Original)").to_string())
                .unwrap_or_else(|| language.to_string());
            let label = if auto { format!("{name} (auto)") } else { name };
            let headers = file
                .http_headers
                .as_ref()
                .or(info.http_headers.as_ref())
                .map(sorted_pairs)
                .unwrap_or_default();
            group.push((
                SubtitleTrack {
                    id: String::new(),
                    language: language.to_string(),
                    label: label.clone(),
                    auto,
                },
                SubtitleSource {
                    url: url.clone(),
                    headers,
                    ext: ext.clone(),
                    language: iso639_2(language),
                    label,
                },
            ));
        }
        group.sort_by(|a, b| a.0.label.cmp(&b.0.label));
        out.extend(group);
    }
    for (i, (track, _)) in out.iter_mut().enumerate() {
        track.id = format!("t{}", i + 1);
    }
    out
}

/// The three-letter code that MP4 needs, from a site code such as `en` or `pt-BR`.
/// None for a language that is not in the table.
fn iso639_2(code: &str) -> Option<String> {
    const TABLE: &[(&str, &str)] = &[
        ("ar", "ara"),
        ("be", "bel"),
        ("bg", "bul"),
        ("bn", "ben"),
        ("ca", "cat"),
        ("cs", "ces"),
        ("cy", "cym"),
        ("da", "dan"),
        ("de", "deu"),
        ("el", "ell"),
        ("en", "eng"),
        ("es", "spa"),
        ("et", "est"),
        ("eu", "eus"),
        ("fa", "fas"),
        ("fi", "fin"),
        ("fr", "fra"),
        ("ga", "gle"),
        ("gl", "glg"),
        ("he", "heb"),
        ("hi", "hin"),
        ("hr", "hrv"),
        ("hu", "hun"),
        ("hy", "hye"),
        ("id", "ind"),
        ("is", "isl"),
        ("it", "ita"),
        ("ja", "jpn"),
        ("ka", "kat"),
        ("kk", "kaz"),
        ("ko", "kor"),
        ("lt", "lit"),
        ("lv", "lav"),
        ("ms", "msa"),
        ("nb", "nob"),
        ("nl", "nld"),
        ("no", "nor"),
        ("pl", "pol"),
        ("pt", "por"),
        ("ro", "ron"),
        ("ru", "rus"),
        ("sk", "slk"),
        ("sl", "slv"),
        ("sr", "srp"),
        ("sv", "swe"),
        ("ta", "tam"),
        ("te", "tel"),
        ("th", "tha"),
        ("tr", "tur"),
        ("uk", "ukr"),
        ("ur", "urd"),
        ("vi", "vie"),
        ("zh", "zho"),
    ];
    let base = code.split(['-', '_']).next()?.to_ascii_lowercase();
    if base.len() == 3 && base.bytes().all(|b| b.is_ascii_lowercase()) {
        return Some(base);
    }
    TABLE
        .iter()
        .find(|(two, _)| *two == base)
        .map(|(_, three)| three.to_string())
}

fn video_label(f: &Format) -> String {
    match (f.height, f.fps) {
        (Some(h), Some(fps)) if fps > 31.0 => format!("{h}p{}", fps.round() as u32),
        (Some(h), _) => format!("{h}p"),
        _ => f.format_id.clone().unwrap_or_else(|| "Best".into()),
    }
}

/// mp4 video with m4a audio stays MP4. webm with webm stays WebM. Anything else goes into MKV.
fn container_for(video_ext: &str, audio_ext: Option<&str>) -> &'static str {
    match (video_ext, audio_ext) {
        ("mp4", None | Some("m4a" | "mp4")) => "mp4",
        ("webm", None | Some("webm")) => "webm",
        (_, None) if video_ext == "mkv" => "mkv",
        ("flv", None) => "flv",
        (_, None) => "mp4",
        _ => "mkv",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "title": "Demo: part 1", "duration": 120.0, "extractor_key": "Example", "webpage_url": "https://site.test/watch/1",
      "http_headers": {"User-Agent": "UA-X"},
      "formats": [
        {"format_id": "sb0", "ext": "mhtml", "url": "https://s/sb", "vcodec": "none", "acodec": "none", "protocol": "mhtml"},
        {"format_id": "140", "ext": "m4a", "url": "https://s/a140", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 129.5, "filesize": 1000, "protocol": "https"},
        {"format_id": "251", "ext": "webm", "url": "https://s/a251", "vcodec": "none", "acodec": "opus", "abr": 140.0, "filesize": 900, "protocol": "https"},
        {"format_id": "18", "ext": "mp4", "url": "https://s/v18", "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "width": 640, "height": 360, "tbr": 500.0, "filesize_approx": 7500000.0, "protocol": "https"},
        {"format_id": "137", "ext": "mp4", "url": "https://s/v137", "vcodec": "avc1.640028", "acodec": "none", "width": 1920, "height": 1080, "tbr": 4000.0, "filesize": 60000000, "protocol": "https"},
        {"format_id": "399", "ext": "mp4", "url": "https://s/v399", "vcodec": "av01.0.08M.08", "acodec": "none", "width": 1920, "height": 1080, "tbr": 4500.0, "protocol": "https"},
        {"format_id": "248", "ext": "webm", "url": "https://s/v248", "vcodec": "vp9", "acodec": "none", "width": 1920, "height": 1080, "tbr": 3000.0, "protocol": "https"},
        {"format_id": "dash", "ext": "mp4", "url": "https://s/d", "vcodec": "avc1", "acodec": "none", "height": 2160, "protocol": "http_dash_segments"},
        {"format_id": "hls-720", "ext": "mp4", "url": "https://s/720.m3u8", "vcodec": "avc1", "acodec": "mp4a", "height": 720, "tbr": 2000.0, "protocol": "m3u8_native"}
      ]
    }"#;

    #[test]
    fn maps_formats_to_qualities() {
        let info: Info = serde_json::from_str(SAMPLE).unwrap();
        let Outcome::Found {
            stream,
            choices,
            summary,
        } = from_info(info, "https://site.test/watch/1")
        else {
            panic!("expected formats");
        };
        assert_eq!(summary, "Example: 6 formats.");
        let labels: Vec<_> = stream.qualities.iter().map(|q| q.label.as_str()).collect();
        assert_eq!(
            labels,
            ["1080p", "1080p", "720p", "360p", "Audio only", "Audio only"]
        );
        let plays: Vec<_> = stream
            .qualities
            .iter()
            .map(|q| q.plays_everywhere)
            .collect();
        assert_eq!(plays, [false, true, true, true, false, true]);
        // AV1 has the higher bitrate at 1080p, but it does not hide the H.264 row:
        // QuickTime on most Macs cannot play AV1.
        assert!(choices[0].spec.primary.url.ends_with("v399"));
        assert_eq!(choices[0].output_ext.as_deref(), Some("mp4"));
        // 1080p H.264 pairs with m4a audio and stays MP4.
        assert!(stream.qualities[1].separate_audio);
        assert_eq!(stream.qualities[1].size_bytes, Some(60_001_000));
        assert_eq!(choices[1].output_ext.as_deref(), Some("mp4"));
        assert!(choices[1].spec.primary.url.ends_with("v137"));
        assert!(
            choices[1]
                .spec
                .audio
                .as_ref()
                .unwrap()
                .url
                .ends_with("a140")
        );
        assert_eq!(
            choices[0].spec.primary.headers,
            vec![("User-Agent".to_string(), "UA-X".to_string())]
        );
        // AV1 has no size from yt-dlp.
        assert_eq!(stream.qualities[0].size_bytes, None);
        // HLS formats use the HLS engine.
        assert_eq!(choices[2].spec.primary.kind, SourceKind::Hls);
        assert!(stream.qualities[3].size_is_estimate);
        // Audio only: Opus (140 kbps) first, then AAC, which QuickTime opens.
        assert_eq!(choices[4].output_ext.as_deref(), Some("webm"));
        assert_eq!(choices[5].output_ext.as_deref(), Some("m4a"));
        assert_eq!(stream.suggested_file_name, "Demo_ part 1.mp4");
    }

    #[test]
    fn uses_the_original_audio_track() {
        // YouTube with an auto-translated dub: the dubbed tracks have the higher bitrate.
        let info: Info = serde_json::from_str(r#"{
          "title": "Dub", "formats": [
            {"format_id": "140-0", "ext": "m4a", "url": "https://s/a140-de", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 135.0, "language_preference": -1, "protocol": "https"},
            {"format_id": "140-1", "ext": "m4a", "url": "https://s/a140-en", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 129.0, "language_preference": 10, "protocol": "https"},
            {"format_id": "140-2", "ext": "m4a", "url": "https://s/a140-ad", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 140.0, "language_preference": -10, "protocol": "https"},
            {"format_id": "251-0", "ext": "webm", "url": "https://s/a251-de", "vcodec": "none", "acodec": "opus", "abr": 150.0, "language_preference": -1, "protocol": "https"},
            {"format_id": "251-1", "ext": "webm", "url": "https://s/a251-en", "vcodec": "none", "acodec": "opus", "abr": 140.0, "language_preference": 10, "protocol": "https"},
            {"format_id": "137", "ext": "mp4", "url": "https://s/v137", "vcodec": "avc1.640028", "acodec": "none", "height": 1080, "tbr": 4000.0, "protocol": "https"},
            {"format_id": "18", "ext": "mp4", "url": "https://s/v18", "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "height": 360, "tbr": 500.0, "language_preference": 5, "protocol": "https"}
          ]
        }"#).unwrap();
        let Outcome::Found { choices, .. } = from_info(info, "https://y.test/watch?v=1") else {
            panic!("expected formats");
        };
        let audio = |c: &Choice| c.spec.audio.as_ref().map(|a| a.url.clone());
        // 1080p pairs with the original m4a track.
        assert_eq!(audio(&choices[0]).as_deref(), Some("https://s/a140-en"));
        // 360p has a muxed audio track in another language, so it takes the original audio too.
        assert!(choices[1].spec.primary.url.ends_with("v18"));
        assert_eq!(audio(&choices[1]).as_deref(), Some("https://s/a140-en"));
        // Audio only: the original Opus and AAC tracks.
        let audio_only: Vec<_> = choices[2..]
            .iter()
            .map(|c| c.spec.primary.url.as_str())
            .collect();
        assert_eq!(audio_only, ["https://s/a251-en", "https://s/a140-en"]);
    }

    #[test]
    fn playlists_and_drm_are_not_offered() {
        let info: Info = serde_json::from_str(r#"{"_type": "playlist", "title": "x"}"#).unwrap();
        assert!(matches!(
            from_info(info, "https://a.test"),
            Outcome::NotFound(_)
        ));
        let info: Info = serde_json::from_str(
            r#"{"title": "x", "formats": [{"format_id": "1", "ext": "mp4", "url": "https://s/1", "has_drm": true, "height": 720}]}"#,
        )
        .unwrap();
        assert!(matches!(
            from_info(info, "https://a.test"),
            Outcome::NotFound(_)
        ));
    }

    #[test]
    fn offers_uploaded_and_original_speech_subtitles() {
        let info: Info = serde_json::from_str(r#"{
          "title": "x", "http_headers": {"User-Agent": "UA-X"},
          "formats": [
            {"format_id": "18", "ext": "mp4", "url": "https://s/v18", "vcodec": "avc1", "acodec": "mp4a.40.2", "height": 360, "protocol": "https"},
            {"format_id": "140", "ext": "m4a", "url": "https://s/a140", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "https"}
          ],
          "subtitles": {
            "live_chat": [{"ext": "json", "url": "https://s/chat", "protocol": "youtube_live_chat"}],
            "de-DE": [{"ext": "vtt", "url": "https://s/t?lang=de-DE&fmt=vtt", "name": "German (Germany)"}],
            "en": [
              {"ext": "json3", "url": "https://s/t?lang=en&fmt=json3", "name": "English"},
              {"ext": "vtt", "url": "https://s/t?lang=en&fmt=vtt", "name": "English"},
              {"ext": "srt", "url": "https://s/t?lang=en&fmt=srt", "name": "English"}
            ]
          },
          "automatic_captions": {
            "en": [
              {"ext": "vtt", "url": "https://m/hls_timedtext_playlist", "protocol": "m3u8_native"},
              {"ext": "srt", "url": "https://s/t?caps=asr&lang=en&fmt=srt"}
            ],
            "en-orig": [{"ext": "srt", "url": "https://s/t?caps=asr&lang=en&fmt=srt", "name": "English (Original)"}],
            "fr": [{"ext": "srt", "url": "https://s/t?caps=asr&lang=en&tlang=fr&fmt=srt", "name": "French"}],
            "ja": [{"ext": "vtt", "url": "https://m/ja_playlist", "protocol": "m3u8_native"}]
          }
        }"#)
        .unwrap();
        let Outcome::Found {
            stream, choices, ..
        } = from_info(info, "https://site.test/watch/1")
        else {
            panic!("expected formats");
        };
        let tracks: Vec<_> = stream
            .subtitles
            .iter()
            .map(|t| (t.id.as_str(), t.language.as_str(), t.label.as_str(), t.auto))
            .collect();
        assert_eq!(
            tracks,
            [
                ("t1", "en", "English", false),
                ("t2", "de-DE", "German (Germany)", false),
                ("t3", "en", "English (auto)", true),
            ]
        );
        // The video takes subtitles; SRT wins over VTT, and the language tag has three letters.
        let video = &choices[0].subtitles;
        assert_eq!(video.len(), 3);
        assert_eq!(video[0].1.ext, "srt");
        assert_eq!(video[0].1.language.as_deref(), Some("eng"));
        assert_eq!(video[1].1.ext, "vtt");
        assert_eq!(video[1].1.language.as_deref(), Some("deu"));
        assert_eq!(
            video[2].1.headers,
            vec![("User-Agent".to_string(), "UA-X".to_string())]
        );
        // Audio only cannot take subtitles.
        assert!(choices.last().unwrap().subtitles.is_empty());
    }

    #[test]
    fn language_codes_for_mp4() {
        assert_eq!(iso639_2("pt-BR").as_deref(), Some("por"));
        assert_eq!(iso639_2("es-419").as_deref(), Some("spa"));
        assert_eq!(iso639_2("fil").as_deref(), Some("fil"));
        assert_eq!(iso639_2("xx"), None);
    }

    #[test]
    fn chooses_containers() {
        assert_eq!(container_for("mp4", Some("m4a")), "mp4");
        assert_eq!(container_for("webm", Some("webm")), "webm");
        assert_eq!(container_for("mp4", Some("webm")), "mkv");
        assert_eq!(container_for("mp4", None), "mp4");
    }
}
