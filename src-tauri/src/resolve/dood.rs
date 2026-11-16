//! DoodStream pages. The player on the embed page (`/e/<id>`) gets the video address from
//! `/pass_md5/…` and adds the page's token to it. The page scan calls this before it looks for
//! media links, because the address is not in the HTML.

use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use reqwest::Client;
use reqwest::header::{COOKIE, HeaderMap, HeaderName, HeaderValue, REFERER};

use super::page::{self, Page};
use super::{Choice, direct};
use crate::model::Stream;
use crate::net::DlError;

static PASS_MD5: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"'(/pass_md5/[^<>"']+)'"#).unwrap());
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&token=([a-z0-9]+)").unwrap());
/// The download page (`/d/<id>`) shows the embed page in an iframe.
static EMBED_IFRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<iframe[^>]*\bsrc\s*=\s*["'](/e/[a-z0-9]+)["']"#).unwrap());
static OFFLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)<h1>\s*Oops! Sorry\s*</h1>\s*<p>\s*File you are looking for is not found",
        r"|<title>\s*Video not found\s*\|\s*DoodStream\s*</title>",
        r#"|<iframe src="/e/""#,
    ))
    .unwrap()
});
static SITE_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*-\s*DoodStream(?:\.com)?\s*$").unwrap());
const CAPTCHA: &str = "op=validate&gc_response=";

#[derive(Debug, PartialEq)]
enum Kind {
    Embed { pass: String, token: String },
    Download { embed: String },
    Captcha,
    Offline,
}

/// None when the page is not a DoodStream page.
pub(super) async fn resolve(
    client: &Client,
    page: &Page,
    headers: &HeaderMap,
) -> Option<Result<(Stream, Choice), DlError>> {
    let kind = classify(&page.html)?;
    Some(match kind {
        Kind::Embed { pass, token } => from_embed(client, page, &pass, &token, headers).await,
        Kind::Download { embed } => from_download(client, page, &embed, headers).await,
        Kind::Captcha => Err(captcha()),
        Kind::Offline => Err(offline()),
    })
}

fn classify(html: &str) -> Option<Kind> {
    if let (Some(pass), Some(token)) = (PASS_MD5.captures(html), TOKEN.captures(html)) {
        return Some(Kind::Embed {
            pass: pass[1].to_string(),
            token: token[1].to_string(),
        });
    }
    let lower = html.to_ascii_lowercase();
    if !lower.contains("doodstream") && !lower.contains("doodcdn") {
        return None;
    }
    if OFFLINE.is_match(html) {
        Some(Kind::Offline)
    } else if html.contains(CAPTCHA) {
        Some(Kind::Captcha)
    } else {
        EMBED_IFRAME.captures(html).map(|c| Kind::Download {
            embed: c[1].to_string(),
        })
    }
}

async fn from_download(
    client: &Client,
    page: &Page,
    embed: &str,
    headers: &HeaderMap,
) -> Result<(Stream, Choice), DlError> {
    let url = join(&page.url, embed)?;
    let mut h = headers.clone();
    insert(&mut h, REFERER, &page.url);
    let embed_page = page::fetch_page(client, &url, &h).await?;
    match classify(&embed_page.html) {
        Some(Kind::Embed { pass, token }) => {
            from_embed(client, &embed_page, &pass, &token, headers).await
        }
        Some(Kind::Captcha) => Err(captcha()),
        Some(Kind::Offline) => Err(offline()),
        Some(Kind::Download { .. }) | None => Err(no_link()),
    }
}

async fn from_embed(
    client: &Client,
    page: &Page,
    pass: &str,
    token: &str,
    headers: &HeaderMap,
) -> Result<(Stream, Choice), DlError> {
    let mut h = headers.clone();
    insert(&mut h, REFERER, &page.url);
    h.insert(
        HeaderName::from_static("x-requested-with"),
        HeaderValue::from_static("XMLHttpRequest"),
    );
    if let Some(cookie) = &page.cookie {
        insert(&mut h, COOKIE, cookie);
    }
    let resp = client
        .get(join(&page.url, pass)?)
        .headers(h)
        .send()
        .await
        .map_err(|e| DlError::from_reqwest(&e))?;
    if !resp.status().is_success() {
        return Err(DlError::from_status(resp.status()));
    }
    let body = resp.text().await.map_err(|e| DlError::from_reqwest(&e))?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let media = media_url(&body, token, now_ms).ok_or_else(no_link)?;

    // The CDN gets the site address as Referer, as the site's own player sends it.
    let origin = origin(&page.url)?;
    let mut media_headers = headers.clone();
    insert(&mut media_headers, REFERER, &origin);
    match direct::check(client, &media, &media_headers).await {
        direct::Outcome::File {
            mut stream,
            mut choice,
            ..
        } => {
            choice.spec.primary.headers = vec![("Referer".into(), origin)];
            let title = page::page_title(&page.html).map(|t| clean_title(&t));
            stream.suggested_file_name = super::name_from(title.as_deref(), &media, "mp4");
            if let Some(t) = title.filter(|t| !t.is_empty()) {
                stream.title = t;
            }
            Ok((stream, choice))
        }
        direct::Outcome::Failed(m) => Err(DlError::fatal(m, None)),
        direct::Outcome::Page | direct::Outcome::Playlist(_) => Err(no_link()),
    }
}

/// The `/pass_md5/` answer is the start of the video address. The player adds the token and
/// the current time in milliseconds.
fn media_url(body: &str, token: &str, now_ms: u128) -> Option<String> {
    let prefix = body.trim();
    let parsed = url::Url::parse(prefix).ok()?;
    matches!(parsed.scheme(), "http" | "https")
        .then(|| format!("{prefix}?token={token}&expiry={now_ms}"))
}

/// "Name.mp4 - DoodStream" becomes "Name".
fn clean_title(title: &str) -> String {
    let t = SITE_SUFFIX.replace(title, "");
    let t = t.trim();
    match t.len().checked_sub(4) {
        Some(i) if t.is_char_boundary(i) && t[i..].eq_ignore_ascii_case(".mp4") => t[..i].into(),
        _ => t.into(),
    }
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
        "DoodStream did not give a video link.",
        Some("The site may have changed. Try again later."),
    )
}

fn captcha() -> DlError {
    DlError::fatal(
        "DoodStream asks for a captcha. Siphon cannot solve captchas.",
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

    const EMBED: &str = r#"<html><head><title>My clip.mp4 - DoodStream</title>
        <link href="//i.doodcdn.io" rel="dns-prefetch"></head><body><script>
        $.get('/pass_md5/12345-6-7-1700000000-abcdef/xyz', function(data){
            dsplayer.src(data + makePlay() + "&token=k7f9q2&expiry=" + Date.now());
        });</script></body></html>"#;

    #[test]
    fn reads_embed_page() {
        assert_eq!(
            classify(EMBED),
            Some(Kind::Embed {
                pass: "/pass_md5/12345-6-7-1700000000-abcdef/xyz".into(),
                token: "k7f9q2".into(),
            })
        );
    }

    #[test]
    fn reads_download_page() {
        let html = r#"<title>My clip - DoodStream</title>
            <iframe width="100%" src="/e/k292f5z9jgnb" scrolling="no"></iframe>"#;
        assert_eq!(
            classify(html),
            Some(Kind::Download {
                embed: "/e/k292f5z9jgnb".into()
            })
        );
    }

    #[test]
    fn knows_captcha_and_removed_pages() {
        let captcha = r#"<title>x - DoodStream</title>
            <script>$.get("/dood?op=validate&gc_response=" + token)</script>"#;
        assert_eq!(classify(captcha), Some(Kind::Captcha));
        let removed = "<title>Video not found | DoodStream</title>";
        assert_eq!(classify(removed), Some(Kind::Offline));
    }

    #[test]
    fn ignores_other_pages() {
        assert_eq!(classify(r#"<iframe src="/e/abc123"></iframe>"#), None);
        assert_eq!(classify("<html><body>Hello</body></html>"), None);
    }

    #[test]
    fn builds_media_url() {
        assert_eq!(
            media_url(" https://cdn.test/u5kj/am7g~\n", "k7f9q2", 1779213547300).as_deref(),
            Some("https://cdn.test/u5kj/am7g~?token=k7f9q2&expiry=1779213547300")
        );
        assert_eq!(media_url("RELOAD", "k7f9q2", 1), None);
        assert_eq!(media_url("<html>", "k7f9q2", 1), None);
    }

    #[test]
    fn cleans_title() {
        assert_eq!(clean_title("My clip.mp4 - DoodStream"), "My clip");
        assert_eq!(clean_title("My clip - DoodStream.com "), "My clip");
        assert_eq!(clean_title("Plain"), "Plain");
    }

    #[tokio::test]
    async fn resolves_download_page_to_cdn_file() {
        let video = vec![7u8; 4096];
        let cdn = TestServer::start_routes(
            vec![("/u5kj/am7g~", "video/mp4", video)],
            TestServerOptions::default(),
        )
        .await;
        let cdn_url = cdn.url("/u5kj/am7g~");
        let site = TestServer::start_routes(
            vec![
                (
                    "/d/k292f5z9jgnb",
                    "text/html",
                    br#"<title>My clip - DoodStream</title><iframe src="/e/k292f5z9jgnb"></iframe>"#
                        .to_vec(),
                ),
                ("/e/k292f5z9jgnb", "text/html", EMBED.as_bytes().to_vec()),
                (
                    "/pass_md5/12345-6-7-1700000000-abcdef/xyz",
                    "text/html",
                    cdn_url.clone().into_bytes(),
                ),
            ],
            TestServerOptions::default(),
        )
        .await;

        let client = crate::net::build_client();
        let headers = crate::net::request_headers(&[], None, None);
        let (found, summary) = page::scan(&client, &site.url("/d/k292f5z9jgnb"), &headers)
            .await
            .unwrap();
        assert_eq!(summary, "Found a DoodStream video.");
        let (stream, choices) = &found[0];
        assert_eq!(stream.title, "My clip");
        assert_eq!(stream.suggested_file_name, "My clip.mp4");
        assert_eq!(stream.qualities[0].size_bytes, Some(4096));
        let source = &choices[0].spec.primary;
        assert!(
            source
                .url
                .starts_with(&format!("{cdn_url}?token=k7f9q2&expiry=")),
            "{}",
            source.url
        );
        assert_eq!(source.headers, vec![("Referer".to_string(), site.url("/"))]);
    }
}
