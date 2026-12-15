pub mod freedesktop;
mod temp;

use log::warn;
use std::error::Error;
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;

use crate::backend::{Notifier, initialize_notifier};

/// duration to wait for the desktop notification daemon via DBus.
const TIMEOUT: Duration = Duration::from_secs(5);

pub const NO_NOTIFY_ARG: &str = "--nonotify";

pub struct Notification<'a> {
    pub summary: &'static str,
    pub body: String,
    pub error: bool,
    pub file: Option<PathBuf>,
    pub png: Option<&'a [u8]>,
}

pub enum Notice<'a> {
    Saved(PathBuf),
    /// Contains `Some(PathBuf)`
    /// if the copied image was also saved to disk,
    /// otherwise the PNG itself, previewed if notif daemon can show it.
    Copied(Option<PathBuf>, Option<&'a [u8]>),
    WebpTooBig,
    SaveFailed(String),
    CopyFailed(String),
    Pinned {
        copy: String,
        close: String,
        big: bool,
    },
    PinFailed(String),
    StdoutFailed(String),
    Failed(String),
    TextCopied(String),
    TextInPrimary(String),
    NoText,
    TextFailed(String),
    TextCopyFailed(String),
    ColorCopied(String, String),
    ColorInPrimary(String, String),
}

impl<'a> Notice<'a> {
    pub fn spec(self) -> Notification<'a> {
        let mut png = None;
        let (summary, body, error, file) = match self {
            Notice::Saved(path) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_SAVED),
                path.display().to_string(),
                false,
                Some(path),
            ),
            Notice::Copied(Some(path), _) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_COPIED),
                crate::i18n::format_message(
                    crate::i18n::tr(crate::i18n::keys::NOTICE_ALSO_SAVED),
                    &[("path", &path.display().to_string())],
                ),
                false,
                Some(path),
            ),
            Notice::Copied(None, shot) => {
                png = shot;
                (
                    crate::i18n::tr(crate::i18n::keys::NOTICE_COPIED),
                    String::new(),
                    false,
                    None,
                )
            }
            Notice::WebpTooBig => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_PNG_SAVED),
                crate::i18n::tr(crate::i18n::keys::NOTICE_WEBP_SIZE).into(),
                false,
                None,
            ),
            Notice::SaveFailed(e) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_SAVE_FAILED),
                e,
                true,
                None,
            ),
            Notice::CopyFailed(e) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_COPY_FAILED),
                e,
                true,
                None,
            ),
            Notice::Pinned { copy, close, big } => {
                let mut body = format!(
                    "{}\n{}\n{}",
                    crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_ZOOM),
                    crate::i18n::format_message(
                        crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_CONTROLS),
                        &[("copy", &copy), ("close", &close)]
                    ),
                    crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_FOCUS),
                );
                if big {
                    body.push_str(crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_OVERSIZED));
                }
                (
                    crate::i18n::tr(crate::i18n::keys::NOTICE_PINNED),
                    body,
                    false,
                    None,
                )
            }
            Notice::PinFailed(e) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_FAILED),
                e,
                true,
                None,
            ),
            Notice::StdoutFailed(e) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_STDOUT_FAILED),
                e,
                true,
                None,
            ),
            Notice::Failed(e) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_CAPTURE_FAILED),
                e,
                true,
                None,
            ),
            Notice::TextCopied(text) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_TEXT_COPIED),
                preview(&text),
                false,
                None,
            ),
            Notice::TextInPrimary(text) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_TEXT_PRIMARY),
                preview(&text),
                false,
                None,
            ),
            Notice::NoText => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_NO_TEXT),
                String::new(),
                false,
                None,
            ),
            Notice::TextFailed(e) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_TEXT_FAILED),
                e,
                true,
                None,
            ),
            Notice::TextCopyFailed(e) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_TEXT_COPY_FAILED),
                e,
                true,
                None,
            ),
            Notice::ColorCopied(hex, rgb) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_COLOR_COPIED),
                format!("{hex} · rgb({rgb})"),
                false,
                None,
            ),
            Notice::ColorInPrimary(hex, rgb) => (
                crate::i18n::tr(crate::i18n::keys::NOTICE_COLOR_PRIMARY),
                format!("{hex} · rgb({rgb})"),
                false,
                None,
            ),
        };
        Notification {
            summary,
            body,
            error,
            file,
            png,
        }
    }
}

fn preview(text: &str) -> String {
    const MAX: usize = 200;
    match text.char_indices().nth(MAX) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

pub struct StderrNotifier;

#[async_trait]
impl Notifier for StderrNotifier {
    async fn notify(&self, n: &Notification<'_>) -> Result<(), Box<dyn Error + Send + Sync>> {
        eprintln!("{}: {}", n.summary, n.body);
        Ok(())
    }
}

pub async fn send(notice: Notice<'_>) {
    if !crate::config::get().notifications.enabled {
        return;
    }
    let n = notice.spec();
    let sent = tokio::time::timeout(TIMEOUT, initialize_notifier().notify(&n)).await;
    let reason = match sent {
        Ok(Ok(())) => return,
        Ok(Err(e)) => e.to_string(),
        Err(_) => "timed out".to_string(),
    };
    warn!("notification failed: {reason}");
    let _ = StderrNotifier.notify(&n).await;
}

/// Dispatches notifications synchronously for non Tokio worker processes
/// Panics if invoked inside an active Tokio context. Avoids `zbus::block_on` to prevent
/// spawning per-core threads.
pub fn send_blocking(notice: Notice<'_>) {
    if !crate::config::get().notifications.enabled {
        return;
    }
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt.block_on(send(notice)),
        Err(_) => {
            let n = notice.spec();
            eprintln!("{}: {}", n.summary, n.body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(big: bool) -> Notification<'static> {
        Notice::Pinned {
            copy: "Ctrl+C".into(),
            close: "Escape".into(),
            big,
        }
        .spec()
    }

    #[test]
    fn pinned_lists_the_controls() {
        let n = pinned(false);
        assert_eq!(n.summary, crate::i18n::tr(crate::i18n::keys::NOTICE_PINNED));
        assert!(!n.error && n.file.is_none() && n.png.is_none());
        assert_eq!(
            n.body,
            format!(
                "{}\n{}\n{}",
                crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_ZOOM),
                crate::i18n::format_message(
                    crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_CONTROLS),
                    &[("copy", "Ctrl+C"), ("close", "Escape")]
                ),
                crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_FOCUS)
            )
        );
    }

    #[test]
    fn pinned_warns_when_bigger_than_the_screen() {
        let n = pinned(true);
        assert!(n.body.starts_with(&pinned(false).body));
        assert!(
            n.body
                .ends_with(crate::i18n::tr(crate::i18n::keys::NOTICE_PIN_OVERSIZED))
        );
    }
}
