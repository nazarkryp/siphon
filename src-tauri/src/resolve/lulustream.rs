//! Lulustream pages (an XFileSharing site). As JDownloader does, Siphon first asks for the
//! original file: `/d/<id>` lists the qualities, `/d/<id>_<q>` has a form with
//! `op=download_orig`, and the answer to the form has the file link. When the site gives no
//! download, Siphon takes the player's stream (HLS) from the page or from the embed page
//! `/e/<id>`. The page scan calls this before it looks for media links.

use std::sync::LazyLock;

use futures_util::StreamExt;
use regex::{Captures, Regex};
use reqwest::Client;
use reqwest::header::{CONTENT_TYPE, COOKIE, HeaderMap, HeaderName, HeaderValue, REFERER};

use super::page::{self, Page};
use super::{Choice, direct, hls};
use crate::model::Stream;
use crate::net::DlError;
use crate::util;

/// The domains of JDownloader's plugin, and `lplaygo.com`, where the embed pages redirect to.
/// The embed pages do not show the site name.
const DOMAINS: [&str; 9] = [
    "lulustream.com",
    "luluvdo.com",
    "luluvid.com",
    "lulu.st",
    "lulu0.ovh",
    "luluvdoo.com",
    "tnmr.org",
    "cdn1.site",
    "lplaygo.com",
];
const MAX_ANSWER_BYTES: usize = 2 * 1024 * 1024;

/// The site pages on other domains: the footer "© 2023 LuluStream" or the title.
static SITE_MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:©|&copy;)\s*\d{4}\s*LuluStream|<title>[^<]*\bLuluStream\b").unwrap()
});
/// `/<id>`, `/<id>/<name>`, `/d/<id>`, `/d/<id>_<quality>`, `/e/<id>`, `/embed-<id>.html`.
static FILE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/(?:[de]/|embed[-/])?([a-z0-9]{12})(?:[/_.]|$)").unwrap());
static OFFLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r">\s*(?:[*-]\s*)?(?:Oops! Page Not Found|Sorry, the page you're looking for doesn't exist",
        r"|File is no longer available|No such file|File Not Found|File Deleted",
        r"|The file was (?:removed|deleted) by|The file expired",
        r"|File has been removed due to copyright issues|video you are looking for is not found)",
    ))
    .unwrap()
});
static PROCESSING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)>\s*Video is processing now").unwrap());
static DISABLED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)>\s*Downloads (?:disabled for this file|are disabled for your country)")
        .unwrap()
});
static LIMIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)You have reached the (?:maximum limit|download[- ]limit)|You have to wait|Download limit reached")
        .unwrap()
});
static CAPTCHA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)class\s*=\s*["'][^"']*\b(?:g-recaptcha|h-captcha|cf-turnstile)\b|data-sitekey\s*="#,
        r"|/captchas/[a-z0-9]+\.jpe?g|padding-left:\d+px;padding-top:\d+px|>\s*Wrong captcha",
    ))
    .unwrap()
});
/// The new download page links each quality: `/d/<id>_o`.
static QUALITY_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/d/([a-z0-9]{12})_([a-z])(?:[^a-z0-9]|$)").unwrap());
/// The old download page calls `download_video('<id>','<quality>','<hash>')`.
static QUALITY_CALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"download_video\('([a-z0-9]+)','([^<>"']*)','([^<>"']*)'"#).unwrap()
});
static FORM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<form\b([^>]*)>(.*?)</form>").unwrap());
static INPUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<input\b([^>]*)>").unwrap());
static ATTR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)([a-z_:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#).unwrap()
});
static DIRECT_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"href\s*=\s*"(https?://[^"]+)"[^>]*>\s*Direct Download Link"#).unwrap()
});
/// The usual XFileSharing file address: `https://<server>/d/<hash>/<name>`.
static FILE_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"https?://[^\s<>"'/]+/(?:files|d|cgi-bin/dl\.cgi|dl)/(?:\d+/)?[a-z0-9]+/[^\s<>"'/]+"#,
    )
    .unwrap()
});
static STREAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\bfile\s*:\s*["'](https?://[^"']+?\.(?:m3u8|mp4)(?:[?#][^"']*)?)["']"#)
        .unwrap()
});
/// The arguments of `eval(function(p,a,c,k,e,d){…}('<code>',<base>,<count>,'<words>'.split('|')…))`.
static PACKED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\}\('((?:[^'\\]|\\.)*)',\s*(\d+),\s*(\d+),\s*'((?:[^'\\]|\\.)*)'\.split\('\|'\)")
        .unwrap()
});
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\w+\b").unwrap());
static OG_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:name|property)\s*=\s*"og:title"\s+content\s*=\s*"([^"]+)""#).unwrap()
});
static H1_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<h1 class="h5">([^<]+)</h1>"#).unwrap());
static SITE_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*[-|]\s*LuluStream(?:\.com)?\s*$").unwrap());
static VIDEO_EXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\.(?:mp4|mkv|webm|avi|mov|m4v|flv)$").unwrap());

type Found = (Stream, Vec<Choice>);

/// The result of one way to get the video.
enum Attempt<T> {
    Got(T),
    /// This way gives no video. The error is shown when the other way also gives none.
    Missing(DlError),
}

/// None when the page is not a Lulustream video page.
pub(super) async fn resolve(
    client: &Client,
    page: &Page,
    headers: &HeaderMap,
) -> Option<Result<Found, DlError>> {
    let id = file_id(page)?;
    Some(if OFFLINE.is_match(&page.html) {
        Err(offline())
    } else {
        from_page(client, page, &id, headers).await
    })
}

/// The file id from the address, when the page is on a Lulustream domain or shows the site name.
fn file_id(page: &Page) -> Option<String> {
    let url = url::Url::parse(&page.url).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let known = DOMAINS
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")));
    if !known && !SITE_MARK.is_match(&page.html) {
        return None;
    }
    FILE_ID.captures(url.path()).map(|c| c[1].to_string())
}

async fn from_page(
    client: &Client,
    page: &Page,
    id: &str,
    headers: &HeaderMap,
) -> Result<Found, DlError> {
    let title = title(&page.html);
    let name = title.as_deref().unwrap_or(id);
    let mut session = Session::new(client, headers, page);
    let official = match official_link(&mut session, page, id).await? {
        Attempt::Got(link) => {
            let referer = origin(&page.url)?;
            return from_file(client, &link, &referer, title.as_deref(), headers).await;
        }
        Attempt::Missing(e) => e,
    };
    let (media, referer) = match player_stream(&mut session, page, id).await? {
        Attempt::Got(found) => found,
        Attempt::Missing(_) => return Err(official),
    };
    if util::path_ends_with(&media, ".m3u8") {
        let mut media_headers = headers.clone();
        insert(&mut media_headers, REFERER, &referer);
        let (mut stream, mut choices, _) =
            hls::resolve(client, &media, &media_headers, Some(name)).await?;
        for choice in &mut choices {
            choice.spec.primary.headers = vec![("Referer".into(), referer.clone())];
            if let Some(audio) = &mut choice.spec.audio {
                audio.headers = vec![("Referer".into(), referer.clone())];
            }
        }
        if let Some(t) = title {
            stream.title = t;
        }
        Ok((stream, choices))
    } else {
        from_file(client, &media, &referer, title.as_deref(), headers).await
    }
}

/// The site's own download: the best quality that `/d/<id>` offers.
async fn official_link(
    s: &mut Session<'_>,
    page: &Page,
    id: &str,
) -> Result<Attempt<String>, DlError> {
    let list_path = format!("/d/{id}");
    let fetched;
    let list = if url_path(&page.url).as_deref() == Some(list_path.as_str()) {
        page
    } else {
        match s.get(&join(&page.url, &list_path)?, &page.url).await {
            Ok(p) => {
                fetched = p;
                &fetched
            }
            Err(e) => return Ok(Attempt::Missing(e)),
        }
    };
    if let Some(e) = blocked(&list.html)? {
        return Ok(Attempt::Missing(e));
    }
    let target = match best_quality(&list.html, id) {
        Some(Quality::Page(path)) => path,
        Some(Quality::Call { mode, hash }) => {
            format!("/dl?op=download_orig&id={id}&mode={mode}&hash={hash}")
        }
        None => return Ok(Attempt::Missing(no_download())),
    };
    let quality = match s.get(&join(&list.url, &target)?, &list.url).await {
        Ok(p) => p,
        Err(e) => return Ok(Attempt::Missing(e)),
    };
    if let Some(e) = blocked(&quality.html)? {
        return Ok(Attempt::Missing(e));
    }
    let answer = match download_form(&quality.html, &quality.url) {
        Some(form) => match s.submit(&form, &quality.url).await {
            Ok(html) => html,
            Err(e) => return Ok(Attempt::Missing(e)),
        },
        None => quality.html.clone(),
    };
    if let Some(link) = file_link(&answer) {
        return Ok(Attempt::Got(link));
    }
    if CAPTCHA.is_match(&answer) || CAPTCHA.is_match(&quality.html) {
        return Ok(Attempt::Missing(captcha()));
    }
    Ok(Attempt::Missing(blocked(&answer)?.unwrap_or_else(no_link)))
}

/// The player's source from the page, or from the embed page `/e/<id>`. Gives the source and
/// the Referer that the player sends.
async fn player_stream(
    s: &mut Session<'_>,
    page: &Page,
    id: &str,
) -> Result<Attempt<(String, String)>, DlError> {
    if let Some(media) = stream_url(&page.html) {
        return Ok(Attempt::Got((media, origin(&page.url)?)));
    }
    let embed_path = format!("/e/{id}");
    if url_path(&page.url).as_deref() == Some(embed_path.as_str()) {
        return Ok(Attempt::Missing(no_link()));
    }
    let embed = match s.get(&join(&page.url, &embed_path)?, &page.url).await {
        Ok(p) => p,
        Err(e) => return Ok(Attempt::Missing(e)),
    };
    if OFFLINE.is_match(&embed.html) {
        return Err(offline());
    }
    Ok(match stream_url(&embed.html) {
        Some(media) => Attempt::Got((media, origin(&embed.url)?)),
        None => Attempt::Missing(no_link()),
    })
}

async fn from_file(
    client: &Client,
    link: &str,
    referer: &str,
    title: Option<&str>,
    headers: &HeaderMap,
) -> Result<Found, DlError> {
    let mut media_headers = headers.clone();
    insert(&mut media_headers, REFERER, referer);
    match direct::check(client, link, &media_headers).await {
        direct::Outcome::File {
            mut stream,
            mut choice,
            ..
        } => {
            choice.spec.primary.headers = vec![("Referer".into(), referer.into())];
            stream.suggested_file_name = super::name_from(title, link, "mp4");
            if let Some(t) = title {
                stream.title = t.into();
            }
            Ok((stream, vec![choice]))
        }
        direct::Outcome::Failed(m) => Err(DlError::fatal(m, None)),
        direct::Outcome::Page | direct::Outcome::Playlist(_) => Err(no_link()),
    }
}

/// `Err` for a page that ends the resolve (removed, still processing). `Ok(Some)` for a page
/// that gives no download, so the player stream is tried next.
fn blocked(html: &str) -> Result<Option<DlError>, DlError> {
    if OFFLINE.is_match(html) {
        Err(offline())
    } else if PROCESSING.is_match(html) {
        Err(DlError::fatal(
            "Lulustream is still processing the video.",
            Some("Try again later."),
        ))
    } else if DISABLED.is_match(html) {
        Ok(Some(no_download()))
    } else if LIMIT.is_match(html) {
        Ok(Some(DlError::fatal(
            "Lulustream asks you to wait before the next download.",
            Some("Try again later."),
        )))
    } else {
        Ok(None)
    }
}

#[derive(Debug, PartialEq)]
enum Quality {
    /// The new download page: the path of the quality page.
    Page(String),
    /// The old download page: the values for `/dl?op=download_orig`.
    Call { mode: String, hash: String },
}

/// The best quality, in JDownloader's order: x, o (original), h, n, l.
fn best_quality(html: &str, id: &str) -> Option<Quality> {
    fn rank(q: &str) -> Option<u8> {
        match q {
            "x" => Some(5),
            "o" => Some(4),
            "h" => Some(3),
            "n" => Some(2),
            "l" => Some(1),
            _ => None,
        }
    }
    let pages = QUALITY_LINK
        .captures_iter(html)
        .filter(|c| &c[1] == id)
        .filter_map(|c| Some((rank(&c[2])?, Quality::Page(format!("/d/{id}_{}", &c[2])))));
    let calls = QUALITY_CALL
        .captures_iter(html)
        .filter(|c| &c[1] == id && !c[3].is_empty())
        .filter_map(|c| {
            let quality = Quality::Call {
                mode: c[2].to_string(),
                hash: c[3].to_string(),
            };
            Some((rank(&c[2])?, quality))
        });
    // A later entry wins a tie, so the new page links come last.
    calls.chain(pages).max_by_key(|(r, _)| *r).map(|(_, q)| q)
}

#[derive(Debug, PartialEq)]
struct Form {
    url: String,
    post: bool,
    fields: Vec<(String, String)>,
}

/// The form with `op=download_orig` (new pages) or `op=download1` (old pages).
fn download_form(html: &str, page_url: &str) -> Option<Form> {
    FORM.captures_iter(html).find_map(|c| {
        let tag = attrs(&c[1]);
        let mut fields = Vec::new();
        let mut submit = false;
        for input in INPUT.captures_iter(&c[2]) {
            let a = attrs(&input[1]);
            let get = |k: &str| a.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
            let Some(name) = get("name").filter(|n| !n.is_empty()) else {
                continue;
            };
            let value = get("value").unwrap_or("").to_string();
            match get("type").unwrap_or("text").to_ascii_lowercase().as_str() {
                "submit" if !submit => submit = true,
                "submit" | "button" | "image" | "reset" | "file" => continue,
                "checkbox" | "radio" if get("checked").is_none() => continue,
                _ => {}
            }
            fields.push((name.to_string(), value));
        }
        let op = fields.iter().find(|(n, _)| n == "op").map(|(_, v)| v)?;
        if op != "download_orig" && op != "download1" {
            return None;
        }
        let get = |k: &str| tag.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        let action = get("action").filter(|a| !a.trim().is_empty());
        let url = match action {
            Some(a) => url::Url::parse(page_url)
                .ok()?
                .join(a.trim())
                .ok()?
                .to_string(),
            None => page_url.to_string(),
        };
        let post = get("method").is_some_and(|m| m.eq_ignore_ascii_case("post"));
        Some(Form { url, post, fields })
    })
}

/// The attributes of a tag, names in lower case, values with HTML entities decoded.
fn attrs(tag: &str) -> Vec<(String, String)> {
    ATTR.captures_iter(tag)
        .map(|c| {
            let value = c
                .get(2)
                .or(c.get(3))
                .or(c.get(4))
                .map_or("", |m| m.as_str());
            (c[1].to_ascii_lowercase(), page::unescape_html(value))
        })
        .collect()
}

fn file_link(html: &str) -> Option<String> {
    let link = DIRECT_LINK
        .captures(html)
        .map(|c| c[1].to_string())
        .or_else(|| FILE_LINK.find(html).map(|m| m.as_str().to_string()))?;
    Some(page::unescape_html(&link))
}

/// The player's source, also inside packed JavaScript.
fn stream_url(html: &str) -> Option<String> {
    let find = |text: &str| {
        let text = text.replace("\\/", "/");
        STREAM.captures(&text).map(|c| page::unescape_html(&c[1]))
    };
    find(html).or_else(|| {
        PACKED
            .captures_iter(html)
            .filter_map(|c| unpack(&c))
            .find_map(|code| find(&code))
    })
}

/// Reverses the "p,a,c,k,e,d" packer: each word in the code is a number in the given base
/// and stands for the word at that place in the list.
fn unpack(c: &Captures) -> Option<String> {
    let code = c[1].replace("\\'", "'").replace("\\\\", "\\");
    let base: u32 = c[2].parse().ok().filter(|b| (2..=62).contains(b))?;
    let words: Vec<&str> = c[4].split('|').collect();
    let out = WORD.replace_all(&code, |w: &Captures| {
        let word = &w[0];
        decode_word(word, base)
            .and_then(|i| words.get(i))
            .filter(|s| !s.is_empty())
            .map_or_else(|| word.to_string(), |s| (*s).to_string())
    });
    Some(out.into_owned())
}

/// The packer's digits: 0-9, then a-z (10-35), then A-Z (36-61).
fn decode_word(word: &str, base: u32) -> Option<usize> {
    word.chars().try_fold(0usize, |n, ch| {
        let d = match ch {
            '0'..='9' => ch as u32 - '0' as u32,
            'a'..='z' => ch as u32 - 'a' as u32 + 10,
            'A'..='Z' => ch as u32 - 'A' as u32 + 36,
            _ => return None,
        };
        (d < base).then_some(())?;
        n.checked_mul(base as usize)?.checked_add(d as usize)
    })
}

/// The video name: `og:title`, then the page heading, then the page title.
fn title(html: &str) -> Option<String> {
    let raw = OG_TITLE
        .captures(html)
        .or_else(|| H1_TITLE.captures(html))
        .map(|c| page::unescape_html(&c[1]))
        .or_else(|| page::page_title(html))?;
    let t = SITE_SUFFIX.replace(raw.trim(), "");
    let t = VIDEO_EXT.replace(t.trim(), "");
    let t = t.trim();
    (!t.is_empty() && !t.eq_ignore_ascii_case("LuluStream")).then(|| t.to_string())
}

/// The requests of one resolve. Siphon keeps no cookie store, so this keeps the site's cookies.
struct Session<'a> {
    client: &'a Client,
    headers: &'a HeaderMap,
    cookies: Vec<(String, String)>,
}

impl<'a> Session<'a> {
    fn new(client: &'a Client, headers: &'a HeaderMap, page: &Page) -> Self {
        let mut s = Self {
            client,
            headers,
            cookies: Vec::new(),
        };
        s.keep(page.cookie.as_deref());
        s
    }

    fn keep(&mut self, cookie: Option<&str>) {
        for pair in cookie.unwrap_or("").split(';') {
            let Some((name, value)) = pair.trim().split_once('=') else {
                continue;
            };
            self.cookies.retain(|(n, _)| n != name);
            self.cookies.push((name.to_string(), value.to_string()));
        }
    }

    fn request_headers(&self, referer: &str) -> HeaderMap {
        let mut h = self.headers.clone();
        insert(&mut h, REFERER, referer);
        if !self.cookies.is_empty() {
            let cookie: Vec<String> = self
                .cookies
                .iter()
                .map(|(n, v)| format!("{n}={v}"))
                .collect();
            insert(&mut h, COOKIE, &cookie.join("; "));
        }
        h
    }

    async fn get(&mut self, url: &str, referer: &str) -> Result<Page, DlError> {
        let p = page::fetch_page(self.client, url, &self.request_headers(referer)).await?;
        self.keep(p.cookie.as_deref());
        Ok(p)
    }

    /// Sends the form and gives the HTML of the answer.
    async fn submit(&mut self, form: &Form, referer: &str) -> Result<String, DlError> {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(&form.fields)
            .finish();
        let headers = self.request_headers(referer);
        let request = if form.post {
            self.client
                .post(&form.url)
                .headers(headers)
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(body)
        } else {
            let mut url = url::Url::parse(&form.url).map_err(|_| no_link())?;
            url.set_query(Some(&body));
            self.client.get(url).headers(headers)
        };
        let resp = request
            .send()
            .await
            .map_err(|e| DlError::from_reqwest(&e))?;
        if !resp.status().is_success() {
            return Err(DlError::from_status(resp.status()));
        }
        let mut stream = resp.bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            bytes.extend_from_slice(&chunk.map_err(|e| DlError::from_reqwest(&e))?);
            if bytes.len() >= MAX_ANSWER_BYTES {
                break;
            }
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn url_path(url: &str) -> Option<String> {
    url::Url::parse(url).ok().map(|u| u.path().to_string())
}

fn join(base: &str, path: &str) -> Result<String, DlError> {
    url::Url::parse(base)
        .and_then(|b| b.join(path))
        .map(|u| u.to_string())
        .map_err(|_| no_link())
}

fn origin(url: &str) -> Result<String, DlError> {
    let u = url::Url::parse(url).map_err(|_| no_link())?;
    Ok(format!("{}/", u.origin().ascii_serialization()))
}

fn insert(headers: &mut HeaderMap, name: HeaderName, value: &str) {
    if let Ok(v) = HeaderValue::from_str(value) {
        headers.insert(name, v);
    }
}

fn no_link() -> DlError {
    DlError::fatal(
        "Lulustream did not give a video link.",
        Some("The site may have changed. Try again later."),
    )
}

fn no_download() -> DlError {
    DlError::fatal("Lulustream does not offer a download for this video.", None)
}

fn captcha() -> DlError {
    DlError::fatal(
        "Lulustream asks for a captcha. Siphon cannot solve captchas.",
        None,
    )
}

fn offline() -> DlError {
    DlError::fatal("The video was removed or does not exist.", None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{TestServer, TestServerOptions};

    fn page(url: &str, html: &str) -> Page {
        Page {
            html: html.into(),
            url: url.into(),
            cookie: None,
        }
    }

    /// `jwplayer("vplayer").setup({sources:[{file:"<url>"}]});` in packed form. The words 0
    /// and 1 are empty, so the digits of an IP address stay as they are.
    fn packed(scheme_host: &str) -> String {
        format!(
            "<script>eval(function(p,a,c,k,e,d){{while(c--)if(k[c])p=p.replace(new RegExp('\\\\b'+c.toString(a)+'\\\\b','g'),k[c]);return p}}('2(\"3\").4({{5:[{{6:\"{scheme_host}/a/b.c?t=d\"}}]}});',36,14,'||jwplayer|vplayer|setup|sources|file|x|x|x|hls|master|m3u8|abc'.split('|'),0,{{}}))</script>"
        )
    }

    #[test]
    fn finds_file_id_on_known_and_marked_pages() {
        let id = |url: &str, html: &str| file_id(&page(url, html));
        assert_eq!(
            id("https://lulustream.com/abcdefghijkl", "").as_deref(),
            Some("abcdefghijkl")
        );
        assert_eq!(
            id("https://www.luluvdo.com/abcdefghijkl/My_clip.mp4.html", "").as_deref(),
            Some("abcdefghijkl")
        );
        assert_eq!(
            id("https://lplaygo.com/e/abcdefghijkl", "").as_deref(),
            Some("abcdefghijkl")
        );
        assert_eq!(
            id("https://lulu.st/d/abcdefghijkl_o", "").as_deref(),
            Some("abcdefghijkl")
        );
        assert_eq!(
            id("https://lulustream.com/embed-abcdefghijkl.html", "").as_deref(),
            Some("abcdefghijkl")
        );
        let footer = r#"<p class="text-muted">© 2023 LuluStream. <br> All rights reserved.</p>"#;
        assert_eq!(
            id("https://mirror.test/abcdefghijkl", footer).as_deref(),
            Some("abcdefghijkl")
        );
        assert_eq!(
            id(
                "https://mirror.test/abcdefghijkl",
                "<title>LuluStream</title>"
            )
            .as_deref(),
            Some("abcdefghijkl")
        );
    }

    #[test]
    fn ignores_other_pages() {
        let id = |url: &str, html: &str| file_id(&page(url, html));
        assert_eq!(
            id("https://blog.test/abcdefghijkl", "I like LuluStream videos"),
            None
        );
        assert_eq!(
            id("https://lulustream.com/", "<title>LuluStream</title>"),
            None
        );
        assert_eq!(id("https://lulustream.com/?op=registration", ""), None);
        assert_eq!(id("https://notlulustream.com/abcdefghijkl", ""), None);
    }

    #[test]
    fn knows_removed_pages() {
        // The three pages that the site gives for an unknown id.
        assert!(OFFLINE.is_match("<h3 class=\"text-center mb-3\">\n  File Not Found\n</h3>"));
        assert!(OFFLINE.is_match("<div class=\"alert alert-danger\">\n No such file=abcdefghijkl"));
        assert!(OFFLINE.is_match(
            "<div style=\"top:50%\">File is no longer available as it expired or has been deleted.</div>"
        ));
        assert!(!OFFLINE.is_match("<h1 class=\"h5\">My clip</h1>"));
    }

    #[test]
    fn sorts_blocked_pages() {
        assert!(blocked("<b>File Not Found</b>").is_err());
        assert!(blocked("<p> Video is processing now</p>").is_err());
        assert_eq!(
            blocked("<p>Downloads disabled for this file</p>")
                .unwrap()
                .map(|e| e.message),
            Some(no_download().message)
        );
        assert!(blocked("You have to wait 5 minutes").unwrap().is_some());
        assert!(blocked("<h1 class=\"h5\">My clip</h1>").unwrap().is_none());
    }

    #[test]
    fn picks_best_quality() {
        let html = r#"<a href="/d/abcdefghijkl_n">Normal</a> 640x360, 50.1 MB
            <a href="https://lulustream.com/d/abcdefghijkl_o">Original</a> 1920x1080, 300 MB
            <a href="/d/abcdefghijkl_h">High</a> <a href="/d/otherfile123_x">Other</a>
            <a href="/d/abcdefghijkl_q">Unknown</a>"#;
        assert_eq!(
            best_quality(html, "abcdefghijkl"),
            Some(Quality::Page("/d/abcdefghijkl_o".into()))
        );
        let old = r#"<tr><td><a onclick="download_video('abcdefghijkl','n','11-aa')">Normal</a></td></tr>
            <tr><td><a onclick="download_video('abcdefghijkl','h','22-bb')">High</a></td></tr>"#;
        assert_eq!(
            best_quality(old, "abcdefghijkl"),
            Some(Quality::Call {
                mode: "h".into(),
                hash: "22-bb".into()
            })
        );
        assert_eq!(
            best_quality("<a href=\"/d/abcdefghijkl\">", "abcdefghijkl"),
            None
        );
    }

    #[test]
    fn reads_download_form() {
        let html = r#"<form id="search" action="/search"><input name="q"></form>
            <form method="POST" action=''>
              <input type="hidden" name="op" value="download_orig">
              <input type=hidden name=id value=abcdefghijkl>
              <input type="hidden" name="hash" value="1-2&amp;3">
              <input type="checkbox" name="agree">
              <input type="submit" name="go" value="Download">
              <input type="submit" name="other" value="No">
              <button type="submit">Download</button>
            </form>"#;
        assert_eq!(
            download_form(html, "https://lulustream.com/d/abcdefghijkl_o"),
            Some(Form {
                url: "https://lulustream.com/d/abcdefghijkl_o".into(),
                post: true,
                fields: vec![
                    ("op".into(), "download_orig".into()),
                    ("id".into(), "abcdefghijkl".into()),
                    ("hash".into(), "1-2&3".into()),
                    ("go".into(), "Download".into()),
                ],
            })
        );
        let old = r#"<form action="/dl"><input type="hidden" name="op" value="download1"></form>"#;
        let form = download_form(old, "https://lulustream.com/x").unwrap();
        assert_eq!(form.url, "https://lulustream.com/dl");
        assert!(!form.post);
        assert_eq!(
            download_form(
                "<form><input name=op value=search></form>",
                "https://a.test/"
            ),
            None
        );
    }

    #[test]
    fn finds_file_link_in_answer() {
        let answer = r#"<a href="https://s12.cdn.test/d/x7h2k9q4w1zt/My_clip.mp4?a=1&amp;b=2" class="btn">
            Direct Download Link</a>"#;
        assert_eq!(
            file_link(answer).as_deref(),
            Some("https://s12.cdn.test/d/x7h2k9q4w1zt/My_clip.mp4?a=1&b=2")
        );
        assert_eq!(
            file_link(r#"<a href="http://1.2.3.4:182/d/x7h2k9q4w1zt/clip.mp4">Get</a>"#).as_deref(),
            Some("http://1.2.3.4:182/d/x7h2k9q4w1zt/clip.mp4")
        );
        assert_eq!(
            file_link(r#"<a href="https://lulustream.com/d/abcdefghijkl_o">"#),
            None
        );
    }

    #[test]
    fn unpacks_player_script() {
        let html = packed("https://x.x");
        let code = PACKED.captures(&html).and_then(|c| unpack(&c)).unwrap();
        assert_eq!(
            code,
            r#"jwplayer("vplayer").setup({sources:[{file:"https://x.x/hls/master.m3u8?t=abc"}]});"#
        );
        assert_eq!(
            stream_url(&html).as_deref(),
            Some("https://x.x/hls/master.m3u8?t=abc")
        );
    }

    #[test]
    fn finds_plain_player_source() {
        let html = r#"sources: [{file:"https:\/\/cdn.test\/hls2\/01\/abc_,l,n,.urlset\/master.m3u8?t=1&amp;e=2"}]"#;
        assert_eq!(
            stream_url(html).as_deref(),
            Some("https://cdn.test/hls2/01/abc_,l,n,.urlset/master.m3u8?t=1&e=2")
        );
        assert_eq!(stream_url(r#"image: "https://cdn.test/poster.jpg""#), None);
    }

    #[test]
    fn decodes_packer_words() {
        assert_eq!(decode_word("0", 36), Some(0));
        assert_eq!(decode_word("z", 36), Some(35));
        assert_eq!(decode_word("10", 36), Some(36));
        assert_eq!(decode_word("A", 62), Some(36));
        assert_eq!(decode_word("A", 36), None);
        assert_eq!(decode_word("_", 62), None);
    }

    #[test]
    fn reads_title() {
        assert_eq!(
            title(r#"<meta name="og:title" content="My clip &amp; more.mp4">"#).as_deref(),
            Some("My clip & more")
        );
        assert_eq!(
            title(r#"<h1 class="h5">My clip</h1>"#).as_deref(),
            Some("My clip")
        );
        assert_eq!(
            title("<title>My clip - LuluStream</title>").as_deref(),
            Some("My clip")
        );
        assert_eq!(title("<title>LuluStream</title>"), None);
    }

    #[tokio::test]
    async fn resolves_video_page_to_original_file() {
        let video = vec![7u8; 4096];
        let cdn = TestServer::start_routes(
            vec![("/d/x7h2k9q4w1zt/my_clip.mp4", "video/mp4", video)],
            TestServerOptions::default(),
        )
        .await;
        let cdn_url = cdn.url("/d/x7h2k9q4w1zt/my_clip.mp4");
        let answer = format!(r#"<a href="{cdn_url}" class="btn">Direct Download Link</a>"#);
        let site = TestServer::start_routes(
            vec![
                (
                    "/abcdefghijkl",
                    "text/html",
                    br#"<title>LuluStream</title><meta name="og:title" content="My clip.mp4">
                        <a href="/d/abcdefghijkl">Download</a><p>&copy; 2023 LuluStream.</p>"#
                        .to_vec(),
                ),
                (
                    "/d/abcdefghijkl",
                    "text/html",
                    br#"<a href="/d/abcdefghijkl_n">Normal</a> <a href="/d/abcdefghijkl_o">Original</a>"#
                        .to_vec(),
                ),
                (
                    "/d/abcdefghijkl_o",
                    "text/html",
                    br#"<form method="POST" action="/dl">
                        <input type="hidden" name="op" value="download_orig">
                        <input type="hidden" name="id" value="abcdefghijkl">
                        <input type="hidden" name="mode" value="o"></form>"#
                        .to_vec(),
                ),
                ("/dl", "text/html", answer.into_bytes()),
            ],
            TestServerOptions::default(),
        )
        .await;

        let client = crate::net::build_client();
        let headers = crate::net::request_headers(&[], None, None);
        let (found, summary) = page::scan(&client, &site.url("/abcdefghijkl"), &headers)
            .await
            .unwrap();
        assert_eq!(summary, "Found a Lulustream video.");
        let (stream, choices) = &found[0];
        assert_eq!(stream.title, "My clip");
        assert_eq!(stream.suggested_file_name, "My clip.mp4");
        assert_eq!(stream.qualities[0].size_bytes, Some(4096));
        let source = &choices[0].spec.primary;
        assert_eq!(source.url, cdn_url);
        assert_eq!(source.headers, vec![("Referer".to_string(), site.url("/"))]);
    }

    #[tokio::test]
    async fn falls_back_to_player_stream() {
        let playlist = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\nseg0.ts\n#EXT-X-ENDLIST\n";
        let cdn = TestServer::start_routes(
            vec![(
                "/hls/master.m3u8",
                "application/vnd.apple.mpegurl",
                playlist.as_bytes().to_vec(),
            )],
            TestServerOptions::default(),
        )
        .await;
        let cdn_root = cdn.url("");
        let site = TestServer::start_routes(
            vec![
                (
                    "/abcdefghijkl",
                    "text/html",
                    r#"<title>LuluStream</title><h1 class="h5">My clip</h1>
                        <iframe src="/e/abcdefghijkl"></iframe><p>© 2023 LuluStream.</p>"#
                        .as_bytes()
                        .to_vec(),
                ),
                (
                    "/d/abcdefghijkl",
                    "text/html",
                    b"<div class=\"alert\">Downloads disabled for this file</div>".to_vec(),
                ),
                (
                    "/e/abcdefghijkl",
                    "text/html",
                    packed(cdn_root.trim_end_matches('/')).into_bytes(),
                ),
            ],
            TestServerOptions::default(),
        )
        .await;

        let client = crate::net::build_client();
        let headers = crate::net::request_headers(&[], None, None);
        let (found, summary) = page::scan(&client, &site.url("/abcdefghijkl"), &headers)
            .await
            .unwrap();
        assert_eq!(summary, "Found a Lulustream video.");
        let (stream, choices) = &found[0];
        assert_eq!(stream.title, "My clip");
        assert_eq!(stream.suggested_file_name, "My clip.mp4");
        let source = &choices[0].spec.primary;
        assert_eq!(source.url, cdn.url("/hls/master.m3u8?t=abc"));
        assert_eq!(source.headers, vec![("Referer".to_string(), site.url("/"))]);
    }

    #[tokio::test]
    async fn reports_removed_video() {
        let site = TestServer::start_routes(
            vec![(
                "/abcdefghijkl",
                "text/html",
                b"<title>LuluStream</title><h3>\n  File Not Found\n</h3>".to_vec(),
            )],
            TestServerOptions::default(),
        )
        .await;
        let client = crate::net::build_client();
        let headers = crate::net::request_headers(&[], None, None);
        let err = page::scan(&client, &site.url("/abcdefghijkl"), &headers)
            .await
            .unwrap_err();
        assert_eq!(err.message, offline().message);
    }
}
