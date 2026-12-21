use crate::config::Config;
use crate::keybindings::{Action, KeybindingMode, Keybindings};
use crate::parser::{Document, HeadingNode, Link, extract_links};
use crate::tui::content_view::TextSelection;
use crate::tui::image_cache::{
    AsyncProtocol, DecodedStill, FileStamp, ImageWorker, StreamingGif, file_stamp,
};
use crate::tui::interactive::{ElementType, InteractiveState};
use crate::tui::iterm_animation;
use crate::tui::syntax::{CodeBlockBackground, SyntaxHighlighter};
use crate::tui::terminal_compat::ColorMode;
use crate::tui::theme::{Theme, ThemeName};
use crossterm::event::{KeyCode, KeyModifiers};
use indexmap::IndexMap;
use ratatui::layout::Rect;
use ratatui::widgets::ListState;
#[cfg(all(feature = "mermaid", unix))]
use std::collections::HashMap;
use std::collections::HashSet;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod actions;
mod code_selection;
#[cfg(all(test, unix, feature = "mermaid"))]
mod demo;
mod editing;
mod elements;
mod file_picker;
mod focus;
mod images;
mod inspect;
mod mouse;
mod navigation;
mod outline;
mod outline_popup;
mod palette;
mod search;
mod selection;
mod session;
mod tools;
pub(crate) use inspect::{Inspector, Panel};
pub(crate) use tools::{Preview as ToolPreview, Tool, Tools};

pub(crate) use selection::{SelectionMotion, SelectionOrigin};

pub use editing::PendingEdit;
pub use file_picker::FilePickerState;
pub use images::ImageModalState;
pub(crate) use images::ItermAnimationSurface;
use images::{ItermAnimationPlacement, ItermAnimationTarget};
pub(crate) use mouse::{Target, Targets, handle_mouse};
pub(crate) use navigation::is_openable_url;
use navigation::link_root_for;
pub use navigation::{FileState, LinkPickerState};
pub use palette::{CommandPaletteState, PALETTE_COMMANDS};
pub use search::DocSearchState;

/// Which heading this is, in a way that survives a reload: its text, and how
/// many headings before it have the same text.
///
/// By text alone, headings that share a name were one heading: collapsing
/// one `### Added` in a changelog collapsed every one, the open-todo filter
/// kept them all, and a bookmark marked them all and went to the first.
type HeadingKey = (String, usize);

/// The [`HeadingKey`] of every heading, in heading order.
fn heading_keys(document: &Document) -> Vec<HeadingKey> {
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    document
        .headings
        .iter()
        .map(|heading| {
            let count = seen.entry(heading.text.as_str()).or_insert(0);
            let key = (heading.text.clone(), *count);
            *count += 1;
            key
        })
        .collect()
}

/// Special marker for the document overview entry (shows entire file content)
pub const DOCUMENT_OVERVIEW: &str = "(Document)";

/// Result of executing an action
#[derive(Debug)]
pub enum ActionResult {
    /// Continue the main loop
    Continue,
    /// Exit the application
    Quit,
    /// Run an editor on a file, optionally at a specific line
    RunEditor(PathBuf, Option<u32>),
    /// Clear and redraw the whole screen
    Redraw,
    /// Hand the terminal back to the shell until resumed
    Suspend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Outline,
    Content,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Normal,
    /// A single document widget owns the navigation keys.
    Focused,
    /// A mouse or keyboard selection of the content's text.
    TextSelection,
    LinkFollow,
    CellEdit,
    ConfirmFileCreate,
    DocSearch,             // In-document search mode (n/N navigation)
    CommandPalette,        // Fuzzy-searchable command palette
    ConfirmSaveWidth,      // Modal confirmation for saving outline width
    ConfirmSaveBeforeQuit, // Prompt to save unsaved changes before quitting
    ConfirmSaveBeforeNav,  // Prompt to save unsaved changes before navigating
    FilePicker,            // File picker modal for switching files
}

/// Where the outline search is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutlineSearch {
    /// No search; the outline shows every heading.
    #[default]
    Off,
    /// A query being typed, which filters the outline as it changes. Keys
    /// go to the search bar.
    Typing,
    /// A query accepted with Enter. The outline stays filtered, and keys
    /// move through it as usual, with Tab and `n`/`N` cycling the matches.
    Applied,
}

impl OutlineSearch {
    /// Whether a query filters the outline, typed or applied.
    pub fn is_on(self) -> bool {
        self != OutlineSearch::Off
    }
}

/// A popup shown in front of the current mode. It takes the keys until it
/// closes, and only one is open at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    Help,
    ThemePicker,
}

/// Type of pending navigation when user has unsaved changes
#[derive(Debug, Clone)]
pub enum PendingNavigation {
    /// Navigate back in file history
    Back,
    /// Navigate forward in file history
    Forward,
    /// Load a file (relative path, optional anchor)
    LoadFile(PathBuf, Option<String>),
    /// Open a file chosen in the file picker (absolute path)
    OpenPicked(PathBuf),
}

use crate::fsutil::content_hash;

/// A high-level edit applied to whichever text-input field is active.
/// A one-line text field that typed keys can go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextInput {
    OutlineSearch,
    DocSearch,
    LinkSearch,
    FileSearch,
    CommandPalette,
    CellEdit,
}

impl TextInput {
    /// The longest value the field takes, in bytes. A search re-runs on
    /// every change, so its query is kept short.
    fn max_len(self) -> usize {
        match self {
            TextInput::CommandPalette => 4096,
            TextInput::CellEdit => usize::MAX,
            _ => 256,
        }
    }
}

/// Keys are translated to edits in one place so every input field gets the
/// same editing behavior (and modifier chords never insert literal chars).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputEdit {
    Insert(char),
    /// Ctrl+U — clear the whole input
    Clear,
    /// Ctrl+W — delete the trailing word
    DeleteWord,
}

pub struct App {
    pub document: Document,
    /// Counts each replacement of `document`, so what was built from its
    /// text knows when to be built again without comparing the text.
    pub(crate) document_revision: u64,
    pub filename: String,
    pub tree: Vec<HeadingNode>,
    pub outline_state: ListState,
    pub focus: Focus,
    pub outline_items: Vec<OutlineItem>,
    pub content_scroll: usize,
    pub content_height: usize,
    pub content_viewport_height: u16, // Actual viewport height for scroll calculations
    /// The popup in front of the current mode, if any.
    pub overlay: Option<Overlay>,
    /// What the last frame drew that the mouse can act on.
    pub(crate) targets: Targets,
    /// What the held mouse button is dragging, and where that was drawn.
    drag: Option<(Target, Rect)>,
    /// The click that selected the element now selected, if a click did.
    selecting: Option<mouse::Selecting>,
    /// A mouse button held over the text, and whether it has become a
    /// selection drag.
    pub(crate) text_press: Option<mouse::TextPress>,
    pub(crate) text_dragging: bool,
    /// The text selection, which stays after it is copied.
    pub(crate) text_selection: Option<TextSelection>,
    /// Where to go back to when the selection is done.
    selection_origin: Option<SelectionOrigin>,
    /// The element the pointer is over.
    hover: Option<crate::tui::interactive::ElementId>,
    pub(crate) hover_cell: Option<(usize, usize)>,
    pub help_scroll: u16,
    /// The help popup's last scroll position and page height, in rows, as
    /// laid out by the frame that drew it.
    pub(crate) help_max_scroll: u16,
    pub(crate) help_page: u16,
    /// Where the outline search is: off, being typed, or applied.
    pub outline_search: OutlineSearch,
    pub search_query: String,
    pub highlighter: SyntaxHighlighter,
    pub show_outline: bool,
    /// Whether the outline is a popup over the whole document rather than a
    /// sidebar. `show_outline` then says whether the popup is open.
    pub outline_popup: bool,
    /// The row the whole document was scrolled to when the popup opened.
    popup_return_row: usize,
    /// Where to scroll the whole document once it is laid out after the popup closes.
    pending_popup_scroll: Option<outline_popup::PopupScroll>,
    /// The rows of the section chosen in the outline popup, highlighted
    /// while it is open, or until the instant after a jump.
    section_highlight: Option<(std::ops::Range<usize>, Option<std::time::Instant>)>,
    pub show_heading_markers: bool, // Show # prefixes in outline sidebar
    pub code_fences: crate::config::CodeFences, // How to delimit fenced code blocks
    /// Whether terminal mouse capture is active. When on, the scroll wheel drives
    /// navigation but the terminal's native click-drag text selection is disabled.
    /// Toggling it off hands the mouse back to the terminal so text can be selected
    /// and copied. Enabled at startup to match `main.rs`'s best-effort capture.
    pub mouse_capture: bool,
    pub outline_width: u16, // Percentage: 20, 30, or 40
    /// Whether the config file had a custom (non-standard) outline width at startup.
    /// Used to protect power users' custom config values from being overwritten.
    /// Standard values are 20, 30, 40; anything else is considered custom.
    config_has_custom_outline_width: bool,
    /// The bookmarked heading (or the document overview, by its text).
    pub bookmark_position: Option<HeadingKey>,
    /// The identity of every heading, index-aligned with
    /// `document.headings`. Rebuilt only when the document is replaced.
    heading_keys: Vec<HeadingKey>,
    /// The headings whose children are hidden in the outline.
    collapsed_headings: HashSet<HeadingKey>,
    pub filter_by_todos: bool, // Filter outline to show only headings with open todos
    pub current_theme: ThemeName,
    pub theme: Theme,
    pub theme_picker_selected: usize,
    pub theme_picker_original: Option<ThemeName>, // Original theme before picker opened (for cancel)
    previous_selection: Option<Option<usize>>,    // Heading index for change detection
    /// True when the cached content_height/scrollbar may be stale and need
    /// recomputation on the next `update_content_metrics`. Set by file
    /// reload, raw-source toggle, etc.
    metrics_dirty: bool,

    // Link following state
    pub mode: AppMode,
    /// The mode a dialog was opened over, to go back to if it is cancelled.
    mode_before_dialog: AppMode,
    /// Vim-style count prefix for motion commands (e.g., 5j moves down 5)
    pub count_prefix: Option<usize>,
    pub current_file_path: PathBuf, // Path to current file for resolving relative links
    pub file_path_changed: bool,    // Flag to signal file watcher needs update
    /// The displayed text, rendered lines and wrapped rows of the content
    /// pane, each kept until something it was built from changes.
    pub(crate) content_cache: crate::tui::content_view::ContentCache,
    /// The layout of the last frame's content pane, where every element,
    /// image and search match is found on screen.
    pub(crate) content_view: std::sync::Arc<crate::tui::content_view::ContentView>,
    /// Set when the selected element should be scrolled into view once the
    /// frame being drawn has laid the section out.
    pending_element_scroll: bool,
    /// The row to put the view back on once the section is laid out, after
    /// a reload or a return to a file.
    pending_scroll_restore: Option<usize>,
    /// Hash of the file as treemd last read or wrote it. A save checks the
    /// disk against this first, so an edit made elsewhere since then is not
    /// silently overwritten by the in-memory copy.
    disk_hash: u64,
    recovery: Option<(PathBuf, u64)>,
    /// Where links may lead: the document's git work tree, or the directory
    /// treemd was opened on. Set when a document is opened deliberately (at
    /// startup or from the file picker), not when a link is followed.
    link_root: PathBuf,
    pub links_in_view: Vec<Link>, // Links in currently displayed content
    pub link_picker: LinkPickerState,

    // File picker state
    pub file_picker: FilePickerState,
    pub startup_needs_file_picker: bool, // True if started without file arg
    pub file_picker_dir: Option<PathBuf>, // Custom directory for file picker
    pub show_hidden: bool,               // Whether to show hidden (dot) files and directories

    pub file_history: Vec<FileState>,   // Back navigation stack
    pub file_future: Vec<FileState>,    // Forward navigation stack (for undo back)
    pub status_message: Option<String>, // Temporary status message to display
    pub status_message_time: Option<Instant>, // When the status message was set

    // Interactive element navigation
    pub interactive_state: InteractiveState,

    // Cell editing state
    pub(crate) cell_edit_cursor: usize,
    cell_edit_range: std::ops::Range<usize>,
    cell_edit_revision: u64,
    pub cell_edit_value: String,          // Current value being edited
    pub cell_edit_original_value: String, // Original value before editing (for undo)
    pub cell_edit_row: usize,             // Row being edited
    pub cell_edit_col: usize,             // Column being edited
    /// The cell exactly as written between its pipes, which undo restores.
    cell_edit_original_source: String,

    // Pending edits buffer (for safe editing with explicit save)
    pub pending_edits: Vec<PendingEdit>, // Stack of uncommitted edits

    // Persistent clipboard for Linux X11 compatibility
    // On Linux, the clipboard instance must stay alive to serve paste requests
    clipboard: Option<arboard::Clipboard>,

    // Configuration persistence
    config: Config,
    pub(crate) color_mode: ColorMode,

    // Pending file to open in external editor (set by link following, consumed by main loop)
    pub pending_editor_file: Option<PathBuf>,

    // Raw source view toggle
    pub show_raw_source: bool,

    // Pending file creation (for confirm dialog)
    pub pending_file_create: Option<PathBuf>,
    pub pending_file_create_message: Option<String>,

    /// In-document search (/ + n/N).
    pub doc_search: DocSearchState,

    /// Command palette (`:`).
    pub(crate) tools: Tools,
    pub command_palette: CommandPaletteState,

    // Customizable keybindings
    pub keybindings: Keybindings,
    /// The mode the last key was dispatched in. A custom multi-key sequence
    /// must not stay half-entered when the user changes modes between keys.
    last_keybinding_mode: Option<KeybindingMode>,

    // Pending navigation (for confirm save dialog when navigating with unsaved changes)
    pub pending_navigation: Option<PendingNavigation>,

    // Terminal graphics protocol picker (with fallback font size)
    pub picker: Option<ratatui_image::picker::Picker>,

    // Shared resize/encode worker. StatefulImage rendering stays non-blocking.
    downloads: super::downloads::Downloads,
    image_worker: Option<ImageWorker>,

    // Cached image protocols keyed by resolved path (avoids re-decoding from disk every frame)
    /// Decoded image protocols. Bounded LRU cache: access-ordered, with
    /// the oldest entries evicted when capacity is reached. Keeping recently
    /// seen images survives navigation between sections so the user doesn't
    /// pay the decode cost on every back-and-forth.
    pub(crate) image_protocol_cache: IndexMap<PathBuf, AsyncProtocol>,
    /// First-frame previews evicted along with their protocols.
    pub(crate) thumbnails: std::collections::HashMap<PathBuf, super::image_cache::Thumbnail>,
    /// The file each cached image was decoded from, as it was then, so a
    /// replaced image is decoded again rather than shown as it used to be.
    image_stamps: std::collections::HashMap<PathBuf, FileStamp>,
    /// Images that failed to decode, and the file as it was then, so a bad
    /// image is not decoded again on every section change.
    image_failures: std::collections::HashMap<PathBuf, FileStamp>,
    /// Images queued on the worker to decode, and the file as it was when
    /// asked, so each is asked for once.
    pub(crate) image_decoding: std::collections::HashMap<PathBuf, FileStamp>,
    /// The images the current section shows, which eviction leaves alone.
    image_section: HashSet<PathBuf>,

    // Streaming inline GIF state, keyed with the corresponding protocol cache.
    // Unlike the modal viewer this retains only the compositing canvas, keeping
    // long README recordings memory-bounded.

    // Image modal viewing state (path, current frame, GIF playback).
    pub image_modal: ImageModalState,

    // Native iTerm2 GIF playback. The original file is transferred after the
    // Ratatui frame is flushed, so no large OSC payload enters a buffer cell.
    iterm_animation_target: Option<ItermAnimationTarget>,
    iterm_animation_staged: Option<ItermAnimationPlacement>,
    iterm_animation_sent: Option<ItermAnimationPlacement>,
    iterm_animation_failed: bool,

    // Image rendering control (can be disabled via config or CLI)
    pub images_enabled: bool,

    // Mermaid diagram rendering cache: source hash → rendered protocol
    #[cfg(all(feature = "mermaid", unix))]
    /// Each diagram encoded once at its natural size, in rows, so scrolling
    /// only moves it: kitty sends the image once and places it by text.
    pub(crate) mermaid_protocol_cache: IndexMap<u64, ratatui_image::sliced::SlicedProtocol>,
    #[cfg(all(feature = "mermaid", unix))]
    pub mermaid_render_errors: HashMap<u64, String>,
    /// Lays diagrams out off the UI thread; started by the first diagram.
    #[cfg(all(feature = "mermaid", unix))]
    mermaid_worker: Option<crate::tui::mermaid::MermaidWorker>,
    /// Diagrams queued on the worker for the current width, by source hash.
    #[cfg(all(feature = "mermaid", unix))]
    pub(crate) mermaid_pending: HashSet<u64>,
    #[cfg(all(feature = "mermaid", unix))]
    pub mermaid_last_render_width: u32,
    /// Whether diagrams were last drawn for a dark theme.
    #[cfg(all(feature = "mermaid", unix))]
    pub mermaid_last_dark: bool,
    /// Width/theme epoch for diagram requests. Results from an older epoch
    /// are stale even when their source hash and width still match.
    #[cfg(all(feature = "mermaid", unix))]
    pub mermaid_generation: u64,
    /// Terminal row count for each rendered mermaid image, derived from pixel height / font height.
    #[cfg(all(feature = "mermaid", unix))]
    pub mermaid_placeholder_rows: HashMap<u64, usize>,
    /// What of the section on screen is drawn as pictures, which decides
    /// the rows its images and diagrams are given.
    pub(crate) pictures: crate::tui::interactive::Pictures,
    /// Set when that has changed since the section was laid out: a diagram's
    /// size arrived, or an image or a diagram could not be drawn.
    pub(crate) pictures_stale: bool,

    // LaTeX detection state
    pub latex_detected: bool,
    pub latex_hint_shown: bool,
}

#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub level: usize,
    pub text: String,
    pub expanded: bool,
    pub has_children: bool, // Track if this heading has children in the tree
    pub heading_index: Option<usize>, // Index into Document::headings
}

impl App {
    pub fn new(
        document: Document,
        filename: String,
        file_path: PathBuf,
        config: Config,
        color_mode: ColorMode,
        images_enabled: bool,
    ) -> Self {
        let tree = document.build_tree();
        let collapsed_headings = HashSet::new();
        let heading_keys = heading_keys(&document);
        let mut outline_items = Self::flatten_tree(&tree, &collapsed_headings, &heading_keys);

        // Add document overview entry if there's preamble content or no headings
        let has_preamble = Self::has_preamble_content(&document);
        if has_preamble || document.headings.is_empty() || config.ui.outline_popup {
            outline_items.insert(
                0,
                OutlineItem {
                    level: 0, // Level 0 for document overview (renders without # prefix)
                    text: DOCUMENT_OVERVIEW.to_string(),
                    expanded: true,
                    has_children: !outline_items.is_empty(),
                    heading_index: None,
                },
            );
        }

        let mut outline_state = ListState::default();
        if !outline_items.is_empty() {
            outline_state.select(Some(0));
        }

        let content_lines = document.content.lines().count();

        // Load theme from config, apply color mode, then apply custom colors
        let current_theme = config.theme_name();
        let theme = Theme::for_terminal(current_theme, color_mode)
            .with_custom_colors(&config.theme, color_mode);

        // Load sublime color scheme directory
        let code_theme_dir = config.code_theme_dir_path();
        // Load sublime color scheme name (for code highlighting)
        let code_theme = config.code_theme_for(current_theme).to_string();
        // Code block background: unset falls back to the code theme's own, and
        // the literal "none" turns it off for anyone who prefers code to sit on
        // the terminal background. Quantizing for 256-color terminals is left
        // to the highlighter, which does the same for every token color.
        let code_block_bg = match config.theme.code_block_bg.as_ref() {
            None => CodeBlockBackground::FromTheme,
            Some(crate::config::ColorValue::Named(name)) if name.eq_ignore_ascii_case("none") => {
                CodeBlockBackground::Off
            }
            Some(value) => match value.to_color() {
                Some(c) => CodeBlockBackground::Color(c),
                None => CodeBlockBackground::FromTheme,
            },
        };

        // Load outline width from config
        let outline_width = config.ui.outline_width;

        // Detect if config has a custom (non-standard) outline width
        // Standard values: 20, 30, 40 - anything else is a custom power-user setting
        let config_has_custom_outline_width =
            outline_width != 20 && outline_width != 30 && outline_width != 40;

        // Load keybindings from config (before config is moved)
        let keybindings = config.keybindings();
        // Anything wrong with the config file. It was printed too, but before
        // the alternate screen, where nobody saw it.
        let config_warning = config
            .warnings
            .first()
            .map(|first| match config.warnings.len() {
                1 => format!("⚠ config: {first}"),
                n => format!("⚠ config: {first} (and {} more)", n - 1),
            });

        // Picker detection must happen after entering the alternate screen.
        // A single worker then services every protocol without blocking draws.
        let picker = images_enabled.then(Self::init_picker).flatten();
        let image_worker = picker.as_ref().map(|_| ImageWorker::new());
        let disk_hash = content_hash(document.content.as_bytes());
        let link_root = link_root_for(&file_path, config.security.trust_piped_documents);
        let latex_detected = crate::tui::ui::util::contains_latex(&document.content);

        Self {
            document,
            document_revision: 0,
            filename,
            tree,
            outline_state,
            focus: if config.ui.outline_popup {
                Focus::Content
            } else {
                Focus::Outline
            },
            outline_items,
            content_scroll: 0,
            content_height: content_lines,
            content_viewport_height: 20, // Default, will be updated by UI on first render
            overlay: None,
            targets: Targets::default(),
            drag: None,
            selecting: None,
            text_press: None,
            text_dragging: false,
            text_selection: None,
            selection_origin: None,
            hover: None,
            hover_cell: None,
            help_scroll: 0,
            help_max_scroll: u16::MAX,
            help_page: 1,
            outline_search: OutlineSearch::Off,
            search_query: String::new(),
            highlighter: SyntaxHighlighter::new(
                &code_theme,
                code_theme_dir,
                code_block_bg,
                color_mode,
            ),
            show_outline: !config.ui.outline_popup,
            outline_popup: config.ui.outline_popup,
            popup_return_row: 0,
            pending_popup_scroll: None,
            section_highlight: None,
            show_heading_markers: config.ui.outline_heading_markers,
            code_fences: config.content.code_fences,
            mouse_capture: true,
            outline_width,
            config_has_custom_outline_width,
            bookmark_position: None,
            heading_keys,
            collapsed_headings,
            filter_by_todos: false,
            current_theme,
            theme,
            theme_picker_selected: 0,
            theme_picker_original: None,
            previous_selection: None,
            metrics_dirty: true,

            // Link following state
            mode: AppMode::Normal,
            mode_before_dialog: AppMode::Normal,
            count_prefix: None,
            current_file_path: file_path,
            file_path_changed: false,
            content_cache: Default::default(),
            content_view: Default::default(),
            pending_element_scroll: false,
            pending_scroll_restore: None,
            disk_hash,
            recovery: None,
            link_root,
            links_in_view: Vec::new(),
            link_picker: LinkPickerState::default(),

            // File picker state
            file_picker: FilePickerState::default(),
            startup_needs_file_picker: false,
            file_picker_dir: None,
            show_hidden: false,

            file_history: Vec::new(),
            file_future: Vec::new(),
            status_message: config_warning,
            status_message_time: None,

            // Interactive element navigation
            interactive_state: InteractiveState::new(),

            // Cell editing state
            cell_edit_cursor: 0,
            cell_edit_range: 0..0,
            cell_edit_revision: 0,
            cell_edit_value: String::new(),
            cell_edit_original_value: String::new(),
            cell_edit_original_source: String::new(),
            cell_edit_row: 0,
            cell_edit_col: 0,

            // Pending edits buffer
            pending_edits: Vec::new(),

            // Initialize persistent clipboard (None if unavailable)
            clipboard: arboard::Clipboard::new().ok(),

            // Configuration persistence
            config,
            color_mode,

            // Pending editor file
            pending_editor_file: None,

            // Raw source view (off by default)
            show_raw_source: false,

            // Pending file creation (for confirm dialog)
            pending_file_create: None,
            pending_file_create_message: None,

            // Document search state
            doc_search: DocSearchState::default(),

            // Command palette state
            tools: Tools::default(),
            command_palette: CommandPaletteState::default(),

            // Customizable keybindings (loaded from config)
            // Note: keybindings() called before config is moved into struct
            keybindings,
            last_keybinding_mode: None,

            // Pending navigation (for confirm save dialog)
            pending_navigation: None,

            // Terminal graphics protocol picker with fallback (like figif)
            // Only initialize if images are enabled
            picker,

            downloads: Default::default(),
            image_worker,

            // Cached image protocols (populated after index_elements)
            thumbnails: Default::default(),
            image_protocol_cache: IndexMap::new(),
            image_stamps: std::collections::HashMap::new(),
            image_failures: std::collections::HashMap::new(),
            image_decoding: std::collections::HashMap::new(),
            image_section: HashSet::new(),

            // Image modal viewing state (path, GIF playback, etc.)
            image_modal: ImageModalState::default(),

            iterm_animation_target: None,
            iterm_animation_staged: None,
            iterm_animation_sent: None,
            iterm_animation_failed: false,

            // Image rendering control
            images_enabled,

            // Mermaid diagram cache
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_protocol_cache: IndexMap::new(),
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_render_errors: HashMap::new(),
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_worker: None,
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_pending: HashSet::new(),
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_last_render_width: 0,
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_last_dark: false,
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_generation: 0,
            #[cfg(all(feature = "mermaid", unix))]
            mermaid_placeholder_rows: HashMap::new(),
            pictures: Default::default(),
            pictures_stale: false,

            // LaTeX detection
            latex_detected,
            latex_hint_shown: false,
        }
    }

    /// Update the content viewport height (called by UI when terminal size is known)
    pub fn set_viewport_height(&mut self, height: u16) {
        self.content_viewport_height = height.max(1); // Ensure at least 1 to avoid divide-by-zero
    }

    /// Maximum scroll offset: stops when last line is at bottom of viewport
    pub fn max_content_scroll(&self) -> usize {
        self.content_height
            .saturating_sub(self.content_viewport_height as usize)
    }

    /// Put the view back on `row` once the section is laid out again.
    ///
    /// The scroll is in rows of the wrapped text, which exist only once a
    /// frame has laid the section out. Restored at once, after a reload or
    /// on going back to a file, it was held to the number of lines in the
    /// source, so in a section of long paragraphs the view jumped up, to
    /// the top when the paragraphs were few.
    pub(crate) fn restore_scroll(&mut self, row: usize) {
        self.pending_scroll_restore = Some(row);
    }

    /// Apply a scroll asked for by [`Self::restore_scroll`], against the
    /// layout of the frame being drawn.
    pub(crate) fn apply_scroll_restore(&mut self) {
        if let Some(row) = self.pending_scroll_restore.take() {
            self.content_scroll = row.min(self.max_content_scroll());
        }
    }

    /// Scroll content down by one line
    fn scroll_content_down(&mut self) {
        let max_scroll = self.max_content_scroll();
        let new_scroll = self.content_scroll.saturating_add(1);
        if new_scroll <= max_scroll {
            self.content_scroll = new_scroll;
        }
    }

    /// Scroll content up by one line
    fn scroll_content_up(&mut self) {
        let new_scroll = self.content_scroll.saturating_sub(1);
        self.content_scroll = new_scroll;
    }

    /// Toggle between raw source view and rendered markdown view
    pub fn toggle_raw_source(&mut self) {
        self.show_raw_source = !self.show_raw_source;
        // Raw vs rendered changes the line count of the displayed content.
        self.metrics_dirty = true;
        let msg = if self.show_raw_source {
            "Raw source view enabled"
        } else {
            "Rendered view enabled"
        };
        self.set_status_message(msg);
    }

    /// Set an informational status message that auto-expires after a few
    /// seconds. Messages assigned directly to `status_message` (without a
    /// timestamp) are treated as sticky and dismissed on the next keypress.
    pub fn set_status_message(&mut self, msg: &str) {
        self.status_message = Some(msg.to_string());
        self.status_message_time = Some(Instant::now());
    }

    /// How long a timed status message has left, zero once it has expired,
    /// or `None` when there is no timed message.
    pub fn status_message_expires_in(&self) -> Option<Duration> {
        const STATUS_MESSAGE_TIMEOUT: Duration = Duration::from_secs(3);

        self.status_message.as_ref()?;
        self.status_message_time
            .map(|time| STATUS_MESSAGE_TIMEOUT.saturating_sub(time.elapsed()))
    }

    /// Clear status message if it has expired
    pub fn clear_expired_status_message(&mut self) {
        if self.status_message_expires_in() == Some(Duration::ZERO) {
            self.status_message = None;
            self.status_message_time = None;
        }
    }

    /// Dismiss a sticky status message (one set without a timestamp, e.g.
    /// errors). Called on the next keypress so errors stay visible until the
    /// user acts, while timed info messages expire on their own.
    pub fn dismiss_sticky_status_message(&mut self) {
        if self.status_message.is_some() && self.status_message_time.is_none() {
            self.status_message = None;
        }
    }

    /// Delete the trailing whitespace-delimited word from a string (Ctrl+W).
    fn delete_last_word(s: &mut String) {
        while s.chars().last().is_some_and(char::is_whitespace) {
            s.pop();
        }
        while s.chars().last().is_some_and(|c| !c.is_whitespace()) {
            s.pop();
        }
    }

    /// The text field that typed keys go to in the current keybinding
    /// mode, if it has one. Typing, pasting and Backspace all ask here, so
    /// none of them can reach a field the keys are not read for.
    pub(crate) fn text_input(&self) -> Option<TextInput> {
        Some(match self.current_keybinding_mode() {
            KeybindingMode::Search => TextInput::OutlineSearch,
            KeybindingMode::DocSearch if self.doc_search.active => TextInput::DocSearch,
            KeybindingMode::LinkSearch => TextInput::LinkSearch,
            KeybindingMode::FileSearch => TextInput::FileSearch,
            KeybindingMode::CommandPalette => TextInput::CommandPalette,
            KeybindingMode::CellEdit => TextInput::CellEdit,
            _ => return None,
        })
    }

    fn text_input_value(&mut self, input: TextInput) -> &mut String {
        match input {
            TextInput::OutlineSearch => &mut self.search_query,
            TextInput::DocSearch => &mut self.doc_search.query,
            TextInput::LinkSearch => &mut self.link_picker.query,
            TextInput::FileSearch => &mut self.file_picker.query,
            TextInput::CommandPalette => &mut self.command_palette.query,
            TextInput::CellEdit => &mut self.cell_edit_value,
        }
    }

    /// Bring what depends on `input`'s text up to date: the filtered
    /// outline, the matches, or the filtered links, files or commands.
    fn text_input_changed(&mut self, input: TextInput) {
        match input {
            TextInput::OutlineSearch => self.filter_outline(),
            TextInput::DocSearch => self.update_doc_search_matches(),
            TextInput::LinkSearch => self.update_link_filter(),
            TextInput::FileSearch => self.update_file_filter(),
            TextInput::CommandPalette => self.filter_commands(),
            TextInput::CellEdit => {}
        }
    }

    /// Cursor offsets are byte indices at grapheme boundaries. Recheck the
    /// boundary after insertion because combining characters can join text.
    fn normalize_cell_cursor(&mut self) {
        use unicode_segmentation::UnicodeSegmentation;
        let value = &self.cell_edit_value;
        if self.cell_edit_cursor >= value.len() {
            self.cell_edit_cursor = value.len();
        } else {
            self.cell_edit_cursor = value
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .find(|&i| i >= self.cell_edit_cursor)
                .unwrap_or(value.len());
        }
    }

    pub(crate) fn cell_cursor_key(&mut self, key: KeyCode, mods: KeyModifiers) -> bool {
        use unicode_segmentation::UnicodeSegmentation;
        if self.text_input() != Some(TextInput::CellEdit) || !mods.is_empty() {
            return false;
        }
        let value = &mut self.cell_edit_value;
        let at = self.cell_edit_cursor;
        let next = || at + value[at..].graphemes(true).next().map_or(0, str::len);
        match key {
            KeyCode::Home => self.cell_edit_cursor = 0,
            KeyCode::End => self.cell_edit_cursor = value.len(),
            KeyCode::Left => {
                self.cell_edit_cursor = value[..at]
                    .grapheme_indices(true)
                    .next_back()
                    .map_or(0, |(i, _)| i)
            }
            KeyCode::Right => self.cell_edit_cursor = next(),
            KeyCode::Delete => {
                value.replace_range(at..next(), "");
                self.normalize_cell_cursor();
            }
            _ => return false,
        }
        true
    }

    /// Append `text` to `input`'s value, up to its length limit. Control
    /// characters other than tab are not text and are dropped.
    fn push_text_input(&mut self, input: TextInput, text: impl IntoIterator<Item = char>) {
        if input == TextInput::CellEdit {
            let text: String = text
                .into_iter()
                .filter(|c| !c.is_control() || *c == '\t')
                .collect();
            self.cell_edit_value
                .insert_str(self.cell_edit_cursor, &text);
            self.cell_edit_cursor += text.len();
            self.normalize_cell_cursor();
            return;
        }
        let limit = input.max_len();
        let value = self.text_input_value(input);
        for c in text {
            if c.is_control() && c != '\t' {
                continue;
            }
            if value.len() + c.len_utf8() > limit {
                break;
            }
            value.push(c);
        }
    }

    /// Route a text edit to the field the keys are read for (outline
    /// search, doc search, link search, file search, command palette, cell
    /// edit). Returns true if a field consumed it.
    pub fn apply_text_input_edit(&mut self, edit: TextInputEdit) -> bool {
        let Some(input) = self.text_input() else {
            return false;
        };
        match edit {
            TextInputEdit::Insert(c) => self.push_text_input(input, [c]),
            TextInputEdit::Clear => {
                self.text_input_value(input).clear();
                if input == TextInput::CellEdit {
                    self.cell_edit_cursor = 0;
                }
            }
            TextInputEdit::DeleteWord if input == TextInput::CellEdit => {
                let tail = self.cell_edit_value.split_off(self.cell_edit_cursor);
                Self::delete_last_word(&mut self.cell_edit_value);
                self.cell_edit_cursor = self.cell_edit_value.len();
                self.cell_edit_value.push_str(&tail);
                self.normalize_cell_cursor();
            }
            TextInputEdit::DeleteWord => Self::delete_last_word(self.text_input_value(input)),
        }
        self.text_input_changed(input);
        true
    }

    /// Insert a bracketed paste into the active single-line input.
    ///
    /// Newlines and tabs become spaces and other control characters are
    /// dropped, so pasted terminal escape sequences can never become commands.
    /// Filters are recomputed once for the complete paste rather than once per
    /// character. The field's length limit holds for a paste as for typing;
    /// a paste could make a query of any length.
    pub fn apply_text_input_paste(&mut self, pasted: &str) -> bool {
        let Some(input) = self.text_input() else {
            return false;
        };
        let text = pasted.chars().map(|character| match character {
            '\r' | '\n' | '\t' => ' ',
            character => character,
        });
        self.push_text_input(input, text);
        self.text_input_changed(input);
        true
    }

    /// Backspace in a text field.
    pub(super) fn text_input_backspace(&mut self) {
        match self.text_input() {
            // In the file picker, Backspace on an empty query goes up a
            // directory.
            Some(TextInput::FileSearch) if self.file_picker.query.is_empty() => {
                self.file_picker_parent_dir();
            }
            Some(TextInput::CellEdit) => {
                let end = self.cell_edit_cursor;
                self.cell_cursor_key(KeyCode::Left, KeyModifiers::NONE);
                self.cell_edit_value
                    .replace_range(self.cell_edit_cursor..end, "");
                self.normalize_cell_cursor();
            }
            Some(input) => {
                self.text_input_value(input).pop();
                self.text_input_changed(input);
            }
            // An applied document search still takes Backspace, which edits
            // its query, as it always has.
            None if self.mode == AppMode::DocSearch => {
                self.doc_search.query.pop();
                self.update_doc_search_matches();
            }
            None => {}
        }
    }

    /// Accumulate a digit into the vim-style count prefix
    /// Returns true if the digit was handled as a count prefix
    pub fn accumulate_count_digit(&mut self, digit: char) -> bool {
        if let Some(d) = digit.to_digit(10) {
            let current = self.count_prefix.unwrap_or(0);
            // Limit to reasonable count (max 9999)
            let new_count = current
                .saturating_mul(10)
                .saturating_add(d as usize)
                .min(9999);
            self.count_prefix = Some(new_count);
            true
        } else {
            false
        }
    }

    /// Get and consume the count prefix, returning at least 1
    pub fn take_count(&mut self) -> usize {
        self.count_prefix.take().unwrap_or(1)
    }

    /// Clear the count prefix without consuming it
    pub fn clear_count(&mut self) {
        self.count_prefix = None;
    }

    /// Check if there's an active count prefix
    pub fn has_count(&self) -> bool {
        self.count_prefix.is_some()
    }

    /// Update content height based on current selection and reset scroll if selection changed.
    ///
    /// The expensive line-counting only runs when the selection or the
    /// underlying content has changed (signalled by `metrics_dirty`). The
    /// render loop calls this every frame; without gating, a large section
    /// would be re-scanned 60+ times per second during animations.
    pub fn update_content_metrics(&mut self) {
        let current_selection = self.outline_state.selected().map(|i| {
            self.outline_items
                .get(i)
                .and_then(|item| item.heading_index)
        });
        let selection_changed = current_selection != self.previous_selection;

        // In popup mode the same document stays on screen and the popup only
        // scrolls it, so its elements need indexing only on the first frame.
        if selection_changed && self.outline_popup && self.previous_selection.is_some() {
            self.previous_selection = current_selection;
            self.scroll_to_popup_selection();
        } else if selection_changed {
            // Reset content scroll when selection changes
            self.content_scroll = 0;
            self.previous_selection = current_selection;

            // Per-element state (a table's cursor, an expanded `<details>`)
            // is keyed by the element's place in its section, so another
            // section's element in the same place inherited it: a cursor on
            // a cell its table does not have, a block shown expanded.
            self.interactive_state.element_states.clear();

            // Reindex interactive elements for the new section
            let content_text = self.displayed_section_content().to_string();

            use crate::parser::content::parse_content;
            let blocks = parse_content(&content_text, 0);
            self.index_interactive_elements(&blocks);
            self.populate_image_cache();
        }

        if selection_changed || self.metrics_dirty {
            let content_text = self.current_section_content();
            let content_lines = content_text.lines().count();
            self.content_height = content_lines;
            self.metrics_dirty = false;
        }
    }

    pub fn toggle_help(&mut self) {
        if self.overlay == Some(Overlay::Help) {
            self.overlay = None;
        } else {
            self.help_scroll = 0; // Reset scroll when opening help
            self.overlay = Some(Overlay::Help);
        }
    }

    pub fn scroll_help_down(&mut self) {
        self.help_scroll = self.help_scroll.saturating_add(1).min(self.help_max_scroll);
    }

    pub fn scroll_help_up(&mut self) {
        self.help_scroll = self.help_scroll.saturating_sub(1);
    }

    /// Scroll help popup down by a page
    pub fn scroll_help_page_down(&mut self) {
        let page_size = self.help_page.saturating_sub(1).max(1);
        self.help_scroll = self
            .help_scroll
            .saturating_add(page_size)
            .min(self.help_max_scroll);
    }

    /// Scroll help popup up by a page
    pub fn scroll_help_page_up(&mut self) {
        let page_size = self.help_page.saturating_sub(1).max(1);
        self.help_scroll = self.help_scroll.saturating_sub(page_size);
    }

    // ========== Document Search Methods ==========

    pub fn scroll_page_down(&mut self) {
        let page = usize::from(self.content_viewport_height.saturating_sub(2).max(1));
        if self.focus == Focus::Content {
            let new_scroll = self.content_scroll.saturating_add(page);
            self.content_scroll = new_scroll.min(self.max_content_scroll());
        } else {
            self.page_outline(page as isize);
        }
    }

    pub fn scroll_page_up(&mut self) {
        let page = usize::from(self.content_viewport_height.saturating_sub(2).max(1));
        if self.focus == Focus::Content {
            self.content_scroll = self.content_scroll.saturating_sub(page);
        } else {
            self.page_outline(-(page as isize));
        }
    }

    pub fn toggle_focus(&mut self) {
        if self.outline_popup {
            self.toggle_outline();
            return;
        }

        if self.show_outline {
            self.focus = match self.focus {
                Focus::Outline => Focus::Content,
                Focus::Content => Focus::Outline,
            };
        }
    }

    /// With two panes, both directions lead to the other pane.
    pub fn toggle_focus_back(&mut self) {
        self.toggle_focus();
    }

    /// Toggle terminal mouse capture.
    ///
    /// With capture on, the scroll wheel drives navigation but the terminal
    /// cannot perform native click-drag text selection. Turning it off releases
    /// the mouse to the terminal so the user can select and copy arbitrary text;
    /// turning it back on restores scroll-wheel navigation. Capture changes are
    /// best-effort — terminals that reject the command simply keep their state.
    pub fn toggle_mouse_capture(&mut self) {
        use crossterm::ExecutableCommand;
        use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
        use std::io::stdout;

        self.mouse_capture = !self.mouse_capture;
        if self.mouse_capture {
            let _ = stdout().execute(EnableMouseCapture);
            self.set_status_message("Mouse capture: ON (scroll navigation)");
        } else {
            let _ = stdout().execute(DisableMouseCapture);
            self.set_status_message("Mouse capture: OFF (drag to select text)");
        }
    }

    // ========== Command Palette ==========

    /// The current section as the content pane shows it: with frontmatter and
    /// LaTeX hidden as configured, unless the raw source is on.
    ///
    /// Everything that refers to a block by its index, the interactive
    /// index, the renderer, and the edits that act on a selected element,
    /// has to parse this same text. The index used to parse the unfiltered
    /// section while the renderer drew the filtered one, so with frontmatter
    /// hidden the pointer marked one link while Enter followed another.
    pub(crate) fn displayed_section_content(&mut self) -> std::sync::Arc<String> {
        self.displayed_section().1
    }

    /// [`Self::displayed_section_content`], with a key that changes when
    /// the text may have.
    ///
    /// The key is the document's revision and the section's place in it,
    /// not the text. Keyed on the text, every frame copied the section out
    /// of the document and hashed it, and the renderer hashed it again for
    /// its own key: three passes over a whole large document for each row
    /// scrolled.
    pub(crate) fn displayed_section(&mut self) -> (u64, std::sync::Arc<String>) {
        use std::hash::{Hash, Hasher};

        let section = self.current_section_range();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (
            self.document_revision,
            &section,
            self.show_raw_source,
            self.frontmatter_filter_active(),
            self.latex_filter_active(),
            self.should_latex_aggressive(),
        )
            .hash(&mut hasher);
        let key = hasher.finish();
        if let Some((cached, text)) = &self.content_cache.displayed
            && *cached == key
        {
            return (key, std::sync::Arc::clone(text));
        }
        let raw = self.document.content[section].to_string();
        let text = std::sync::Arc::new(self.filter_for_display(raw));
        self.content_cache.displayed = Some((key, std::sync::Arc::clone(&text)));
        (key, text)
    }

    /// [`Self::displayed_section_content`] without the cache, for callers
    /// that only borrow the app.
    fn compute_displayed_section(&self) -> String {
        self.filter_for_display(self.current_section_content())
    }

    fn filter_for_display(&self, raw: String) -> String {
        if self.show_raw_source {
            raw
        } else {
            crate::tui::ui::util::filter_content(
                &raw,
                self.frontmatter_filter_active(),
                self.latex_filter_active(),
                self.should_latex_aggressive(),
            )
        }
    }

    /// Get the content for the currently selected section, or the full
    /// document if no heading is selected. In popup mode the content is
    /// always the whole document: moving in the popup scrolls it instead of
    /// switching sections.
    fn current_section_content(&self) -> String {
        self.document.content[self.current_section_range()].to_string()
    }

    /// The heading whose section the content pane shows, by its index in
    /// the document: the selected one, or none when the pane shows the whole
    /// document, which with the outline a popup it always does, whatever is
    /// selected in the popup.
    ///
    /// Everything that reads or edits the text on screen asks here. Asking
    /// for the selection instead, with a heading left selected under the
    /// whole document, a task outside that heading was "not found", a table
    /// was counted from the wrong line, and frontmatter came out of hiding.
    pub(crate) fn shown_heading_index(&self) -> Option<usize> {
        if self.outline_popup {
            return None;
        }
        self.selected_heading_index()
            .filter(|&index| index < self.document.headings.len())
    }

    /// Get the source line number (1-indexed) for the currently selected heading.
    ///
    /// Returns None if no heading is selected or if the selection is the document overview.
    pub fn selected_heading_source_line(&self) -> Option<u32> {
        // Over the whole document, the heading the top of the screen is in.
        if self.outline_popup && !self.show_outline {
            let line = self
                .heading_at_row(self.content_scroll)
                .and_then(|index| self.document.headings.get(index))
                .map_or(1, |heading| self.line_of_offset(heading.offset) + 1);
            return u32::try_from(line).ok();
        }

        let selected_text = self.selected_heading_text()?;

        // Document overview doesn't have a source line
        if selected_text == DOCUMENT_OVERVIEW {
            return Some(1); // Return line 1 for document overview
        }

        let heading = self.document.headings.get(self.selected_heading_index()?)?;
        let offset = heading.offset.min(self.document.content.len());
        let before = &self.document.content[..offset];
        let line = before.chars().filter(|&c| c == '\n').count() + 1;
        Some(line as u32)
    }

    /// The file line, from 1, that the displayed section's text starts on.
    ///
    /// Elements count lines in the displayed text, which starts at the
    /// section's first non-blank line, past hidden frontmatter in the
    /// overview. Counting from the line after the heading put the editor one
    /// line or more above the element.
    fn displayed_text_first_line(&self) -> usize {
        let content = &self.document.content;
        let start = match self.shown_heading_index() {
            Some(index) => {
                let end = self.document.section_end(index);
                let body = self.document.body_start(index).min(end);
                let text = &content[body..end];
                body + (text.len() - text.trim_start().len())
            }
            None if self.frontmatter_filter_active() => {
                crate::parser::frontmatter_range(content).map_or(0, |range| range.end)
            }
            None => 0,
        };
        1 + content[..start].matches('\n').count()
    }

    /// Sync previous_selection to current selection (prevents spurious scroll resets)
    pub fn sync_previous_selection(&mut self) {
        self.previous_selection = self.outline_state.selected().map(|i| {
            self.outline_items
                .get(i)
                .and_then(|item| item.heading_index)
        });
    }

    pub fn toggle_theme_picker(&mut self) {
        if self.overlay == Some(Overlay::ThemePicker) {
            // Closing picker - restore original theme if set (user pressed Esc)
            if let Some(original) = self.theme_picker_original.take() {
                self.apply_theme_preview(original);
            }
            self.overlay = None;
        } else {
            // Opening picker - store current theme and set selection
            self.theme_picker_original = Some(self.current_theme);
            self.theme_picker_selected = ThemeName::all()
                .position(|theme| theme == self.current_theme)
                .unwrap_or(0);
            self.overlay = Some(Overlay::ThemePicker);
        }
    }

    /// Apply a theme preview (doesn't save to config). With the code theme
    /// on `auto`, code blocks follow the theme too.
    fn apply_theme_preview(&mut self, theme_name: ThemeName) {
        let code_theme_changes = self.config.code_theme_for(theme_name)
            != self.config.code_theme_for(self.current_theme);
        self.current_theme = theme_name;
        self.theme = Theme::for_terminal(theme_name, self.color_mode)
            .with_custom_colors(&self.config.theme, self.color_mode);
        if code_theme_changes {
            let code_theme = self.config.code_theme_for(theme_name).to_string();
            self.highlighter.set_theme(&code_theme);
        }
    }

    /// Move the theme picker by `step`, previewing the theme it lands on.
    fn step_theme_picker(&mut self, step: isize) {
        let count = ThemeName::all().count();
        let next = self
            .theme_picker_selected
            .saturating_add_signed(step)
            .min(count - 1);
        if next != self.theme_picker_selected {
            self.theme_picker_selected = next;
            if let Some(theme) = ThemeName::all().nth(next) {
                self.apply_theme_preview(theme);
            }
        }
    }

    pub fn theme_picker_next(&mut self) {
        self.step_theme_picker(1);
    }

    pub fn theme_picker_previous(&mut self) {
        self.step_theme_picker(-1);
    }

    pub fn apply_selected_theme(&mut self) {
        // Theme is already applied via preview, just save to config and close
        self.theme_picker_original = None; // Clear so toggle doesn't restore
        self.overlay = None;

        // Save to config (silently ignore errors)
        let _ = self.config.set_theme(self.current_theme);
    }

    /// Get the editor configuration for external file editing
    pub fn editor_config(&self) -> opensesame::EditorConfig {
        self.config.editor.clone()
    }

    // ===== File Picker Methods =====

    /// Check if frontmatter should be hidden (from config)
    pub fn should_hide_frontmatter(&self) -> bool {
        self.config.content.hide_frontmatter
    }

    /// Check if LaTeX should be hidden (from config)
    pub fn should_hide_latex(&self) -> bool {
        self.config.content.hide_latex
    }

    /// Whether frontmatter is hidden from what is displayed: `hide_frontmatter`
    /// is on and the whole document is shown, the only text that can start
    /// with frontmatter. Applied to a section, it took a section opening
    /// with a `---` rule for frontmatter and hid it up to the next rule.
    fn frontmatter_filter_active(&self) -> bool {
        self.should_hide_frontmatter() && self.shown_heading_index().is_none()
    }

    /// Whether LaTeX is filtered from this document: `hide_latex` is on and
    /// the document has LaTeX in it. Run on an ordinary document, the filter
    /// ate dollar signs, backslashed paths and indentation.
    pub fn latex_filter_active(&self) -> bool {
        self.should_hide_latex() && self.latex_detected
    }

    /// Check if aggressive LaTeX filtering is enabled (from config)
    pub fn should_latex_aggressive(&self) -> bool {
        self.config.content.latex_aggressive
    }
}

#[cfg(test)]
mod heading_identity_tests {
    use super::*;
    use crate::keybindings::Action;

    const CHANGELOG: &str = "# One\n\n## Added\n\n- a\n\n# Two\n\n## Added\n\n- b\n\n# Three\n\n## Child\n\n### Deep\n\ntext\n";

    fn app() -> App {
        App::new(
            crate::parser::parse_markdown(CHANGELOG),
            "CHANGELOG.md".into(),
            PathBuf::from("CHANGELOG.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        )
    }

    fn outline(app: &App) -> Vec<&str> {
        app.outline_items
            .iter()
            .map(|item| item.text.as_str())
            .collect()
    }

    /// Collapse was keyed by heading text, so collapsing one `# One` made
    /// every heading with its name collapse: here the two `## Added` share
    /// a name, and collapsing the first `# One`'s does not touch `# Two`'s.
    #[test]
    fn collapsing_a_heading_leaves_its_namesakes_alone() {
        let mut app = app();
        app.focus = Focus::Outline;
        let first_one = outline(&app).iter().position(|t| *t == "One").unwrap();
        app.select_outline_index(first_one);
        app.collapse();
        assert_eq!(
            outline(&app),
            ["One", "Two", "Added", "Three", "Child", "Deep"]
        );
    }

    /// Anchors were searched in the visible outline rows only, so a heading
    /// under a collapsed one was not found, and `#added-1` never reached
    /// the second `## Added`.
    #[test]
    fn anchors_reach_collapsed_and_repeated_headings() {
        let mut app = app();
        app.collapse_all();
        app.jump_to_anchor("deep").unwrap();
        assert_eq!(app.selected_heading_text(), Some("Deep"));

        app.jump_to_anchor("added-1").unwrap();
        assert_eq!(app.selected_heading_index(), Some(3));
    }

    /// A link copied from GitHub keeps `_` (`#snake_case`), which treemd's
    /// own slugs drop, so it was "not found" whatever the config said.
    #[test]
    fn github_anchors_are_followed_in_either_style() {
        let mut app = App::new(
            crate::parser::parse_markdown("# Intro\n## snake_case\n## Other\n"),
            "t.md".into(),
            PathBuf::from("t.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.jump_to_anchor("snake_case").unwrap();
        assert_eq!(app.selected_heading_text(), Some("snake_case"));
        app.jump_to_anchor("other").unwrap();
        app.jump_to_anchor("snakecase").unwrap();
        assert_eq!(app.selected_heading_text(), Some("snake_case"));
    }

    /// In interactive mode `g` and `G` moved the outline, switching section
    /// under the selected element; they move between elements now.
    #[test]
    fn first_and_last_in_interactive_mode_pick_elements() {
        let mut app = App::new(
            crate::parser::parse_markdown(
                "# A\n\n[one](a.md)\n\n[two](b.md)\n\n[three](c.md)\n\n# B\n",
            ),
            "t.md".into(),
            PathBuf::from("t.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.select_outline_index(0);
        app.enter_interactive_mode();
        let count = app.interactive_state.elements.len();
        assert!(count >= 3);

        app.execute_action(Action::Last);
        assert_eq!(app.interactive_state.current_index, Some(count - 1));
        assert_eq!(app.selected_heading_text(), Some("A"));
        app.execute_action(Action::First);
        assert_eq!(app.interactive_state.current_index, Some(0));
        assert_eq!(app.selected_heading_text(), Some("A"));
    }

    /// Element lines count from the first line of the displayed text, after
    /// the blank lines below the heading; counted from the heading's next
    /// line, `e` opened the editor above the element.
    #[test]
    fn the_editor_opens_on_the_element_line() {
        let mut app = App::new(
            crate::parser::parse_markdown("# A\n\n\n[link](a.md)\n"),
            "t.md".into(),
            PathBuf::from("t.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.select_outline_index(0);
        app.enter_interactive_mode();
        assert_eq!(app.interactive_element_source_line(), Some(4));
    }

    /// In help, `G` moved the outline behind the popup.
    #[test]
    fn last_in_help_scrolls_help() {
        let mut app = app();
        app.select_outline_index(0);
        app.overlay = Some(Overlay::Help);
        app.help_max_scroll = 40;
        app.execute_action(Action::Last);
        assert_eq!(app.help_scroll, 40);
        assert_eq!(app.selected_heading_text(), Some("One"));
    }
}

#[cfg(test)]
mod display_filter_tests {
    use super::*;

    fn app_with(content: &str) -> App {
        App::new(
            crate::parser::parse_markdown(content),
            "note.md".into(),
            PathBuf::from("note.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        )
    }

    /// A section opening with a `---` rule was taken for frontmatter and
    /// hidden up to the next rule.
    #[test]
    fn a_rule_at_the_top_of_a_section_is_content() {
        let mut app = app_with("# Title\n\n---\n\nImportant text here.\n\n---\n\nMore text.\n");
        app.select_outline_index(0);
        assert!(
            app.displayed_section_content()
                .contains("Important text here.")
        );
    }

    /// With LaTeX hidden by default, the filter ran on every document and
    /// collapsed indentation, so a nested list displayed flat and a checkbox
    /// toggle mapped to the wrong item.
    #[test]
    fn a_document_without_latex_is_displayed_as_written() {
        let body = "- [ ] top one\n  - [ ] sub a\n- [ ] costs $5 and $10";
        let mut app = app_with(&format!("# Tasks\n\n{body}\n"));
        app.select_outline_index(0);
        assert!(app.config.content.hide_latex);
        assert_eq!(app.displayed_section_content().as_str(), body);
    }
}
