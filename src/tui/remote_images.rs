//! Images a document names by `http://` or `https://` URL.
//!
//! Each one is downloaded once, on a thread of its own, into treemd's cache
//! directory, and from there drawn like any local image. Until it arrives,
//! or if it never does, its alt text stands in its place.

use std::collections::HashSet;
use std::hash::Hasher;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Largest image body downloaded.
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

pub(crate) struct RemoteImages {
    /// Where downloads are kept; `None` when the platform has no cache dir.
    dir: Option<PathBuf>,
    /// URLs asked for this session, so a failed one is not tried again.
    requested: HashSet<String>,
    /// Downloads still running.
    pending: usize,
    done_tx: Sender<()>,
    done_rx: Receiver<()>,
}

impl RemoteImages {
    pub(crate) fn new() -> Self {
        Self::with_dir(dirs::cache_dir().map(|d| d.join("treemd").join("images")))
    }

    pub(crate) fn with_dir(dir: Option<PathBuf>) -> Self {
        let (done_tx, done_rx) = channel();
        Self {
            dir,
            requested: HashSet::new(),
            pending: 0,
            done_tx,
            done_rx,
        }
    }

    /// Whether `src` names an image on the web.
    pub(crate) fn is_remote(src: &str) -> bool {
        let lower = src.get(..8).unwrap_or(src).to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://")
    }

    /// The file `url` is downloaded to.
    pub(crate) fn path_for(&self, url: &str) -> Option<PathBuf> {
        let mut hasher = siphasher::sip::SipHasher13::new();
        hasher.write(url.as_bytes());
        Some(self.dir.as_ref()?.join(format!("{:016x}", hasher.finish())))
    }

    /// Start downloading `url`, unless it is on disk or was asked for.
    pub(crate) fn request(&mut self, url: &str) {
        let Some(path) = self.path_for(url) else {
            return;
        };
        if path.is_file() || !self.requested.insert(url.to_string()) {
            return;
        }
        self.pending += 1;
        let url = url.to_string();
        let done = self.done_tx.clone();
        std::thread::spawn(move || {
            // A failure leaves no file, and the alt text stays.
            let _ = download(&url, &path);
            let _ = done.send(());
        });
    }

    /// Whether a download has finished since the last call.
    pub(crate) fn drain(&mut self) -> bool {
        let finished = self.done_rx.try_iter().count();
        self.pending -= finished;
        finished > 0
    }

    pub(crate) fn has_pending(&self) -> bool {
        self.pending > 0
    }
}

/// Download `url` to `path`, writing it in place only once it is complete.
fn download(url: &str, path: &Path) -> Result<(), String> {
    let dir = path.parent().ok_or("no cache directory")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Same limits as fetching a document: no hang, no https-to-http redirect.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .https_only(url.to_ascii_lowercase().starts_with("https://"))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let mut body = response
        .body_mut()
        .with_config()
        .limit(MAX_IMAGE_BYTES)
        .reader()
        .take(MAX_IMAGE_BYTES + 1);
    let written = std::io::copy(&mut body, &mut file).map_err(|e| e.to_string())?;
    if written > MAX_IMAGE_BYTES {
        return Err(format!("{url} exceeds {MAX_IMAGE_BYTES} bytes"));
    }
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_are_remote() {
        assert!(RemoteImages::is_remote("https://example.com/a.png"));
        assert!(RemoteImages::is_remote("HTTP://example.com/a.png"));
        assert!(!RemoteImages::is_remote("docs/a.png"));
        assert!(!RemoteImages::is_remote("file:///etc/a.png"));
        assert!(!RemoteImages::is_remote("http"));
    }

    #[test]
    fn each_url_has_its_own_stable_file() {
        let images = RemoteImages::with_dir(Some(PathBuf::from("/cache")));
        let a = images.path_for("https://example.com/a.png").unwrap();
        let b = images.path_for("https://example.com/b.png").unwrap();
        assert_ne!(a, b);
        assert_eq!(a, images.path_for("https://example.com/a.png").unwrap());
        assert!(a.starts_with("/cache"));
        assert!(
            RemoteImages::with_dir(None)
                .path_for("https://x/a.png")
                .is_none()
        );
    }

    #[test]
    fn an_image_already_on_disk_is_not_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        let mut images = RemoteImages::with_dir(Some(dir.path().to_path_buf()));
        let url = "https://example.invalid/a.png";
        std::fs::write(images.path_for(url).unwrap(), b"png").unwrap();
        images.request(url);
        assert!(!images.has_pending());
    }
}
