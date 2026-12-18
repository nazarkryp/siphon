//! Siphon's own updates from App Center: check the feed, download, verify, install.
//! `Core` keeps the found update and restarts the app. The feed URL and the public key are in
//! `tauri.conf.json` (`plugins.updater`).

use tauri::AppHandle;
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::model::AppUpdate;

/// A progress event at most once per this many bytes when the server sends no size.
const PROGRESS_STEP_UNKNOWN: u64 = 1024 * 1024;

/// Asks the update server for a release newer than the running app.
pub async fn check(app: &AppHandle) -> Result<Option<Update>, String> {
    let updater = app.updater().map_err(|e| setup_error(&e))?;
    updater.check().await.map_err(|e| check_error(&e))
}

/// Downloads the update file. `on_progress` gets the received bytes and the total size.
pub async fn download(
    update: &Update,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, String> {
    let mut downloaded = 0u64;
    let mut sent = None;
    update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                if should_report(sent, downloaded, total) {
                    sent = Some(downloaded);
                    on_progress(downloaded, total);
                }
            },
            || {},
        )
        .await
        .map_err(|e| download_error(&e))
}

/// Checks the signature of the downloaded file against the public key of the app.
pub fn verify(update: &Update, bytes: &[u8]) -> Result<(), String> {
    update.verify(bytes).map_err(|e| verify_error(&e))
}

/// Replaces the installed app. On Windows the installer starts and Siphon quits at once.
pub fn install(update: &Update, bytes: &[u8]) -> Result<(), String> {
    update
        .install(bytes)
        .map_err(|e| format!("Siphon could not install the update: {e}."))
}

pub fn view(update: &Update) -> AppUpdate {
    AppUpdate {
        version: update.version.clone(),
        notes: update
            .body
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(String::from),
    }
}

/// True when the UI should get a progress event: the first chunk, each whole percent, and the
/// last chunk. Without a total size, once per `PROGRESS_STEP_UNKNOWN` bytes.
fn should_report(sent: Option<u64>, downloaded: u64, total: Option<u64>) -> bool {
    let Some(sent) = sent else {
        return true;
    };
    match total.filter(|&t| t > 0) {
        Some(total) => downloaded >= total || downloaded * 100 / total > sent * 100 / total,
        None => downloaded - sent >= PROGRESS_STEP_UNKNOWN,
    }
}

fn setup_error(e: &Error) -> String {
    format!("The updater is not set up in this build: {e}.")
}

fn check_error(e: &Error) -> String {
    match e {
        Error::Reqwest(_) | Error::Network(_) => {
            "Siphon could not reach the update server. Check the internet connection, then try again."
                .into()
        }
        Error::ReleaseNotFound | Error::Serialization(_) => {
            "The update server sent an answer that Siphon cannot read. Try again later.".into()
        }
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => {
            "The new release has no build for this computer yet. Try again later.".into()
        }
        e => format!("Siphon could not check for updates: {e}."),
    }
}

fn download_error(e: &Error) -> String {
    match e {
        Error::Reqwest(_) | Error::Network(_) => {
            "The update download stopped. Check the internet connection, then try again.".into()
        }
        e => format!("Siphon could not download the update: {e}."),
    }
}

fn verify_error(e: &Error) -> String {
    format!(
        "The update file has no valid signature, so Siphon did not install it. Nothing changed. ({e})"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_first_chunk() {
        assert!(should_report(None, 10, Some(1000)));
        assert!(should_report(None, 10, None));
    }

    #[test]
    fn reports_once_per_percent() {
        assert!(!should_report(Some(10), 15, Some(1000)));
        assert!(should_report(Some(15), 20, Some(1000)));
        assert!(!should_report(Some(20), 29, Some(1000)));
    }

    #[test]
    fn reports_the_last_chunk() {
        assert!(should_report(Some(995), 1000, Some(1000)));
        // A server that sends more than it announced.
        assert!(should_report(Some(1000), 1010, Some(1000)));
    }

    #[test]
    fn reports_by_size_without_a_total() {
        assert!(!should_report(Some(0), PROGRESS_STEP_UNKNOWN - 1, None));
        assert!(should_report(Some(0), PROGRESS_STEP_UNKNOWN, None));
        assert!(!should_report(Some(0), 10, Some(0)));
    }
}
