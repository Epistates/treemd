//! Opt-in image downloads. Only completed files enter the normal image pipeline.
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};
use tempfile::NamedTempFile;

const PARALLEL: usize = 2;
const MAX_URLS: usize = 64;
const MAX_IMAGE: u64 = 20 * 1024 * 1024;
const MAX_CACHE: u64 = 64 * 1024 * 1024;

pub(super) fn is_url(src: &str) -> bool {
    src.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })
}

type Completed = (String, Option<(NamedTempFile, u64)>);
type Fetch = fn(&str) -> Option<(NamedTempFile, u64)>;

pub(super) struct Downloads {
    files: HashMap<String, Option<NamedTempFile>>,
    queue: VecDeque<String>,
    running: usize,
    bytes: u64,
    sender: Sender<Completed>,
    receiver: Receiver<Completed>,
    fetch: Fetch,
}

impl Default for Downloads {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            files: HashMap::new(),
            queue: VecDeque::new(),
            running: 0,
            bytes: 0,
            sender,
            receiver,
            fetch: download,
        }
    }
}

impl Downloads {
    #[cfg(test)]
    pub(super) fn fixture() -> Self {
        Self {
            fetch: |url| {
                if url.ends_with("missing") {
                    return None;
                }
                let mut bytes = std::io::Cursor::new(Vec::new());
                image::RgbaImage::new(4, 4)
                    .write_to(&mut bytes, image::ImageFormat::Png)
                    .unwrap();
                let response =
                    ureq::http::Response::new(ureq::Body::builder().data(bytes.into_inner()));
                save_response(url, response)
            },
            ..Default::default()
        }
    }

    pub(super) fn request(&mut self, url: &str) {
        if !is_url(url)
            || (!cfg!(all(feature = "mermaid", unix)) && svg_url(url))
            || url.len() > 8192
            || self.files.len() >= MAX_URLS
            || self.files.contains_key(url)
        {
            return;
        }
        // Remember failures too, so a redraw never retries a failed request.
        self.files.insert(url.to_owned(), None);
        self.queue.push_back(url.to_owned());
        self.start();
    }

    fn start(&mut self) {
        while self.running < PARALLEL {
            let Some(url) = self.queue.pop_front() else {
                break;
            };
            let tx = self.sender.clone();
            let fetch = self.fetch;
            if std::thread::Builder::new()
                .name("treemd-image-fetch".into())
                .spawn(move || {
                    let result = super::tty::catch_isolated(|| fetch(&url)).ok().flatten();
                    let _ = tx.send((url, result));
                })
                .is_ok()
            {
                self.running += 1;
            }
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.running > 0
    }

    pub(super) fn path(&self, url: &str) -> Option<PathBuf> {
        Some(self.files.get(url)?.as_ref()?.path().to_path_buf())
    }

    pub(super) fn drain(&mut self) -> bool {
        let mut changed = false;
        while let Ok((url, result)) = self.receiver.try_recv() {
            self.running -= 1;
            if let Some((file, size)) = result
                && size <= MAX_CACHE - self.bytes
            {
                self.bytes += size;
                self.files.insert(url, Some(file));
                changed = true;
            }
        }
        self.start();
        changed
    }
}

fn svg_url(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .ends_with(".svg")
}

fn download(url: &str) -> Option<(NamedTempFile, u64)> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .https_only(
            url.get(..8)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://")),
        )
        .build()
        .into();
    save_response(url, agent.get(url).call().ok()?)
}

fn save_response(
    url: &str,
    mut response: ureq::http::Response<ureq::Body>,
) -> Option<(NamedTempFile, u64)> {
    if !response.status().is_success() {
        return None;
    }
    let svg = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("image/svg+xml")
        })
        || svg_url(url);
    if svg && !cfg!(all(feature = "mermaid", unix)) {
        return None;
    }
    let limit = if svg {
        super::image_cache::MAX_SVG_BYTES
    } else {
        MAX_IMAGE
    };
    let reader = response.body_mut().with_config().limit(limit).reader();
    save(reader, svg, limit)
}

fn save(reader: impl Read, svg: bool, limit: u64) -> Option<(NamedTempFile, u64)> {
    let mut file = tempfile::Builder::new()
        .suffix(if svg { ".svg" } else { ".img" })
        .tempfile()
        .ok()?;
    // Apply a second bound to decoded bytes, including compressed responses.
    let size = std::io::copy(&mut reader.take(limit + 1), &mut file).ok()?;
    if size == 0 || size > limit {
        return None;
    }
    file.flush().ok()?;
    Some((file, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_are_remote() {
        assert!(is_url("https://example.invalid/a.png"));
        assert!(is_url("HTTP://example.invalid/a.png"));
        assert!(!is_url("docs/a.png"));
        assert!(!is_url("file:///etc/a.png"));
        assert!(!is_url("http"));
    }

    #[test]
    fn response_status_and_media_type_are_checked_without_network_access() {
        let response = |status| {
            ureq::http::Response::builder()
                .status(status)
                .header("Content-Type", "image/svg+xml; charset=utf-8")
                .body(ureq::Body::builder().data("<svg/>"))
                .unwrap()
        };
        let url = "https://example.invalid/badge";
        assert!(save_response(url, response(404u16)).is_none());
        let result = save_response(url, response(200u16));
        if cfg!(all(feature = "mermaid", unix)) {
            assert_eq!(result.unwrap().0.path().extension().unwrap(), "svg");
        } else {
            assert!(result.is_none());
        }
    }

    #[test]
    fn requests_are_bounded_and_deduplicated_without_network_access() {
        let mut cache = Downloads {
            fetch: |_| save(&b"image"[..], false, 5),
            ..Default::default()
        };
        for n in 0..100 {
            let url = format!("https://example.invalid/{n}");
            cache.request(&url);
            cache.request(&url);
        }
        assert_eq!(cache.running, PARALLEL);
        assert_eq!(cache.queue.len(), MAX_URLS - PARALLEL);
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while cache.pending() {
            cache.drain();
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(cache.bytes, MAX_URLS as u64 * 5);
        let path = cache.path("https://example.invalid/0").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"image");
        drop(cache);
        assert!(!path.exists());
        assert!(save(&b"too long"[..], false, 4).is_none());
    }
}
