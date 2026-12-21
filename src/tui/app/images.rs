//! Inline images, mermaid diagrams, and the image viewer.

use super::*;
use ratatui_image::picker::Picker;
use std::sync::mpsc;

/// Modal image viewer state.
#[derive(Default)]
pub struct ImageModalState {
    pub path: Option<std::path::PathBuf>,
    pub(crate) state: Option<AsyncProtocol>,
    player: Option<crate::tui::gif_player::GifPlayer>,
    loading: Option<mpsc::Receiver<ViewerUpdate>>,
    animated_only: bool,
    pending_steps: isize,
    /// One entry per frame; a still image has one, of zero.
    pub frame_delays_ms: Vec<u32>,
    pub frame_index: usize,
    pub last_rendered_frame: Option<usize>,
    pub last_frame_update: Option<Instant>,
    next_frame: Option<(usize, Instant)>,
    pub animation_paused: bool,
}

enum ViewerUpdate {
    First(
        Box<ratatui_image::protocol::StatefulProtocol>,
        Option<crate::tui::gif_player::GifPlayer>,
        Vec<u32>,
    ),
    Timing(Vec<u32>),
}

struct ViewerRequest {
    path: PathBuf,
    picker: Picker,
    zoom: u16,
    animated_only: bool,
    reply: mpsc::SyncSender<ViewerUpdate>,
}

impl ViewerRequest {
    fn run(self) -> Option<()> {
        use crate::tui::{
            gif_player::{GifPlayer, zoom_frame},
            image_cache::ImageCache,
        };
        let mut timing = ImageCache::gif_delays(&self.path)
            .ok()
            .into_iter()
            .flatten();
        // Two headers distinguish animations from stills. Never wait for the
        // trailer before handing the first canvas to the renderer.
        let delays: Vec<_> = timing.by_ref().take(2).collect();
        let (image, player, delays) = if delays.len() == 2 {
            let (stream, first) = StreamingGif::open(&self.path).ok()?;
            let player = GifPlayer::new(stream, self.picker.clone(), self.zoom);
            (first, Some(player), delays)
        } else if self.animated_only {
            return None;
        } else {
            (
                ImageCache::extract_first_frame(&self.path).ok()?,
                None,
                vec![0],
            )
        };
        let protocol = self
            .picker
            .new_resize_protocol(zoom_frame(image, self.zoom));
        let animated = player.is_some();
        self.reply
            .send(ViewerUpdate::First(Box::new(protocol), player, delays))
            .ok()?;
        if animated {
            // Bounded handoff. Dropping the receiver interrupts a long scan.
            loop {
                let batch: Vec<_> = timing.by_ref().take(128).collect();
                if batch.is_empty() {
                    break;
                }
                self.reply.send(ViewerUpdate::Timing(batch)).ok()?;
            }
        }
        Some(())
    }
}

/// One startup worker shared by the gallery and the viewer. Superseded
/// selections are discarded before opening another file.
#[derive(Default)]
pub(super) struct ViewerLoader(Option<mpsc::Sender<ViewerRequest>>);

impl ViewerLoader {
    fn open(
        &mut self,
        path: PathBuf,
        picker: &Picker,
        zoom: u16,
        animated_only: bool,
    ) -> ImageModalState {
        let requests = self.0.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<ViewerRequest>();
            std::thread::spawn(move || {
                for request in rx.iter() {
                    let latest = rx.try_iter().last().unwrap_or(request);
                    let _ = crate::tui::tty::catch_isolated(|| latest.run());
                }
            });
            tx
        });
        let (reply, loading) = mpsc::sync_channel(1);
        let _ = requests.send(ViewerRequest {
            path: path.clone(),
            picker: picker.clone(),
            zoom,
            animated_only,
            reply,
        });
        ImageModalState {
            path: Some(path),
            loading: Some(loading),
            animated_only,
            ..Default::default()
        }
    }
}

impl ImageModalState {
    pub(crate) fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    fn poll_load(&mut self, worker: &ImageWorker) -> bool {
        let Some(rx) = &self.loading else {
            return false;
        };
        let mut changed = false;
        for _ in 0..4 {
            match rx.try_recv() {
                Ok(ViewerUpdate::First(protocol, player, delays)) => {
                    self.state = Some(worker.wrap(*protocol));
                    self.player = player;
                    self.frame_delays_ms = delays;
                    self.last_rendered_frame = Some(0);
                    changed = true;
                }
                Ok(ViewerUpdate::Timing(batch)) => self.frame_delays_ms.extend(batch),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.loading = None;
                    if !self.frame_delays_ms.is_empty() {
                        self.frame_index = (self.frame_index as isize)
                            .saturating_add(self.pending_steps)
                            .rem_euclid(self.frame_delays_ms.len() as isize)
                            as usize;
                    }
                    self.pending_steps = 0;
                    return true;
                }
            }
        }
        changed
    }

    fn step(&mut self, direction: isize) {
        self.animation_paused = true;
        self.next_frame = None;
        let requested = (self.frame_index as isize).saturating_add(direction);
        // Step immediately within the known prefix. Wrapping backwards from
        // frame zero needs the final count, so remember those keys.
        if self.is_loading()
            && (self.pending_steps != 0
                || !(0..self.frame_delays_ms.len() as isize).contains(&requested))
        {
            self.pending_steps = self.pending_steps.saturating_add(direction);
        } else if !self.frame_delays_ms.is_empty() {
            self.frame_index = requested.rem_euclid(self.frame_delays_ms.len() as isize) as usize;
        }
    }
}

#[derive(Default)]
pub(crate) struct GalleryPreview {
    key: Option<(PathBuf, FileStamp, u16)>,
    pub(crate) viewer: ImageModalState,
}

/// Keep the GIF clock independent of render time. When an encode runs
/// late, composite intervening deltas but encode only the next visible frame.
/// Bound catch-up after a long suspend or a very slow terminal.
fn next_gif_frame(delays: &[u32], index: usize, start: Instant, now: Instant) -> (usize, Instant) {
    let delay = |i: usize| Duration::from_millis(delays[i].into());
    let mut deadline = start + delay(index);
    let mut next = (index + 1) % delays.len();
    for _ in 0..8 {
        if deadline + delay(next) > now {
            return (next, deadline);
        }
        deadline += delay(next);
        next = (next + 1) % delays.len();
    }
    (next, deadline.max(now))
}

impl App {
    /// Initialize graphics protocol picker with stdio protocol detection.
    ///
    /// Ratatui-image's stdio query is authoritative because terminal environment
    /// variables can be stale in tmux or remote sessions. Environment hints are
    /// only used when the query returns no capabilities at all.
    pub(super) fn init_picker() -> Option<ratatui_image::picker::Picker> {
        use ratatui_image::picker::Picker;

        // Before any picker is made: in tmux, every one of them, halfblocks
        // included, turns the pane's passthrough on.
        crate::tui::tty::remember_tmux_passthrough();

        // ratatui-image 11 reads the probe's answer on a thread it leaves
        // blocked on stdin when the terminal never answers, and from then on
        // that thread swallows every key, `q` included. Ask first with a
        // query crossterm times out without leaving a reader behind, and
        // keeps any keys it reads for the event loop. Fixed upstream in
        // ratatui-image 12, which polls instead.
        let cursor_available = crossterm::cursor::position().is_ok();
        // Inside tmux that answer comes from tmux itself. The probe goes on
        // to the terminal tmux runs in, and a session with none attached (a
        // script, a detached session) never answers, with the same result.
        if Self::tmux_session_detached() {
            return Some(Picker::halfblocks());
        }

        // Compressed transmission: through tmux, sending the image is what
        // takes the time, and diagrams (flat colour) shrink tens of times.
        let options = ratatui_image::picker::cap_parser::QueryStdioOptions {
            kitty_compression: true,
            ..Default::default()
        };
        let mut picker = if !cursor_available {
            Picker::halfblocks()
        } else {
            match Picker::from_query_stdio_with_options(options) {
                Ok(picker) => {
                    let font_size = picker.font_size();
                    // Reject malformed or implausible terminal responses before
                    // they can become enormous image allocations.
                    if font_size.width < 4
                        || font_size.height < 4
                        || font_size.width > 128
                        || font_size.height > 256
                    {
                        Picker::halfblocks()
                    } else {
                        picker
                    }
                }
                Err(_) => Picker::halfblocks(),
            }
        };

        // iTerm2 3.6 answers the Kitty capability probe, but its Kitty
        // implementation is not compatible with ratatui-image's Unicode
        // placeholder renderer. ratatui-image's own compatibility matrix
        // specifies the iTerm2 protocol for iTerm, so prefer it over the
        // otherwise-authoritative probe result.
        //
        // Not inside a multiplexer, though: LC_TERMINAL survives ssh and
        // lingers in a tmux environment attached later from a different
        // terminal, and there the probe is what knows. Where the probe got
        // no answer, ratatui-image already falls back from the environment,
        // and keeps halfblocks when it cannot learn the font size, which is
        // what a protocol needs to place an image in its cells; guessing a
        // protocol here on top of that drew images outside them.
        if Self::is_iterm2_terminal() && !Self::in_multiplexer(Some(&picker)) {
            picker.set_protocol_type(ratatui_image::picker::ProtocolType::Iterm2);
        }

        Some(picker)
    }

    /// Whether this is a tmux session no terminal is attached to.
    pub(super) fn tmux_session_detached() -> bool {
        if std::env::var_os("TMUX").is_none() {
            return false;
        }
        std::process::Command::new("tmux")
            .args(["display-message", "-p", "#{session_attached}"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .is_ok_and(|output| output.status.success() && output.stdout.trim_ascii() == b"0")
    }

    pub(super) fn is_iterm2_terminal() -> bool {
        let term_program = std::env::var("TERM_PROGRAM").ok();
        let lc_terminal = std::env::var("LC_TERMINAL").ok();
        Self::is_iterm2_environment(term_program.as_deref(), lc_terminal.as_deref())
    }

    /// Whether treemd is running inside tmux, zellij or screen, where escape
    /// sequences are passed through, rewritten or dropped depending on how
    /// the multiplexer is configured.
    pub(super) fn in_multiplexer(picker: Option<&ratatui_image::picker::Picker>) -> bool {
        Self::is_multiplexer_environment(
            picker.is_some_and(ratatui_image::picker::Picker::tmux_detected),
            |name| std::env::var_os(name).is_some_and(|value| !value.is_empty()),
        )
    }

    pub(super) fn is_multiplexer_environment(
        tmux_detected: bool,
        is_set: impl Fn(&str) -> bool,
    ) -> bool {
        tmux_detected || ["TMUX", "ZELLIJ", "STY"].into_iter().any(is_set)
    }

    pub(super) fn is_iterm2_environment(
        term_program: Option<&str>,
        lc_terminal: Option<&str>,
    ) -> bool {
        term_program == Some("iTerm.app") || lc_terminal == Some("iTerm2")
    }

    /// Populate the image protocol cache from indexed interactive elements.
    ///
    /// Queues any new images to be decoded on the image worker, keeping
    /// previously cached images so navigation back and forth doesn't
    /// re-decode. Decoded images arrive in [`Self::process_image_results`].
    /// Bounded by `IMAGE_CACHE_LIMIT`; least-recently-used entries are evicted.
    pub fn populate_image_cache(&mut self) {
        if self.picker.is_none() || !self.images_enabled {
            return;
        }

        // Unique image paths, in the order the section shows them.
        let mut seen = HashSet::new();
        let paths: Vec<PathBuf> = self
            .interactive_state
            .elements
            .iter()
            .filter_map(|elem| match &elem.element_type {
                ElementType::Image { src, .. } => self.resolve_image_path(src).ok(),
                _ => None,
            })
            .filter(|path| seen.insert(path.clone()))
            .collect();

        // Queued decodes for the section left behind are not wanted any
        // more; skipped, they leave the worker to this section's images.
        let section: HashSet<PathBuf> = paths.iter().cloned().collect();
        if section != self.image_section {
            if let Some(worker) = &self.image_worker {
                worker.supersede_decodes();
            }
            self.image_section = section;
        }

        for path in paths {
            self.request_image(path);
        }
    }

    /// Make sure `path` is cached as the file now on disk, or on its way.
    pub(super) fn request_image(&mut self, path: PathBuf) {
        let stamp = file_stamp(&path);
        if self.image_failures.get(&path) == Some(&stamp)
            || self.image_decoding.get(&path) == Some(&stamp)
        {
            return;
        }
        // Touch existing entries so index 0 remains the least recently used.
        if self.image_stamps.get(&path) == Some(&stamp)
            && let Some(protocol) = self.image_protocol_cache.shift_remove(&path)
        {
            self.image_protocol_cache.insert(path, protocol);
            return;
        }
        if let Some(worker) = &self.image_worker {
            worker.request_decode(path.clone(), stamp);
            self.image_decoding.insert(path, stamp);
        }
    }

    /// Cache an image the worker decoded, or note why it was not.
    pub(super) fn receive_decoded_image(&mut self, decoded: DecodedStill) {
        const IMAGE_CACHE_LIMIT: usize = 32;

        let DecodedStill {
            path,
            stamp,
            image,
            thumbnail,
        } = decoded;
        // Asked for again since, for a newer file; that answer is to come.
        if self.image_decoding.get(&path) != Some(&stamp) {
            return;
        }
        self.image_decoding.remove(&path);

        let image = match image {
            // Skipped for a section that was left. Ask again if this one
            // shows it too.
            None => {
                if self.image_section.contains(&path) {
                    self.request_image(path);
                }
                return;
            }
            Some(Err(_)) => {
                self.thumbnails.remove(&path);
                self.image_failures.insert(path, stamp);
                // It is not going to be drawn, so its rows are given back.
                self.pictures_stale = true;
                return;
            }
            Some(Ok(image)) => image,
        };
        self.image_failures.remove(&path);
        let (Some(picker), Some(worker)) = (self.picker.as_mut(), &self.image_worker) else {
            return;
        };
        let protocol = worker.wrap(picker.new_resize_protocol(image));
        self.image_protocol_cache.shift_remove(&path);
        self.image_protocol_cache.insert(path.clone(), protocol);
        if let Some(thumb) = thumbnail {
            self.thumbnails.insert(path.clone(), thumb);
        }
        self.image_stamps.insert(path, stamp);

        // Evict the least recently used entry when over capacity, but never
        // one this section shows. The oldest entry used to go whatever it
        // was, so a section with more than the limit evicted its own first
        // images as it decoded the last, and they were never drawn.
        while self.image_protocol_cache.len() > IMAGE_CACHE_LIMIT {
            let Some(oldest) = self
                .image_protocol_cache
                .keys()
                .position(|cached| !self.image_section.contains(cached))
            else {
                break;
            };
            if let Some((evicted, _)) = self.image_protocol_cache.shift_remove_index(oldest) {
                self.thumbnails.remove(&evicted);
                self.image_stamps.remove(&evicted);
            }
        }
    }

    pub(crate) fn image_modal_frame_count(&self) -> usize {
        self.image_modal.frame_delays_ms.len()
    }

    /// Render a mermaid diagram and cache the result as a StatefulProtocol.
    /// Returns true if a cached protocol is available (either fresh or from prior render).
    #[cfg(all(feature = "mermaid", unix))]
    pub fn render_mermaid_if_needed(&mut self, source: &str, width: u16) -> bool {
        let hash = Self::mermaid_source_hash(source);

        // Use picker's actual font width for accurate pixel calculation
        let font_width = self.picker.as_ref().map_or(8u16, |p| {
            let font_size = p.font_size();
            if font_size.width < 1 {
                8
            } else {
                font_size.width
            }
        });
        let target_px = (width as u32) * (font_width as u32);

        // Clear caches on render width or theme change (re-rasterize)
        let dark = !self.current_theme.is_light();
        if target_px != self.mermaid_last_render_width || dark != self.mermaid_last_dark {
            self.mermaid_protocol_cache.clear();
            self.mermaid_render_errors.clear();
            // Anything still queued belongs to the previous width/theme.
            // Results carry the generation, so one arriving late cannot
            // remove the new request's pending marker or enter the cache.
            self.mermaid_pending.clear();
            self.mermaid_placeholder_rows.clear();
            self.mermaid_generation = self.mermaid_generation.wrapping_add(1);
            // The rows measured at the old width are gone with it.
            self.pictures_stale = true;
            self.mermaid_last_render_width = target_px;
            self.mermaid_last_dark = dark;
        }

        // Already cached (success or failure)
        if self.mermaid_protocol_cache.contains_key(&hash) {
            return true;
        }
        let Some(picker) = self.picker.as_ref() else {
            return false;
        };
        if self.mermaid_render_errors.contains_key(&hash)
            || self.mermaid_pending.contains(&hash)
            || self.image_worker.is_none()
        {
            return false;
        }

        // Laid out and encoded on the worker; the frame shows a placeholder
        // until process_mermaid_results picks the diagram up.
        self.mermaid_worker
            .get_or_insert_with(crate::tui::mermaid::MermaidWorker::new)
            .request(crate::tui::mermaid::MermaidRequest {
                hash,
                generation: self.mermaid_generation,
                source,
                width: target_px,
                max_rows: self.content_viewport_height,
                dark,
                picker,
            });
        self.mermaid_pending.insert(hash);
        false
    }

    /// Take in diagrams the worker has finished. Returns whether any arrived,
    /// so the frame is redrawn with them.
    #[cfg(all(feature = "mermaid", unix))]
    pub(super) fn process_mermaid_results(&mut self) -> bool {
        let Some(results) = self.mermaid_worker.as_ref().map(|w| w.drain()) else {
            return false;
        };
        let mut changed = false;

        for result in results {
            changed |= self.accept_mermaid_result(result);
        }
        changed
    }

    /// Take one finished diagram if it still belongs to the current
    /// width/theme epoch and was requested. Returns whether anything the
    /// frame draws changed.
    #[cfg(all(feature = "mermaid", unix))]
    fn accept_mermaid_result(&mut self, result: crate::tui::mermaid::MermaidResult) -> bool {
        if result.generation != self.mermaid_generation
            || result.width != self.mermaid_last_render_width
            || !self.mermaid_pending.remove(&result.hash)
        {
            return false;
        }
        let protocol = match result.diagram {
            Ok(protocol) => protocol,
            Err(e) => {
                // Shown as its source from the next frame, with why.
                self.set_status_message(&format!("⚠ mermaid diagram not drawn: {e}"));
                self.mermaid_render_errors.insert(result.hash, e);
                self.pictures_stale = true;
                return true;
            }
        };
        let rows = usize::from(protocol.size().height);
        self.mermaid_protocol_cache.insert(result.hash, protocol);
        self.mermaid_placeholder_rows
            .insert(result.hash, rows.max(1));
        self.pictures_stale = true;

        // Up to 64 MB each, and kept for the whole session at one width, so
        // bounded like the image cache: the oldest go first, and a diagram
        // still on screen is drawn again if it was one.
        const MERMAID_CACHE_LIMIT: usize = 32;
        while self.mermaid_protocol_cache.len() > MERMAID_CACHE_LIMIT {
            if let Some((evicted, _)) = self.mermaid_protocol_cache.shift_remove_index(0) {
                self.mermaid_placeholder_rows.remove(&evicted);
            }
        }
        true
    }

    /// Get the hash for a mermaid source string.
    #[cfg(all(feature = "mermaid", unix))]
    pub fn mermaid_source_hash(source: &str) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        source.hash(&mut hasher);
        hasher.finish()
    }

    /// Open image modal for a given image path
    pub fn open_image_modal(&mut self, image_src: &str) {
        self.open_image_viewer(image_src, false);
    }

    /// An activated animation goes straight to playback. Detect it by its
    /// content so extensionless downloads and single-frame GIFs work too.
    pub(super) fn open_image_viewer(&mut self, image_src: &str, animated_only: bool) {
        if !self.images_enabled {
            return;
        }

        let (Ok(path), Some(picker), Some(_)) = (
            self.resolve_image_path(image_src),
            &self.picker,
            &self.image_worker,
        ) else {
            return;
        };
        // Reuse a running unzoomed preview, including its decoder and clock.
        if !animated_only
            && self.tools.inspector.zoom == 0
            && self.gallery_preview.viewer.path.as_ref() == Some(&path)
            && (self.gallery_preview.viewer.is_loading()
                || self.gallery_preview.viewer.state.is_some())
        {
            self.image_modal = std::mem::take(&mut self.gallery_preview.viewer);
            self.gallery_preview.key = None;
        } else {
            self.gallery_preview = Default::default();
            self.image_modal = self.viewer_loader.open(path, picker, 0, animated_only);
        }
    }

    fn selected_gallery_image(&self) -> Option<(PathBuf, FileStamp, u16)> {
        if !self.images_enabled
            || self.is_image_modal_open()
            || self.mode != AppMode::CommandPalette
            || self.tools.active != Tool::Inspect(Panel::Gallery)
        {
            return None;
        }
        let i = *self
            .command_palette
            .filtered
            .get(self.command_palette.selected)?;
        let ElementType::Image { src, .. } = &self.interactive_state.elements.get(i)?.element_type
        else {
            return None;
        };
        let path = self.resolve_image_path(src).ok()?;
        let stamp = *self.image_stamps.get(&path)?;
        Some((path, stamp, self.tools.inspector.zoom))
    }

    fn sync_gallery_preview(&mut self) -> bool {
        let wanted = self.selected_gallery_image();
        if self.gallery_preview.key == wanted {
            return false;
        }
        self.gallery_preview.key = wanted.clone();
        self.gallery_preview.viewer = match (wanted, &self.picker) {
            (Some((path, _, zoom)), Some(picker)) => {
                self.viewer_loader.open(path, picker, zoom, false)
            }
            _ => Default::default(),
        };
        true
    }

    fn poll_viewers(&mut self) -> bool {
        let Some(worker) = &self.image_worker else {
            return false;
        };
        let mut changed = self.image_modal.poll_load(worker);
        if changed {
            if self.image_modal.state.is_none() {
                let activated = self.image_modal.animated_only;
                self.close_image_modal();
                if activated {
                    let _ = self.inspect_focused_widget(Panel::Gallery);
                } else {
                    self.tools.message = Some("Image unavailable".into());
                }
            } else if self.image_modal.animated_only {
                self.image_modal.animated_only = false;
                self.exit_interactive_mode();
            }
        }
        changed |= self.sync_gallery_preview();
        if let Some(worker) = &self.image_worker {
            changed |= self.gallery_preview.viewer.poll_load(worker);
        }
        changed
    }

    /// Dropping the player cancels pending work without joining the decoder on the UI thread.
    pub fn close_image_modal(&mut self) {
        self.image_modal = ImageModalState::default();
    }

    /// Go to previous frame in GIF animation
    pub fn modal_prev_frame(&mut self) {
        self.image_modal.step(-1);
    }

    /// Go to next frame in GIF animation
    pub fn modal_next_frame(&mut self) {
        self.image_modal.step(1);
    }

    /// Toggle animation play/pause
    pub fn modal_toggle_animation(&mut self) {
        self.image_modal.animation_paused = !self.image_modal.animation_paused;

        self.image_modal.next_frame = None;
    }

    /// Check if image modal is open
    pub fn is_image_modal_open(&self) -> bool {
        self.image_modal.path.is_some()
    }

    /// Present only completed frames. Schedule the next encode immediately,
    /// while the current frame is visible. A manual step bypasses the clock.
    pub(crate) fn advance_modal_animation(&mut self) -> bool {
        let modal = if self.is_image_modal_open() {
            &mut self.image_modal
        } else {
            &mut self.gallery_preview.viewer
        };
        if modal.frame_delays_ms.len() <= 1 {
            return false;
        }
        let Some(state) = &mut modal.state else {
            return false;
        };
        if state.has_in_flight_work() || !state.has_completed_frame() {
            return false;
        }
        let size = state.frame_size();
        if size.width == 0 || size.height == 0 {
            return false;
        }
        let now = Instant::now();
        let seeking = modal.last_rendered_frame != Some(modal.frame_index);
        if modal.animation_paused && !seeking {
            if let Some(player) = &mut modal.player {
                player.cancel();
            }
            return false;
        }
        // Don't loop from a temporary end of the timing index.
        if !seeking
            && modal.loading.is_some()
            && modal.frame_index + 1 == modal.frame_delays_ms.len()
        {
            return false;
        }
        let (index, deadline) = if seeking {
            (modal.frame_index, now)
        } else {
            *modal.next_frame.get_or_insert_with(|| {
                next_gif_frame(&modal.frame_delays_ms, modal.frame_index, now, now)
            })
        };
        let Some(player) = &mut modal.player else {
            return false;
        };
        match player.poll(index, size, seeking || now >= deadline) {
            Ok(Some(frame)) => state.present(frame),
            Ok(None) => return false,
            Err(()) => {
                modal.player = None;
                modal.animation_paused = true;
                modal.frame_index = modal.last_rendered_frame.unwrap_or(0);
                self.status_message = Some("GIF playback failed".into());
                return true;
            }
        }
        modal.last_rendered_frame = Some(index);
        modal.frame_index = index;
        modal.last_frame_update = Some(now);
        modal.next_frame = (!modal.animation_paused)
            .then(|| next_gif_frame(&modal.frame_delays_ms, index, deadline, now));
        if modal.loading.is_some() && modal.next_frame.is_some_and(|(next, _)| next <= index) {
            modal.next_frame = None;
        }
        if let Some((next, _)) = modal.next_frame {
            let _ = player.poll(next, size, false);
        }
        true
    }

    /// Apply completed resize/encode work to its originating image state.
    ///
    /// Results may arrive after a resize or GIF frame has superseded them;
    /// `AsyncProtocol` generation checks discard those stale completions.
    pub fn process_image_results(&mut self) -> bool {
        #[cfg(all(feature = "mermaid", unix))]
        let diagrams_arrived = self.process_mermaid_results();
        #[cfg(not(all(feature = "mermaid", unix)))]
        let diagrams_arrived = false;
        let downloaded = self.downloads.drain();
        self.pictures_stale |= downloaded;
        let diagrams_arrived = diagrams_arrived || downloaded;

        let Some(worker) = &self.image_worker else {
            return diagrams_arrived;
        };
        let decoded = worker.drain_decoded();
        let images_arrived = !decoded.is_empty();
        for still in decoded {
            self.receive_decoded_image(still);
        }

        let Some(worker) = &self.image_worker else {
            return diagrams_arrived;
        };
        let results = worker.drain();
        let had_results =
            self.poll_viewers() || diagrams_arrived || images_arrived || !results.is_empty();

        for result in results {
            let mut result = Some(result);
            let mut error = None;

            for viewer in [&mut self.image_modal, &mut self.gallery_preview.viewer] {
                if let Some(state) = &mut viewer.state
                    && result.as_ref().is_some_and(|r| state.matches(r))
                {
                    error = state.update(result.take().expect("matched viewer"));
                    break;
                }
            }

            if result.is_some()
                && let Some(state) = self
                    .image_protocol_cache
                    .values_mut()
                    .find(|state| state.matches(result.as_ref().expect("result is present")))
            {
                error = state.update(result.take().expect("result is present"));
            }

            if let Some(error) = error {
                self.status_message = Some(format!("✗ Image encoding failed: {error}"));
                self.status_message_time = None;
            }
        }

        had_results
    }

    pub fn has_pending_image_work(&self) -> bool {
        if self.downloads.pending()
            || self.gallery_preview.viewer.is_loading()
            || self.image_modal.is_loading()
        {
            return true;
        }
        #[cfg(all(feature = "mermaid", unix))]
        if !self.mermaid_pending.is_empty() {
            return true;
        }
        self.image_worker
            .as_ref()
            .is_some_and(ImageWorker::has_pending)
    }

    /// Get time until next GIF frame should be displayed.
    /// Returns None if not animating, Some(Duration) otherwise.
    /// Used by the event loop to optimize poll timeout for smooth animation.
    pub fn time_until_next_frame(&self) -> Option<std::time::Duration> {
        let modal = if self.is_image_modal_open() {
            &self.image_modal
        } else {
            &self.gallery_preview.viewer
        };
        if modal.frame_delays_ms.len() <= 1 {
            return None;
        }
        modal.player.as_ref()?;
        if modal.last_rendered_frame != Some(modal.frame_index) {
            return Some(Duration::from_millis(5));
        }
        if modal.animation_paused {
            return None;
        }
        let remaining = modal
            .next_frame?
            .1
            .saturating_duration_since(Instant::now());
        Some(if remaining.is_zero() {
            Duration::from_millis(5)
        } else {
            remaining
        })
    }

    /// Resolve an image path relative to the current markdown file.
    ///
    /// Supports both relative and absolute paths:
    /// - Relative paths are resolved against the current file's directory
    /// - Absolute paths are returned as-is
    ///
    /// A document fetched from the web loads no local images.
    ///
    /// # Examples
    ///
    /// If current file is `/docs/file.md`:
    /// - `./images/photo.png` → `/docs/images/photo.png`
    /// - `../assets/logo.png` → `/assets/logo.png`
    /// - `/etc/hosts` → `/etc/hosts`
    pub fn resolve_image_path(&self, src: &str) -> Result<std::path::PathBuf, String> {
        if crate::tui::downloads::is_url(src) {
            return self
                .downloads
                .path(src)
                .ok_or_else(|| "Remote image is unavailable".into());
        }
        // A document fetched from the web names its images relative to where
        // it came from, not to this machine. Resolved locally, a remote page
        // could display any image file on disk by its absolute path.
        if self.is_remote_document() {
            return Err(
                "Images in a fetched document are not loaded from this machine".to_string(),
            );
        }
        let path = std::path::Path::new(src);

        // A piped document may come from anywhere (`curl ... | treemd`), so
        // unless the config trusts it, its images are held to the working
        // directory the way its links are. It could otherwise show any
        // image on disk by absolute path.
        if self.is_untrusted_piped_document() {
            if path.has_root() {
                return Err(
                    "A piped document loads images from the working directory only; \
                     set security.trust_piped_documents to allow absolute paths"
                        .to_string(),
                );
            }
            return self.confine_link_path(path);
        }

        if path.is_absolute() {
            return Ok(path.to_path_buf());
        }

        // Resolve relative to markdown file's directory
        let base_dir = self
            .current_file_path
            .parent()
            .ok_or_else(|| "No parent directory for current file".to_string())?;

        Ok(base_dir.join(src))
    }
}

#[cfg(test)]
mod image_picker_tests {
    use super::*;

    /// Do not force the iTerm2 protocol inside a multiplexer.
    #[test]
    fn multiplexers_are_recognized() {
        let only = |set: &'static str| move |name: &str| name == set;
        assert!(App::is_multiplexer_environment(true, |_| false));
        assert!(App::is_multiplexer_environment(false, only("TMUX")));
        assert!(App::is_multiplexer_environment(false, only("ZELLIJ")));
        assert!(App::is_multiplexer_environment(false, only("STY")));
        assert!(!App::is_multiplexer_environment(
            false,
            only("KITTY_WINDOW_ID")
        ));
    }

    #[test]
    fn iterm_environment_overrides_partial_kitty_capability() {
        assert!(App::is_iterm2_environment(Some("iTerm.app"), None));
        assert!(App::is_iterm2_environment(None, Some("iTerm2")));
        assert!(!App::is_iterm2_environment(Some("kitty"), None));
    }
}

#[cfg(test)]
mod image_modal_tests {
    use super::*;

    #[test]
    fn only_opted_in_images_are_requested_and_completed_pictures_are_drawn() {
        use std::time::Duration;
        let url = "https://example.invalid/logo";
        let text =
            format!("# Gallery\n\n<img src='{url}'>\n\n![failed](https://example.invalid/missing)");
        let mut app = App::new(
            crate::parser::parse_markdown(&text),
            "test.md".into(),
            "test.md".into(),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.downloads = crate::tui::downloads::Downloads::fixture();
        app.picker = Some(ratatui_image::picker::Picker::halfblocks());
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        app.select_outline_index(0);
        app.reindex_interactive_elements();
        assert!(!app.downloads.pending());
        app.config.images.fetch_remote = true;
        app.images_enabled = false;
        app.reindex_interactive_elements();
        assert!(!app.downloads.pending());
        app.images_enabled = true;
        app.reindex_interactive_elements();
        assert!(app.downloads.pending());
        let end = Instant::now() + Duration::from_secs(5);
        while app.downloads.pending() {
            assert!(Instant::now() < end);
            app.process_image_results();
            app.reindex_if_pictures_changed();
            std::thread::sleep(Duration::from_millis(5));
        }
        settle_images(&mut app);
        assert!(app.pictures.shows(url));
        assert!(!app.pictures.shows("https://example.invalid/missing"));
        assert_eq!(app.image_protocol_cache.len(), 1);
    }

    /// The cache held 32 images and evicted the oldest as it decoded each
    /// new one, so in a section with more, the first ones were evicted by
    /// the last and never drawn.
    #[test]
    fn a_section_with_many_images_keeps_them_all() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut markdown = String::from("# Gallery\n\n");
        for i in 0..40 {
            image::RgbaImage::from_pixel(2, 2, image::Rgba([i, 0, 0, 255]))
                .save(root.join(format!("{i}.png")))
                .unwrap();
            markdown.push_str(&format!("![{i}]({i}.png)\n\n"));
        }
        let path = root.join("gallery.md");
        std::fs::write(&path, &markdown).unwrap();

        let mut app = App::new(
            crate::parser::parse_markdown(&markdown),
            "gallery.md".into(),
            path,
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.picker = Some(ratatui_image::picker::Picker::halfblocks());
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        app.select_outline_index(0);
        app.enter_interactive_mode();
        settle_images(&mut app);

        assert_eq!(app.image_protocol_cache.len(), 40);
    }

    /// Wait for the image worker to finish what it was asked to decode.
    fn settle_images(app: &mut App) {
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        while !app.image_decoding.is_empty() {
            assert!(Instant::now() < deadline, "images never decoded");
            app.process_image_results();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn gallery_uses_the_worker_preview_and_returns_from_full_screen() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("local.png");
        image::RgbaImage::from_pixel(12, 8, image::Rgba([45, 140, 200, 255]))
            .save(&file)
            .unwrap();
        let mut app = App::new(
            crate::parser::parse_markdown(
                "# Local\n\n![small](local.png)\n\n![missing](https://example.invalid/remote.png)",
            ),
            "index.md".into(),
            root.join("index.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.picker = Some(ratatui_image::picker::Picker::halfblocks());
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        app.open_tool(Tool::Inspect(Panel::Gallery), String::new());
        settle_images(&mut app);
        assert_eq!(app.thumbnails.len(), 1);
        assert_eq!(app.thumbnails[&file].size, (12, 8));
        app.inspector_key(KeyCode::Right, KeyModifiers::NONE);
        assert_eq!(app.tools.inspector.zoom, 1);
        app.execute_selected_command();
        assert!(app.is_image_modal_open());
        app.close_image_modal();
        assert_eq!(app.tools.active, Tool::Inspect(Panel::Gallery));
        app.command_palette_next();
        app.execute_selected_command();
        assert!(!app.is_image_modal_open());
        assert_eq!(app.thumbnails.len(), 1);
    }

    /// Images are decoded on the image worker, so entering a section with
    /// images returns before any is read; they arrive with the results. A
    /// file that is not an image is remembered as failed.
    #[test]
    fn images_decode_off_the_ui_thread() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]))
            .save(root.join("ok.png"))
            .unwrap();
        std::fs::write(root.join("bad.png"), "not a png").unwrap();
        let markdown = "# A\n\n![ok](ok.png)\n\n![bad](bad.png)\n\n# B\n\ntext\n";
        let path = root.join("doc.md");
        std::fs::write(&path, markdown).unwrap();

        let mut app = App::new(
            crate::parser::parse_markdown(markdown),
            "doc.md".into(),
            path,
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.picker = Some(ratatui_image::picker::Picker::halfblocks());
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        app.select_outline_index(0);
        app.enter_interactive_mode();

        assert_eq!(app.image_decoding.len(), 2);
        assert!(app.has_pending_image_work());
        settle_images(&mut app);
        assert!(app.image_protocol_cache.contains_key(&root.join("ok.png")));
        assert!(app.image_failures.contains_key(&root.join("bad.png")));

        // Asked again, neither is decoded twice.
        app.populate_image_cache();
        assert!(app.image_decoding.is_empty());
    }

    /// An image is drawn in the rows left for it, under its paragraph's
    /// text however many rows that takes, and one that turns out not to be
    /// an image gives its rows back.
    #[test]
    fn an_image_is_drawn_under_its_text_and_a_bad_one_gives_its_rows_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        image::RgbaImage::from_pixel(40, 40, image::Rgba([200, 0, 0, 255]))
            .save(root.join("ok.png"))
            .unwrap();
        std::fs::write(root.join("bad.png"), "not a png").unwrap();
        let words = "word ".repeat(40);
        let markdown =
            format!("# A\n\n{words}the end ![ok](ok.png)\n\nbetween\n\n![bad](bad.png)\n\nlast\n");
        let path = root.join("doc.md");
        std::fs::write(&path, &markdown).unwrap();

        let mut app = App::new(
            crate::parser::parse_markdown(&markdown),
            "doc.md".into(),
            path,
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.picker = Some(ratatui_image::picker::Picker::halfblocks());
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        app.select_outline_index(0);

        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 40)).unwrap();
        fn draw(
            terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
            app: &mut App,
        ) -> Vec<String> {
            terminal
                .draw(|frame| crate::tui::ui::render(frame, app))
                .unwrap();
            let buffer = terminal.backend().buffer();
            (0..buffer.area.height)
                .map(|y| {
                    (0..buffer.area.width)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect()
                })
                .collect()
        }
        draw(&mut terminal, &mut app);
        settle_images(&mut app);
        // Until the image worker has encoded the picture for its place.
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        let screen = loop {
            app.process_image_results();
            let screen = draw(&mut terminal, &mut app);
            if !app.has_pending_image_work() && !screen.join("").contains("image…") {
                break screen;
            }
            assert!(Instant::now() < deadline, "the image was never drawn");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let row = |text: &str| {
            screen
                .iter()
                .position(|row| row.contains(text))
                .unwrap_or_else(|| panic!("{text:?} is not on screen:\n{}", screen.join("\n")))
        };

        // Every row of the paragraph is there to read, the last included.
        let words_drawn: usize = screen.iter().map(|row| row.matches("word").count()).sum();
        assert_eq!(words_drawn, 40, "{}", screen.join("\n"));
        let end = row("the end");
        // The picture is under it, in the rows it was given: cells in its
        // own red, which nothing else on screen is.
        let buffer = terminal.backend().buffer();
        let is_red = |color: ratatui::style::Color| matches!(color, ratatui::style::Color::Rgb(r, g, b) if r > 150 && g < 50 && b < 50);
        let red_rows: Vec<u16> = (0..buffer.area.height)
            .filter(|&y| {
                (0..buffer.area.width).any(|x| {
                    let cell = &buffer[(x, y)];
                    is_red(cell.fg) || is_red(cell.bg)
                })
            })
            .collect();
        assert!(!red_rows.is_empty(), "the picture is not drawn");
        assert!(
            red_rows
                .iter()
                .all(|&y| usize::from(y) > end && usize::from(y) < end + 14),
            "{red_rows:?} with the text ending on row {end}"
        );
        assert_eq!(
            row("between"),
            end + 15,
            "its thirteen rows and a blank one"
        );
        // The file that is no image has no rows: it is named, and the text
        // after it follows at once.
        assert!(app.image_failures.contains_key(&root.join("bad.png")));
        assert_eq!(row("last"), row("bad") + 2);
    }

    #[test]
    #[ignore = "local playback profiling with assets/demo.gif"]
    fn gif_playback_probe() {
        use ratatui_image::picker::{Picker, ProtocolType};
        for kind in [
            ProtocolType::Halfblocks,
            ProtocolType::Kitty,
            ProtocolType::Sixel,
            ProtocolType::Iterm2,
        ] {
            let mut app = App::new(
                crate::parser::parse_markdown("# Bench\n"),
                "fixture.md".into(),
                std::env::current_dir().unwrap().join("fixture.md"),
                Config::default(),
                ColorMode::Rgb,
                false,
            );
            let mut picker = Picker::halfblocks();
            picker.set_protocol_type(kind);
            app.picker = Some(picker);
            app.image_worker = Some(ImageWorker::new());
            app.images_enabled = true;
            app.open_image_modal("assets/demo.gif");
            assert!(app.is_image_modal_open());
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
            let start = Instant::now();
            let mut draws = 0;
            let mut shown = None;
            let mut count = 0;
            let mut work = vec![];
            while start.elapsed() < Duration::from_secs(3) {
                let tick = Instant::now();
                let changed = app.process_image_results() | app.advance_modal_animation();
                if draws == 0 || changed {
                    terminal
                        .draw(|f| crate::tui::ui::render(f, &mut app))
                        .unwrap();
                    draws += 1;
                    if let Some(state) = &app.image_modal.state
                        && state.has_completed_frame()
                        && !state.has_in_flight_work()
                        && shown != app.image_modal.last_rendered_frame
                    {
                        count += 1;
                        shown = app.image_modal.last_rendered_frame;
                    }
                }
                work.push(tick.elapsed());
                let mut wait = app
                    .time_until_next_frame()
                    .unwrap_or(Duration::from_millis(100));
                if app.has_pending_image_work() {
                    wait = wait.min(crate::tui::image_cache::IMAGE_WORK_POLL_INTERVAL)
                }
                std::thread::sleep(wait);
            }
            work.sort();
            eprintln!(
                "{kind:?} frames={count} index={shown:?} draws={draws} polls={} p95={:?} max={:?}",
                work.len(),
                work[work.len() * 95 / 100],
                work.last()
            );
        }
    }

    /// Check the actual terminal payload, not just the frame counter. An
    /// extensionless file exercises the same route as a cached download.
    #[test]
    fn activating_an_animation_and_browsing_it_send_changing_full_size_pixels() {
        use base64::Engine;
        use ratatui_image::picker::{Picker, ProtocolType};
        let gif = striped_gif(480, 320);
        // The document and GIF share a directory. A Windows separator
        // before the temporary file's leading dot is a Markdown escape.
        let name = gif.path().file_name().unwrap().to_str().unwrap();
        let source = format!("# Demo\n\n![clip]({name})");
        let mut app = App::new(
            crate::parser::parse_markdown(&source),
            "test.md".into(),
            gif.path().with_file_name("test.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        let mut picker = Picker::halfblocks();
        picker.set_protocol_type(ProtocolType::Iterm2);
        app.picker = Some(picker);
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        app.enter_interactive_mode();
        app.activate_interactive_element().unwrap();
        assert!(app.is_image_modal_open());
        assert!(app.image_modal.is_loading());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
        let mut check = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(5);
            for channel in 0..2 {
                loop {
                    assert!(Instant::now() < deadline, "no image for color {channel}");
                    app.process_image_results();
                    app.advance_modal_animation();
                    terminal.draw(|f| crate::tui::ui::render(f, app)).unwrap();
                    let viewer = if app.is_image_modal_open() {
                        &app.image_modal
                    } else {
                        &app.gallery_preview.viewer
                    };
                    if viewer.last_rendered_frame == Some(channel)
                        && viewer
                            .state
                            .as_ref()
                            .is_some_and(|s| s.has_completed_frame())
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                let data = terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .filter_map(|cell| cell.symbol().split_once("doNotMoveCursor=1:"))
                    .filter_map(|(_, data)| data.split_once('\x07'))
                    .map(|(payload, _)| {
                        base64::engine::general_purpose::STANDARD
                            .decode(payload)
                            .unwrap()
                    })
                    .map(|bytes| image::load_from_memory(&bytes).unwrap().to_rgba8())
                    .max_by_key(|img| img.width())
                    .expect("image protocol payload");
                assert!(
                    data.width() > 240 && data.height() > 144,
                    "thumbnail in viewer"
                );
                // The outer fifth of each frame has 48 one-pixel blue
                // stripes. A 240px thumbnail loses these alternating columns.
                // At 2x the center crop excludes the stripes altogether.
                let row = data.rows().nth((data.height() / 2) as usize).unwrap();
                let mut last = false;
                let mut stripes = 0;
                for px in row {
                    let blue = px[2] > 127;
                    stripes += usize::from(blue && !last);
                    last = blue;
                }
                if app.tools.inspector.zoom == 0 {
                    assert!(stripes >= 46, "only {stripes} fine lines survived");
                } else {
                    assert_eq!(stripes, 0, "zoom should crop both frames");
                }
                assert_eq!(
                    data.get_pixel(data.width() / 2, data.height() / 2)[channel],
                    255
                );
            }
        };
        check(&mut app);
        app.close_image_modal();
        app.open_tool(Tool::Inspect(Panel::Gallery), String::new());
        check(&mut app);
        app.inspector_key(KeyCode::Right, KeyModifiers::NONE);
        check(&mut app);
        app.close_command_palette();
        app.process_image_results();
        assert!(app.gallery_preview.viewer.player.is_none());
    }

    /// A three-frame GIF whose frames are red, green and blue.
    fn three_frame_gif() -> tempfile::NamedTempFile {
        striped_gif(1, 1)
    }

    fn striped_gif(width: u16, height: u16) -> tempfile::NamedTempFile {
        use std::borrow::Cow;

        let mut file = tempfile::NamedTempFile::new().expect("temporary gif");
        let palette = [255, 0, 0, 0, 255, 0, 0, 0, 255];
        let mut encoder =
            gif::Encoder::new(file.as_file_mut(), width, height, &palette).expect("gif encoder");
        for color in 0..3u8 {
            let frame = gif::Frame {
                width,
                height,
                delay: 2,
                buffer: Cow::Owned(
                    (0..width)
                        .map(|x| {
                            if x < width / 5 && x % 2 == 1 {
                                2
                            } else {
                                color
                            }
                        })
                        .collect::<Vec<_>>()
                        .repeat(height as usize),
                ),
                ..gif::Frame::default()
            };
            encoder.write_frame(&frame).expect("frame");
        }
        drop(encoder);
        file
    }

    fn red(image: &image::DynamicImage) -> u8 {
        image.to_rgba8().get_pixel(0, 0).0[0]
    }
    fn green(image: &image::DynamicImage) -> u8 {
        image.to_rgba8().get_pixel(0, 0).0[1]
    }
    fn blue(image: &image::DynamicImage) -> u8 {
        image.to_rgba8().get_pixel(0, 0).0[2]
    }

    #[test]
    fn gif_playback_starts_before_the_timing_scan_finishes() {
        let gif = three_frame_gif();
        let mut app = App::new(
            crate::parser::parse_markdown("# Test\n"),
            "test.md".into(),
            gif.path().with_file_name("test.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.picker = Some(Picker::halfblocks());
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        // Hold the worker's input. Opening, pausing and closing must not wait
        // for even the first file read. A late result must have no recipient.
        let (requests, jobs) = mpsc::channel();
        app.viewer_loader = ViewerLoader(Some(requests));
        app.open_image_modal(gif.path().to_str().unwrap());
        let obsolete = jobs.try_recv().unwrap();
        assert!(app.is_image_modal_open() && app.has_pending_image_work());
        app.execute_action(Action::TogglePlayback);
        assert!(app.image_modal.animation_paused);
        app.execute_action(Action::ExitMode);
        assert!(!app.is_image_modal_open());
        assert!(
            obsolete
                .reply
                .try_send(ViewerUpdate::Timing(vec![20]))
                .is_err()
        );

        app.open_image_modal(gif.path().to_str().unwrap());
        let job = jobs.try_recv().unwrap();
        let run = std::thread::spawn(move || job.run());
        // Hold back the final timing message until two actual frames have
        // been presented. A partial timing index must never trigger a loop.
        let updates = app.image_modal.loading.take().unwrap();
        let first = updates.recv_timeout(Duration::from_secs(5)).unwrap();
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send(first).unwrap();
        app.image_modal.loading = Some(rx);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(70, 20)).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            app.process_image_results();
            app.advance_modal_animation();
            terminal
                .draw(|frame| crate::tui::ui::render(frame, &mut app))
                .unwrap();
            if app.image_modal.last_rendered_frame == Some(1) {
                break;
            }
            assert!(Instant::now() < until, "first two frames stalled");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(app.image_modal.is_loading());
        assert_eq!(app.image_modal.frame_delays_ms, [20, 20]);
        assert!(app.image_modal.next_frame.is_none());
        app.modal_next_frame();
        tx.send(updates.recv_timeout(Duration::from_secs(5)).unwrap())
            .unwrap();
        drop(tx);
        run.join().unwrap().unwrap();
        app.process_image_results();
        assert_eq!(app.image_modal.frame_index, 2);
        assert_eq!(app.image_modal.frame_delays_ms, [20, 20, 20]);
        assert!(!app.image_modal.is_loading());
        assert!(app.image_modal.animation_paused);
    }

    #[test]
    fn gif_viewer_prefetches_then_honors_pause_seek_resize_and_close() {
        let gif = three_frame_gif();
        let mut app = App::new(
            crate::parser::parse_markdown("# Test\n"),
            "test.md".into(),
            gif.path().with_file_name("test.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.picker = Some(ratatui_image::picker::Picker::halfblocks());
        app.image_worker = Some(ImageWorker::new());
        app.images_enabled = true;
        app.open_image_modal(gif.path().to_str().unwrap());
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.image_modal.is_loading() {
            assert!(Instant::now() < deadline);
            app.process_image_results();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(app.image_modal_frame_count(), 3);
        app.image_modal.frame_delays_ms.fill(60_000);
        let draw = |app: &mut App, width| {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 20)).unwrap();
            terminal
                .draw(|frame| crate::tui::ui::render(frame, app))
                .unwrap();
        };
        let wait_for = |app: &mut App, index| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                app.process_image_results();
                app.advance_modal_animation();
                let state = app.image_modal.state.as_ref().unwrap();
                if state.has_completed_frame()
                    && !state.has_in_flight_work()
                    && app.image_modal.last_rendered_frame == Some(index)
                {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "stalled waiting for frame {index}"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        draw(&mut app, 80);
        wait_for(&mut app, 0);
        assert_eq!(app.image_modal.next_frame.unwrap().0, 1);
        app.modal_toggle_animation();
        assert!(app.time_until_next_frame().is_none());
        assert!(!app.advance_modal_animation());
        app.modal_prev_frame();
        draw(&mut app, 30);
        wait_for(&mut app, 2);
        draw(&mut app, 30);
        assert!(!app.has_pending_image_work(), "ready frame encoded twice");
        app.modal_next_frame();
        app.advance_modal_animation();
        app.modal_next_frame();
        wait_for(&mut app, 1);
        app.modal_toggle_animation();
        assert!(!app.advance_modal_animation());
        app.image_modal.next_frame = Some((2, Instant::now()));
        wait_for(&mut app, 2);
        assert_eq!(app.image_modal.next_frame.unwrap().0, 0);
        app.close_image_modal();
        assert!(!app.advance_modal_animation());
        assert!(app.time_until_next_frame().is_none());
        assert!(app.image_modal.player.is_none());
    }

    #[test]
    fn gif_clock_accounts_for_variable_delays_and_late_encodes() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let next = |ms| next_gif_frame(&[20, 70, 40], 0, start, at(ms));
        assert_eq!(next(1), (1, at(20)));
        assert_eq!(next(89), (1, at(20)));
        assert_eq!(next(90), (2, at(90)));
        assert_eq!(next(135), (0, at(130)));
        assert_eq!(next(60000).1, at(60000));
    }

    /// The viewer streams a GIF rather than holding every frame, so each
    /// frame it shows has to be the one its index names, whether playback got
    /// there by advancing, by stepping back, or by wrapping past the end.
    #[test]
    fn the_modal_frame_follows_its_index_in_any_order() {
        let gif = three_frame_gif();
        let (mut stream, _) = StreamingGif::open(gif.path()).expect("stream");
        let mut show = |index: usize| {
            stream
                .frame_at(index, &Default::default())
                .unwrap()
                .unwrap()
        };
        assert_eq!(green(&show(1)), 255, "advance");
        assert_eq!(blue(&show(2)), 255, "advance");
        assert_eq!(red(&show(0)), 255, "wrap past the end");
        assert_eq!(green(&show(1)), 255, "advance after wrapping");
        assert_eq!(red(&show(0)), 255, "step back");
        assert_eq!(blue(&show(2)), 255, "jump forward");
        assert_eq!(blue(&show(2)), 255, "the same frame again");
    }

    /// The viewer's keys were wired into the event loop past the keymap, so
    /// they could not be rebound and Ctrl+C did nothing there. They are a
    /// keybinding mode like any other now.
    #[test]
    fn the_image_viewer_is_a_keybinding_mode() {
        use crossterm::event::{KeyCode, KeyModifiers};

        let gif = three_frame_gif();
        let mut app = App::new(
            crate::parser::parse_markdown("# t\n"),
            "t.md".into(),
            gif.path().with_file_name("t.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.image_modal.path = Some(gif.path().to_path_buf());
        app.image_modal.frame_delays_ms = vec![20, 20, 20];
        assert_eq!(app.current_keybinding_mode(), KeybindingMode::ImageViewer);

        let space = app.get_action_for_key(KeyCode::Char(' '), KeyModifiers::NONE);
        assert_eq!(space, Some(Action::TogglePlayback));
        app.execute_action(Action::TogglePlayback);
        assert!(app.image_modal.animation_paused);

        // Typed text does not reach a search behind the viewer.
        assert!(!app.apply_text_input_edit(TextInputEdit::Insert('x')));

        let ctrl_c = app.get_action_for_key(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(matches!(
            app.execute_action(ctrl_c.unwrap()),
            ActionResult::Continue
        ));
        assert!(!app.is_image_modal_open());
    }

    /// A theme change keeps the source hash and pane width. Without the
    /// generation, the old theme's finished diagram removed the new theme's
    /// pending marker and was cached in its place.
    #[test]
    #[cfg(all(feature = "mermaid", unix))]
    fn a_stale_mermaid_result_does_not_satisfy_the_current_request() {
        let mut app = App::new(
            crate::parser::parse_markdown("# t\n"),
            "t.md".into(),
            PathBuf::from("/tmp/treemd-mermaid-test.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.mermaid_generation = 7;
        app.mermaid_last_render_width = 400;
        app.mermaid_pending.insert(42);

        let stale = crate::tui::mermaid::MermaidResult {
            hash: 42,
            width: 400,
            generation: 6,
            diagram: Err("old theme".to_string()),
        };
        assert!(!app.accept_mermaid_result(stale));
        assert!(app.mermaid_pending.contains(&42));
        assert!(!app.mermaid_render_errors.contains_key(&42));

        let current = crate::tui::mermaid::MermaidResult {
            hash: 42,
            width: 400,
            generation: 7,
            diagram: Err("current theme".to_string()),
        };
        assert!(app.accept_mermaid_result(current));
        assert!(!app.mermaid_pending.contains(&42));
        assert_eq!(
            app.mermaid_render_errors.get(&42).map(String::as_str),
            Some("current theme")
        );
    }
}
