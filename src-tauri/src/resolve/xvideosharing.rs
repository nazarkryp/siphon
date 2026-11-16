//! XVideoSharing pages (the video edition of the XFileSharing Pro site software). The player
//! config is often inside packed JavaScript (`eval(function(p,a,c,k,e,d)…`), so the generic
//! link scan does not see the video address. The page scan calls this before it looks for
//! media links. Other video hosts that run the same software have the same page layout.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use reqwest::Client;
use reqwest::header::{COOKIE, HeaderMap, HeaderName, HeaderValue, REFERER};

use super::page::{self, Page};
use super::{Choice, direct, hls};
use crate::model::Stream;
use crate::net::DlError;
use crate::util;

/// The domains of JDownloader's `XvideosharingCom` plugin.
const DOMAINS: [&str; 4] = [
    "xvideosharing.com",
    "vidspeed.org",
    "vidspeeds.com",
    "vidspeed.net",
];

/// Comments and hidden blocks can hold false links. The site's own cleanup rules.
static CLEANUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<!--.*?-->|visibility:hidden>.*?<").unwrap());
static PACKED_START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"p\}\(\s*(['"])"#).unwrap());
static PACKED_ARGS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*'((?:[^'\\]|\\.)*)'\s*\.split\(\s*'\|'\s*\)"#)
        .unwrap()
});
static PACKED_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9A-Za-z_]+").unwrap());
static SOURCES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)"?sources"?\s*:\s*(\[[^\]]+\])"#).unwrap());
static SOURCE_OBJECT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([^{}]*)\}").unwrap());
static SOURCE_FILE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"["']?\b(?:file|src)["']?\s*:\s*["']([^"']+)["']"#).unwrap());
static SOURCE_LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"["']?\b(?:label|res)["']?\s*:\s*["']?([^"',}]*)"#).unwrap());
static SOURCE_STRING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"["'](https?://[^"']+)["']"#).unwrap());
static LABEL_HEIGHT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+)p?$").unwrap());
/// Fallbacks when the page has no `sources` list, in the order of the site software.
static STREAM_URLS: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    [
        Regex::new(r#"(https?://[^/]+[^"]+[a-z0-9]{60}/v\.mp4)"#).unwrap(),
        Regex::new(r#""(https?://[^/]+/[a-z0-9]{60}/[^"]+)""#).unwrap(),
        Regex::new(r#"file\s*:\s*"(https?[^"]+\.(?:mp4|flv|m3u8)[^"]*)""#).unwrap(),
        Regex::new(r#"href\s*=\s*"(https?://[^"]+)"[^>]*>\s*Direct Download Link"#).unwrap(),
    ]
});
/// A media link anywhere in unpacked JavaScript.
static UNPACKED_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["'](https?://[^<>"']*?\.(?:avi|flv|mkv|mp4|m3u8))["']"#).unwrap()
});
static PATH_EMBED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/(?:e/|embed-)([a-z0-9]{12})(?:\.html)?$").unwrap());
static PATH_DOWNLOAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/d/([a-z0-9]{12})$").unwrap());
static PATH_NORMAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/(?:file/)?([a-z0-9]{12})(?:/[^/]+(?:\.html)?)?$").unwrap());
static OFFLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)No such file|>\s*(?:[*-]\s*)?(?:",
        r"File Not Found\s*<|File Deleted\s*<|The file was (?:removed|deleted) by",
        r"|File has been removed due to copyright issues\s*<|The file expired",
        r"|Sorry, we can't find the page you're looking for",
        r"|File could not be found due to expiration or removal by the file owner",
        r"|The file of the above link no longer exists|video you are looking for is not found",
        r"|The file you were looking for doesn't exist|File is not? longer available as it)",
        r"|>[^<>]*Reason for deletion",
    ))
    .unwrap()
});
static REFERRER_BLOCKED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)>\s*This video cannot be watched under this domain").unwrap()
});
static CAPTCHA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)data-sitekey=|/captchas/[a-z0-9]+\.jpe?g|;background:#ccc;text-align"#)
        .unwrap()
});
static WATCH_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^watch(?:ing)?\s+").unwrap());
static VIDEO_EXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\.(?:mp4|mkv|avi|flv|webm)$").unwrap());

#[derive(Debug, PartialEq)]
enum Kind {
    Stream(String),
    /// The page has no player, but it links its own embed page.
    Embed(String),
    ReferrerBlocked,
    Captcha,
    Offline,
    NoLink,
}

/// The page types of the site software. An embed page holds the player. A file page
/// (`/<id>`, `/file/<id>`) links `/embed-<id>.html`. A video download page (`/d/<id>`) links
/// `/e/<id>`.
#[derive(Debug, PartialEq)]
enum PageType {
    Embed,
    File,
    VideoDownload,
}

/// None when the page is not an XVideoSharing page.
pub(super) async fn resolve(
    client: &Client,
    page: &Page,
    headers: &HeaderMap,
) -> Option<Result<(Stream, Vec<Choice>), DlError>> {
    let kind = classify(&page.html, &page.url, false)?;
    Some(match kind {
        Kind::Stream(media) => from_stream(client, page, &page.html, &media, headers).await,
        Kind::Embed(embed) => from_embed(client, page, &embed, headers).await,
        other => Err(error(other)),
    })
}

/// `known` is true for a page that an XVideoSharing page linked.
fn classify(html: &str, page_url: &str, known: bool) -> Option<Kind> {
    let url = url::Url::parse(page_url).ok()?;
    let html = CLEANUP.replace_all(html, "");
    let unpacked = unpack_all(&html);
    let page_id = page_id(url.path());
    let known = known || url.host_str().is_some_and(is_known_domain);
    let marked = page_id
        .as_ref()
        .is_some_and(|(id, _)| has_marker(&html, &unpacked, id));
    if !known && !marked {
        return None;
    }
    if REFERRER_BLOCKED.is_match(&html) {
        return Some(Kind::ReferrerBlocked);
    }
    if OFFLINE.is_match(&html) {
        return Some(Kind::Offline);
    }
    if let Some(media) =
        find_stream(&html, &unpacked).and_then(|m| url.join(&m.replace("&amp;", "&")).ok())
    {
        return Some(Kind::Stream(media.to_string()));
    }
    if CAPTCHA.is_match(&html) {
        return Some(Kind::Captcha);
    }
    let embed = match page_id {
        Some((id, PageType::File)) => Some(format!("/embed-{id}.html")),
        Some((id, PageType::VideoDownload)) => Some(format!("/e/{id}")),
        Some((_, PageType::Embed)) | None => None,
    };
    Some(match embed.filter(|e| html.contains(e.as_str())) {
        Some(e) => Kind::Embed(e),
        None => Kind::NoLink,
    })
}

/// The 12-character file id and the page type from the address path.
fn page_id(path: &str) -> Option<(String, PageType)> {
    let found = |re: &Regex, kind| re.captures(path).map(|c| (c[1].to_string(), kind));
    found(&PATH_EMBED, PageType::Embed)
        .or_else(|| found(&PATH_DOWNLOAD, PageType::VideoDownload))
        .or_else(|| found(&PATH_NORMAL, PageType::File))
}

fn is_known_domain(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    DOMAINS
        .iter()
        .any(|d| host == *d || host.strip_suffix(d).is_some_and(|rest| rest.ends_with('.')))
}

/// True when the page links its own embed page, video downloads or view counter for this id.
fn has_marker(html: &str, unpacked: &[String], id: &str) -> bool {
    let markers = [
        format!("/e/{id}"),
        format!("/embed-{id}.html"),
        format!("download_video('{id}'"),
        format!("file_code={id}"),
    ];
    let quality_link = Regex::new(&format!("{id}_[lnhox]")).ok();
    std::iter::once(html)
        .chain(unpacked.iter().map(String::as_str))
        .any(|text| {
            markers.iter().any(|m| text.contains(m.as_str()))
                || quality_link.as_ref().is_some_and(|re| re.is_match(text))
        })
}

/// The video address. Packed scripts come first, then the page itself.
fn find_stream(html: &str, unpacked: &[String]) -> Option<String> {
    unpacked
        .iter()
        .find_map(|js| {
            player_source(js).or_else(|| UNPACKED_URL.captures(js).map(|c| c[1].to_string()))
        })
        .or_else(|| player_source(html))
}

/// The best entry of the player's `sources` list, or a single stream link.
fn player_source(text: &str) -> Option<String> {
    if let Some(list) = SOURCES.captures(text) {
        let list = list[1].replace("\\/", "/");
        if let Some(best) = best_source(&list) {
            return Some(best);
        }
    }
    STREAM_URLS
        .iter()
        .filter_map(|re| re.captures(text).map(|c| c[1].to_string()))
        .find(|u| !u.to_ascii_lowercase().contains("/images/"))
}

/// The highest quality in a `sources` list. A DASH manifest is skipped.
fn best_source(list: &str) -> Option<String> {
    let mut sources: Vec<(String, u32)> = SOURCE_OBJECT
        .captures_iter(list)
        .filter_map(|o| {
            let file = SOURCE_FILE.captures(&o[1])?[1].to_string();
            let height = SOURCE_LABEL
                .captures(&o[1])
                .and_then(|l| LABEL_HEIGHT.captures(l[1].trim())?[1].parse().ok())
                .unwrap_or(0);
            Some((file, height))
        })
        .collect();
    if sources.is_empty() {
        sources = SOURCE_STRING
            .captures_iter(list)
            .map(|c| (c[1].to_string(), 0))
            .collect();
    }
    sources.retain(|(file, _)| !file.contains(".mpd"));
    // The first entry wins when two have the same height.
    let best = sources.iter().map(|(_, h)| *h).max()?;
    sources
        .into_iter()
        .find(|(_, h)| *h == best)
        .map(|(f, _)| f)
}

/// The code of each packed script (`eval(function(p,a,c,k,e,d){…}('…',a,c,'…'.split('|'),…))`).
fn unpack_all(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for start in PACKED_START.captures_iter(html) {
        let quote = start[1].chars().next().unwrap_or('\'');
        let rest = &html[start.get(0).map_or(0, |m| m.end())..];
        let Some((payload, after)) = js_string(rest, quote) else {
            continue;
        };
        let Some(args) = PACKED_ARGS.captures(after) else {
            continue;
        };
        let (Ok(radix), Ok(count)) = (args[1].parse::<u32>(), args[2].parse::<usize>()) else {
            continue;
        };
        let words: Vec<&str> = args[3].split('|').collect();
        if let Some(code) = unpack(&payload, radix, count, &words) {
            out.push(code);
        }
    }
    out
}

/// Reads a JavaScript string literal up to the closing quote. Gives the text and the rest.
fn js_string(s: &str, quote: char) -> Option<(String, &str)> {
    let mut text = String::new();
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            text.push(chars.next()?.1);
        } else if c == quote {
            return Some((text, &s[i + c.len_utf8()..]));
        } else {
            text.push(c);
        }
    }
    None
}

/// Replaces each encoded word with its entry in the word list, as the packer's own
/// `p.replace(/\b\w+\b/g, …)` does. An empty entry keeps the word.
fn unpack(payload: &str, radix: u32, count: usize, words: &[&str]) -> Option<String> {
    if !(2..=62).contains(&radix) {
        return None;
    }
    let dict: HashMap<String, &str> = (0..count.min(words.len()))
        .filter(|i| !words[*i].is_empty())
        .map(|i| (encode(i, radix), words[i]))
        .collect();
    Some(
        PACKED_WORD
            .replace_all(payload, |c: &regex::Captures| {
                dict.get(&c[0])
                    .map_or_else(|| c[0].to_string(), |w| (*w).to_string())
            })
            .into_owned(),
    )
}

/// The packer's number encoding: digits 0-9, a-z, then A-Z for radix 62.
fn encode(n: usize, radix: u32) -> String {
    let radix = radix as usize;
    let digit = n % radix;
    let c = if digit > 35 {
        char::from(digit as u8 + 29)
    } else {
        char::from_digit(digit as u32, 36).unwrap_or('0')
    };
    let head = if n < radix {
        String::new()
    } else {
        encode(n / radix, radix as u32)
    };
    format!("{head}{c}")
}

async fn from_embed(
    client: &Client,
    page: &Page,
    embed: &str,
    headers: &HeaderMap,
) -> Result<(Stream, Vec<Choice>), DlError> {
    let url = url::Url::parse(&page.url)
        .and_then(|b| b.join(embed))
        .map_err(|_| no_link())?;
    let mut h = headers.clone();
    insert(&mut h, REFERER, &page.url);
    if let Some(cookie) = &page.cookie {
        insert(&mut h, COOKIE, cookie);
    }
    let embed_page = page::fetch_page(client, url.as_str(), &h).await?;
    match classify(&embed_page.html, &embed_page.url, true) {
        Some(Kind::Stream(media)) => {
            from_stream(client, page, &embed_page.html, &media, headers).await
        }
        Some(Kind::Embed(_)) | None => Err(no_link()),
        Some(other) => Err(error(other)),
    }
}

/// The CDN gets the address of the page the user gave as Referer.
async fn from_stream(
    client: &Client,
    page: &Page,
    player_html: &str,
    media: &str,
    headers: &HeaderMap,
) -> Result<(Stream, Vec<Choice>), DlError> {
    let referer = vec![("Referer".to_string(), page.url.clone())];
    let mut media_headers = headers.clone();
    insert(&mut media_headers, REFERER, &page.url);
    let host = url::Url::parse(&page.url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    let title = page::page_title(&page.html)
        .or_else(|| page::page_title(player_html))
        .map(|t| clean_title(&t, &host))
        .filter(|t| !t.is_empty());

    let playlist = if util::path_ends_with(media, ".m3u8") {
        media.to_string()
    } else {
        match direct::check(client, media, &media_headers).await {
            direct::Outcome::File {
                mut stream,
                mut choice,
                ..
            } => {
                choice.spec.primary.headers = referer;
                stream.suggested_file_name = super::name_from(title.as_deref(), media, "mp4");
                if let Some(t) = title {
                    stream.title = t;
                }
                return Ok((stream, vec![choice]));
            }
            direct::Outcome::Playlist(u) => u,
            direct::Outcome::Failed(m) => return Err(DlError::fatal(m, None)),
            direct::Outcome::Page => return Err(no_link()),
        }
    };
    let (mut stream, mut choices, _) =
        hls::resolve(client, &playlist, &media_headers, title.as_deref()).await?;
    for choice in &mut choices {
        choice.spec.primary.headers = referer.clone();
        if let Some(audio) = &mut choice.spec.audio {
            audio.headers = referer.clone();
        }
    }
    if let Some(t) = title {
        stream.title = t;
    }
    Ok((stream, choices))
}

/// "Watch My clip.mp4 - XVideoSharing" becomes "My clip".
fn clean_title(title: &str, host: &str) -> String {
    let host = host.trim_start_matches("www.").to_ascii_lowercase();
    let site = host.split('.').next().unwrap_or_default().to_string();
    let mut t = WATCH_PREFIX.replace(title.trim(), "").into_owned();
    for sep in [" - ", " | ", " – "] {
        if let Some(i) = t.rfind(sep) {
            let tail = t[i + sep.len()..].trim().to_ascii_lowercase();
            if !site.is_empty() && (tail == host || tail == site || tail.starts_with(&site)) {
                t.truncate(i);
            }
        }
    }
    VIDEO_EXT.replace(t.trim(), "").trim().to_string()
}

fn insert(headers: &mut HeaderMap, name: HeaderName, value: &str) {
    if let Ok(v) = HeaderValue::from_str(value) {
        headers.insert(name, v);
    }
}

fn error(kind: Kind) -> DlError {
    match kind {
        Kind::ReferrerBlocked => DlError::fatal(
            "The site plays this video only on the page that shows it.",
            Some("Enter the address of that page as Referer and try again."),
        ),
        Kind::Captcha => DlError::fatal(
            "The video site asks for a captcha. Siphon cannot solve captchas.",
            None,
        ),
        Kind::Offline => DlError::fatal("The video was removed or does not exist.", None),
        Kind::Stream(_) | Kind::Embed(_) | Kind::NoLink => no_link(),
    }
}

fn no_link() -> DlError {
    DlError::fatal(
        "The video site did not give a video link.",
        Some("The site may have changed. Try again later."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{TestServer, TestServerOptions};

    const PACKED: &str = r#"<script type='text/javascript'>eval(function(p,a,c,k,e,d){while(c--)if(k[c])p=p.replace(new RegExp('\\b'+c.toString(a)+'\\b','g'),k[c]);return p}('0("1").2({3:[{4:"5://6.7/8/9.a",b:"c"}],d:\'e\'});',15,15,'jwplayer|vplayer|setup|sources|file|https|cdn|test|hls|master|m3u8|label|720p|width|'.split('|'),0,{}))
</script>"#;

    #[test]
    fn encodes_like_the_packer() {
        assert_eq!(encode(0, 36), "0");
        assert_eq!(encode(10, 36), "a");
        assert_eq!(encode(100, 36), "2s");
        assert_eq!(encode(35, 62), "z");
        assert_eq!(encode(36, 62), "A");
        assert_eq!(encode(61, 62), "Z");
        assert_eq!(encode(62, 62), "10");
    }

    #[test]
    fn unpacks_packed_script() {
        assert_eq!(
            unpack_all(PACKED),
            vec![
                r#"jwplayer("vplayer").setup({sources:[{file:"https://cdn.test/hls/master.m3u8",label:"720p"}],width:'e'});"#
                    .to_string()
            ]
        );
        assert!(unpack_all("<script>var a = 1;</script>").is_empty());
    }

    #[test]
    fn picks_best_source() {
        let list = r#"[{file:"https://c.test/v/low.mp4",label:"360p"},
            {"file":"https://c.test/v/high.mp4","label":"1080p"},
            {src:'https://c.test/v/x.mpd',res:2160}]"#;
        assert_eq!(
            best_source(list).as_deref(),
            Some("https://c.test/v/high.mp4")
        );
        let plain = r#"["https://c.test/a.m3u8","https://c.test/b.m3u8"]"#;
        assert_eq!(best_source(plain).as_deref(), Some("https://c.test/a.m3u8"));
        assert_eq!(best_source(r#"[{file:"https://c.test/x.mpd"}]"#), None);
    }

    #[test]
    fn finds_stream_without_sources_list() {
        let html = r#"<script>player.load({image:"https://c.test/images/p.mp4",
            file:"https://c.test/files/clip.mp4?t=1"});</script>"#;
        assert_eq!(
            player_source(html).as_deref(),
            Some("https://c.test/files/clip.mp4?t=1")
        );
        assert_eq!(player_source("<p>No player</p>"), None);
    }

    #[test]
    fn classifies_pages() {
        let embed = format!("{PACKED}<script>$.get('/dl?op=view&file_code=abcdefghijkl')</script>");
        assert_eq!(
            classify(&embed, "https://other.test/e/abcdefghijkl", false),
            Some(Kind::Stream("https://cdn.test/hls/master.m3u8".into()))
        );
        let file = r#"<iframe src="https://other.test/embed-abcdefghijkl.html"></iframe>"#;
        assert_eq!(
            classify(file, "https://other.test/abcdefghijkl/clip.mp4.html", false),
            Some(Kind::Embed("/embed-abcdefghijkl.html".into()))
        );
        let download = r#"<a href="/e/abcdefghijkl">Watch</a>"#;
        assert_eq!(
            classify(download, "https://other.test/d/abcdefghijkl", false),
            Some(Kind::Embed("/e/abcdefghijkl".into()))
        );
        assert_eq!(
            classify(download, "https://other.test/abcdefghijkl", false),
            Some(Kind::NoLink)
        );
    }

    #[test]
    fn knows_error_pages() {
        let url = "https://xvideosharing.com/abcdefghijkl";
        assert_eq!(
            classify("<h2>File Not Found</h2>", url, false),
            Some(Kind::Offline)
        );
        assert_eq!(
            classify(
                r#"<div class="h-captcha" data-sitekey="x"></div>"#,
                url,
                false
            ),
            Some(Kind::Captcha)
        );
        assert_eq!(
            classify(
                "<b>This video cannot be watched under this domain</b>",
                url,
                false
            ),
            Some(Kind::ReferrerBlocked)
        );
        // A comment does not count.
        assert_eq!(
            classify(r#"<!-- file:"https://c.test/x.mp4" -->"#, url, false),
            Some(Kind::NoLink)
        );
    }

    #[test]
    fn ignores_other_pages() {
        let player = r#"<script>setup({sources:[{file:"https://c.test/v.mp4"}]})</script>"#;
        assert_eq!(
            classify(player, "https://blog.test/abcdefghijkl", false),
            None
        );
        assert_eq!(classify(player, "https://blog.test/posts/1", false), None);
        assert_eq!(
            classify("<p>Hello</p>", "https://notxvideosharing.com/x", false),
            None
        );
    }

    #[test]
    fn cleans_title() {
        assert_eq!(
            clean_title("Watch My clip.mp4", "xvideosharing.com"),
            "My clip"
        );
        assert_eq!(
            clean_title("My clip - VidSpeed", "www.vidspeed.org"),
            "My clip"
        );
        assert_eq!(
            clean_title("Part 1 - Part 2", "vidspeed.org"),
            "Part 1 - Part 2"
        );
    }

    #[tokio::test]
    async fn resolves_file_page_to_hls_stream() {
        let playlist = b"#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\nseg0.ts\n#EXT-X-ENDLIST\n";
        let cdn = TestServer::start_routes(
            vec![(
                "/hls/v/index.m3u8",
                "application/vnd.apple.mpegurl",
                playlist.to_vec(),
            )],
            TestServerOptions::default(),
        )
        .await;
        let cdn_url = cdn.url("/hls/v/index.m3u8");
        let embed = format!(
            r#"<html><body><div id="vplayer"></div><script>eval(function(p,a,c,k,e,d){{return p}}('0("1").2({{3:[{{4:"5"}}]}});',6,6,'jwplayer|vplayer|setup|sources|file|{cdn_url}'.split('|'),0,{{}}))</script></body></html>"#
        );
        let site = TestServer::start_routes(
            vec![
                (
                    "/abcdefghijkl/my-clip.html",
                    "text/html",
                    br#"<title>Watch My clip.mp4</title><iframe src="/embed-abcdefghijkl.html"></iframe>"#
                        .to_vec(),
                ),
                ("/embed-abcdefghijkl.html", "text/html", embed.into_bytes()),
            ],
            TestServerOptions::default(),
        )
        .await;

        let client = crate::net::build_client();
        let headers = crate::net::request_headers(&[], None, None);
        let page_url = site.url("/abcdefghijkl/my-clip.html");
        let (found, summary) = page::scan(&client, &page_url, &headers).await.unwrap();
        assert_eq!(summary, "Found an XVideoSharing video.");
        let (stream, choices) = &found[0];
        assert_eq!(stream.title, "My clip");
        assert_eq!(stream.suggested_file_name, "My clip.mp4");
        let source = &choices[0].spec.primary;
        assert_eq!(source.url, cdn_url);
        assert_eq!(source.headers, vec![("Referer".to_string(), page_url)]);
    }
}
