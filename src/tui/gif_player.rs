//! One decoder per open viewer. The UI requests one frame ahead and never
//! waits for decompression, compositing, hashing or terminal encoding.
use super::image_cache::StreamingGif;
use ratatui::layout::Size;
use ratatui_image::{
    FilterType, Resize, ResizeEncodeRender, picker::Picker, protocol::StatefulProtocol,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

/// Zoom into the original canvas before scaling to the terminal. The small
/// thumbnail is only for the gallery rail.
pub(super) fn zoom_frame(image: image::DynamicImage, zoom: u16) -> image::DynamicImage {
    if zoom == 0 {
        return image;
    }
    let width = (image.width() >> zoom).max(1);
    let height = (image.height() >> zoom).max(1);
    image.crop_imm(
        (image.width() - width) / 2,
        (image.height() - height) / 2,
        width,
        height,
    )
}

struct Request {
    index: usize,
    size: Size,
    cancelled: Arc<AtomicBool>,
    result: mpsc::Sender<StatefulProtocol>,
}

struct Pending {
    index: usize,
    size: Size,
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<StatefulProtocol>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub(super) struct GifPlayer {
    requests: mpsc::SyncSender<Request>,
    pending: Option<Pending>,
}

impl GifPlayer {
    pub fn new(mut stream: StreamingGif, picker: Picker, zoom: u16) -> Self {
        let (requests, rx) = mpsc::sync_channel::<Request>(1);
        std::thread::spawn(move || {
            let _ = super::tty::catch_isolated(|| {
                for job in rx {
                    if job.cancelled.load(Ordering::Relaxed) {
                        continue;
                    }
                    let Ok(Some(image)) = stream.frame_at(job.index, &job.cancelled) else {
                        continue;
                    };
                    if job.cancelled.load(Ordering::Relaxed) {
                        continue;
                    }
                    let mut protocol = picker.new_resize_protocol(zoom_frame(image, zoom));
                    let resize = Resize::Scale(Some(FilterType::Triangle));
                    if let Some(size) = protocol.needs_resize(&resize, job.size) {
                        protocol.resize_encode(&resize, size);
                    }
                    if let Some(Ok(())) = protocol.last_encoding_result() {
                        let _ = job.result.send(protocol);
                    }
                }
            });
        });
        Self {
            requests,
            pending: None,
        }
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// A seek or resize supersedes the old reply, even if it has already arrived.
    /// If rapid input filled the single slot, retry on the next event-loop tick.
    pub fn poll(
        &mut self,
        index: usize,
        size: Size,
        due: bool,
    ) -> Result<Option<StatefulProtocol>, ()> {
        if let Some(pending) = &self.pending
            && (pending.index, pending.size) == (index, size)
        {
            if !due {
                return Ok(None);
            }
            return match pending.result.try_recv() {
                Ok(protocol) => {
                    self.pending = None;
                    Ok(Some(protocol))
                }
                Err(mpsc::TryRecvError::Empty) => Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => Err(()),
            };
        }
        self.pending = None;
        let (tx, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let request = Request {
            index,
            size,
            cancelled: cancelled.clone(),
            result: tx,
        };
        match self.requests.try_send(request) {
            Ok(()) => {
                self.pending = Some(Pending {
                    index,
                    size,
                    cancelled,
                    result,
                })
            }
            Err(mpsc::TrySendError::Full(_)) => {}
            Err(mpsc::TrySendError::Disconnected(_)) => return Err(()),
        }
        Ok(None)
    }
}
