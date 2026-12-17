//! Clipboard watch: asks the user about a copied link in a small window in the corner of
//! the screen.

use std::sync::Arc;
use std::time::Duration;

use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::core::Core;
use crate::{resolve, util};

/// The label of the corner window. `main.tsx` renders the prompt for this label, and
/// `capabilities/default.json` lists it.
pub const PROMPT_WINDOW: &str = "clipboard-prompt";
/// The size of the corner window in logical pixels. The card in `ClipboardPrompt.tsx` fills it.
const PROMPT_WIDTH: f64 = 420.0;
const PROMPT_HEIGHT: f64 = 146.0;
/// The space between the corner window and the edges of the work area, in logical pixels.
const PROMPT_MARGIN: f64 = 16.0;

pub fn start_watcher(core: Arc<Core>) {
    tauri::async_runtime::spawn(async move {
        // The text on the clipboard at start is old. Only new copies count.
        let mut last = core.app().clipboard().read_text().ok();
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let text = core.app().clipboard().read_text().ok();
            if text == last {
                continue;
            }
            last = text.clone();
            let settings = core.settings();
            if !settings.clipboard_watch {
                continue;
            }
            // The prefetch list counts only while Smart prefetch is on.
            let sites: &[String] = if settings.smart_prefetch {
                &settings.prefetch_sites
            } else {
                &[]
            };
            if let Some(url) = text.as_deref().and_then(|t| link_in(t, sites))
                && !core.has_source(&url)
            {
                core.show_clipboard_prompt(&url);
                core.prefetch(&url);
            }
        }
    });
}

/// Shows the corner window for a copied link, or gives the new link to the open window.
/// The window shows without focus, so the user can continue to type in the other app.
/// Call it from an async task: on Windows, a window that is made in a sync command can
/// lock the app.
pub fn show_prompt(app: &AppHandle, url: &str, dark: bool) -> tauri::Result<()> {
    if app.get_webview_window(PROMPT_WINDOW).is_some() {
        return app.emit_to(
            PROMPT_WINDOW,
            "clipboard-link",
            serde_json::json!({ "url": url }),
        );
    }
    // The page needs some time to load. Until then the window shows this color, the
    // `--color-surface` of tokens.css, so a dark window does not flash white.
    let background = if dark {
        Color(0x20, 0x1f, 0x1e, 0xff)
    } else {
        Color(0xff, 0xff, 0xff, 0xff)
    };
    let mut builder =
        tauri::WebviewWindowBuilder::new(app, PROMPT_WINDOW, WebviewUrl::App("index.html".into()))
            .title("Siphon")
            .inner_size(PROMPT_WIDTH, PROMPT_HEIGHT)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            // A window that is made without focus shows without focus. A later `show()`
            // takes the focus, so Siphon makes the window again for each prompt.
            .focused(false)
            .background_color(background);
    if let Some(monitor) = app.primary_monitor()? {
        let area = monitor.work_area();
        let (x, y) = corner_position(area.position, area.size, monitor.scale_factor());
        builder = builder.position(x, y);
    }
    builder.build()?;
    Ok(())
}

/// Closes the corner window. Nothing happens when it is not open.
pub fn close_prompt(app: &AppHandle) -> tauri::Result<()> {
    match app.get_webview_window(PROMPT_WINDOW) {
        Some(window) => window.destroy(),
        None => Ok(()),
    }
}

/// The logical position of the corner window in the bottom-right corner of a monitor's
/// work area (the screen without the taskbar or the Dock). `position` and `size` are physical.
fn corner_position(
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
) -> (f64, f64) {
    let right = f64::from(position.x) + f64::from(size.width);
    let bottom = f64::from(position.y) + f64::from(size.height);
    (
        right / scale - PROMPT_WIDTH - PROMPT_MARGIN,
        bottom / scale - PROMPT_HEIGHT - PROMPT_MARGIN,
    )
}

/// File extensions that make a copied link on any site worth a prompt: video and
/// playlists, audio, archives and disk images, installers and documents.
const FILE_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "flv", "m3u8", "mp3", "m4a", "aac", "flac",
    "wav", "ogg", "opus", "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "iso", "dmg", "img",
    "exe", "msi", "pkg", "deb", "rpm", "appimage", "apk", "pdf",
];

/// The copied text counts only when it is one http(s) link and nothing else, and the
/// link opens a video page on a known video site, a page on a site from the user's
/// prefetch list (`sites`), or a file with a known extension.
/// Home pages, articles and other pages give no prompt.
pub fn link_in(text: &str, sites: &[String]) -> Option<String> {
    let t = text.trim();
    if t.len() > 4096 || t.contains(char::is_whitespace) {
        return None;
    }
    let url = resolve::validate_url(t).ok()?;
    let is_file = FILE_EXTENSIONS
        .iter()
        .any(|ext| util::path_ends_with(&url, &format!(".{ext}")));
    (is_file || resolve::is_video_page(&url) || resolve::is_listed_site_page(&url, sites))
        .then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_a_single_link() {
        assert_eq!(
            link_in("  https://a.test/v.m3u8 \n", &[]).as_deref(),
            Some("https://a.test/v.m3u8")
        );
        assert!(link_in("see https://a.test/v", &[]).is_none());
        assert!(link_in("hello", &[]).is_none());
        assert!(link_in("ftp://a.test/f", &[]).is_none());
    }

    #[test]
    fn accepts_only_video_pages_and_files() {
        for url in [
            "https://cdn.test/v/master.m3u8?token=1",
            "https://a.test/files/Movie.MP4",
            "https://a.test/setup.exe",
            "https://a.test/archive.tar.gz",
            "https://www.youtube.com/watch?v=abc",
            "https://www.instagram.com/reel/abc/",
        ] {
            assert!(link_in(url, &[]).is_some(), "{url}");
        }
        for url in [
            "https://instagram.com",
            "https://www.youtube.com/",
            "https://github.com/a/b",
            "https://github.com/a/b/blob/main/src/app.ts",
            "https://a.test/article.html",
            "https://a.test/mp4",
        ] {
            assert!(link_in(url, &[]).is_none(), "{url}");
        }
    }

    #[test]
    fn places_the_prompt_in_the_bottom_right_corner() {
        // 1920 × 1080 at 150 %, with a 72 px taskbar at the bottom.
        let (x, y) = corner_position(
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1920, 1008),
            1.5,
        );
        assert_eq!((x, y), (1280.0 - 420.0 - 16.0, 672.0 - 146.0 - 16.0));
        // A work area that does not start at 0 (a taskbar on the left).
        let (x, _) = corner_position(
            PhysicalPosition::new(100, 0),
            PhysicalSize::new(1820, 1080),
            1.0,
        );
        assert_eq!(x, 1920.0 - 420.0 - 16.0);
    }

    #[test]
    fn accepts_pages_on_listed_sites() {
        let sites = ["dood.to".to_string()];
        assert!(link_in("https://dood.to/d/abc", &sites).is_some());
        assert!(link_in("https://dood.to/", &sites).is_none());
        assert!(link_in("https://dood.to/d/abc", &[]).is_none());
    }
}
