//! The file picker.

use super::*;

/// File picker state — files and directories listing, search, selection.
#[derive(Debug, Default)]
pub struct FilePickerState {
    pub(crate) preview: crate::tui::preview::Preview,
    pub(crate) preview_visible: bool,
    pub(crate) show_hidden: bool,
    pub files: Vec<PathBuf>,
    pub dirs: Vec<PathBuf>,
    pub filtered_file_indices: Vec<usize>,
    pub filtered_dir_indices: Vec<usize>,
    /// Selected index into the combined dirs+files list.
    pub selected: Option<usize>,
    pub query: String,
    /// Whether the search input is active (cursor visible).
    pub active: bool,
}

impl FilePickerState {
    /// The picker and its one-level preview use the same visibility rules.
    pub(crate) fn scan(
        dir: &std::path::Path,
        hidden: bool,
        limit: usize,
    ) -> io::Result<(Vec<PathBuf>, Vec<PathBuf>, bool)> {
        let mut entries = std::fs::read_dir(dir)?;
        let mut files = Vec::new();
        let mut dirs = Vec::new();
        for entry in entries.by_ref().take(limit).flatten() {
            if !hidden && entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                dirs.push(entry.path());
            } else if kind.is_file() && crate::input::is_markdown_path(&entry.path()) {
                files.push(entry.path());
            }
        }
        files.sort();
        dirs.sort();
        Ok((files, dirs, entries.next().is_some()))
    }
}

impl App {
    /// Get the effective file picker directory (custom or cwd)
    /// The directory the file picker lists: the one it was moved to, else
    /// the open file's own, else the working directory. It used to be the
    /// working directory even with a file open elsewhere.
    pub fn effective_picker_dir(&self) -> PathBuf {
        self.file_picker_dir.clone().unwrap_or_else(|| {
            self.current_file_path
                .parent()
                .filter(|dir| self.current_file_path.is_file() && !dir.as_os_str().is_empty())
                .map(std::path::Path::to_path_buf)
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
        })
    }

    /// Navigate file picker to the given directory, clearing search and resetting selection
    pub(super) fn navigate_picker_to_dir(&mut self, dir: PathBuf) {
        self.file_picker_dir = Some(dir);
        self.file_picker.query.clear();
        self.scan_markdown_files(); // update_file_filter() resets selected_file_idx
    }

    /// Scan current directory for .md files and subdirectories (non-recursive, alphabetically sorted)
    pub fn scan_markdown_files(&mut self) {
        self.file_picker.preview.clear();
        self.file_picker.show_hidden = self.show_hidden;
        let dir = self.effective_picker_dir();
        let (files, dirs, _) =
            FilePickerState::scan(&dir, self.show_hidden, usize::MAX).unwrap_or_default();
        self.file_picker.files = files;
        self.file_picker.dirs = dirs;

        self.update_file_filter();
    }

    /// Update filtered file and directory lists based on search query
    pub fn update_file_filter(&mut self) {
        fn filter_by_name(paths: &[PathBuf], query: &str) -> Vec<usize> {
            paths
                .iter()
                .enumerate()
                .filter(|(_, path)| {
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .map(|name| name.to_lowercase().contains(query))
                        .unwrap_or(false)
                })
                .map(|(idx, _)| idx)
                .collect()
        }

        if self.file_picker.query.is_empty() {
            self.file_picker.filtered_file_indices = (0..self.file_picker.files.len()).collect();
            self.file_picker.filtered_dir_indices = (0..self.file_picker.dirs.len()).collect();
        } else {
            let query_lower = self.file_picker.query.to_lowercase();
            self.file_picker.filtered_file_indices =
                filter_by_name(&self.file_picker.files, &query_lower);
            self.file_picker.filtered_dir_indices =
                filter_by_name(&self.file_picker.dirs, &query_lower);
        }

        // Combined count: files + directories
        let combined_count = self.file_picker.filtered_file_indices.len()
            + self.file_picker.filtered_dir_indices.len();

        // Reset selection if current is out of bounds
        if let Some(sel) = self.file_picker.selected {
            if sel >= combined_count {
                self.file_picker.selected = if combined_count == 0 { None } else { Some(0) };
            }
        } else if combined_count > 0 {
            self.file_picker.selected = Some(0);
        }
    }

    /// Get the total number of items in the file picker (files + dirs)
    pub fn file_picker_item_count(&self) -> usize {
        self.file_picker.filtered_file_indices.len() + self.file_picker.filtered_dir_indices.len()
    }

    /// Navigate to parent directory in file picker
    pub fn file_picker_parent_dir(&mut self) {
        let current_dir = self.effective_picker_dir();
        if let Some(parent) = current_dir.parent() {
            self.navigate_picker_to_dir(parent.to_path_buf());
        }
    }

    /// Enter file picker mode
    pub fn enter_file_picker(&mut self) {
        self.scan_markdown_files();

        // `selected` indexes the filtered files first and the filtered
        // directories after them, not the unfiltered `files` vector. A query
        // left in the picker used to turn the current file's raw index into a
        // different row, and Enter opened that file.
        self.file_picker.selected = self
            .file_picker
            .filtered_file_indices
            .iter()
            .position(|&index| self.file_picker.files.get(index) == Some(&self.current_file_path))
            // Starting on no file, as bare `treemd` and `treemd .` do, the
            // first row is otherwise whichever name sorts first. README is
            // the document a reader means to start with.
            .or_else(|| {
                self.file_picker
                    .filtered_file_indices
                    .iter()
                    .position(|&index| {
                        self.file_picker
                            .files
                            .get(index)
                            .is_some_and(|path| crate::input::is_readme_path(path))
                    })
            })
            .or_else(|| (self.file_picker_item_count() > 0).then_some(0));

        self.mode = AppMode::FilePicker;
    }

    /// Select file from picker and load it (or navigate into directory)
    pub fn select_file_from_picker(&mut self) -> Result<(), String> {
        let selected_display_idx = self.file_picker.selected.ok_or("No file selected")?;
        let file_count = self.file_picker.filtered_file_indices.len();

        // Check if selection is in the directory range
        if selected_display_idx >= file_count {
            let dir_display_idx = selected_display_idx - file_count;
            let real_dir_idx = self
                .file_picker
                .filtered_dir_indices
                .get(dir_display_idx)
                .ok_or("Invalid directory selection")?;
            let dir_path = self.file_picker.dirs[*real_dir_idx].clone();
            self.navigate_picker_to_dir(dir_path);
            return Ok(());
        }

        let real_idx = self
            .file_picker
            .filtered_file_indices
            .get(selected_display_idx)
            .ok_or("Invalid selection")?;
        let file_path = self.file_picker.files[*real_idx].clone();

        // Don't reload if it's already the current file
        if file_path == self.current_file_path {
            self.mode = AppMode::Normal;
            self.file_picker.query.clear();
            self.file_picker.active = false;
            return Ok(());
        }

        // Ask about unsaved edits first, as following a link does. Opening the
        // file straight away left the edits pending against the new file, so
        // quitting reported them there and undo applied them to it.
        if self.has_unsaved_changes() {
            self.file_picker.query.clear();
            self.file_picker.active = false;
            self.pending_navigation = Some(PendingNavigation::OpenPicked(file_path));
            self.ask(AppMode::ConfirmSaveBeforeNav);
            return Ok(());
        }

        self.open_picked_file(file_path)
    }

    /// Open a file chosen in the file picker, recording the current one in
    /// the history.
    pub(super) fn open_picked_file(&mut self, file_path: PathBuf) -> Result<(), String> {
        // Read it before touching the history, so a file that fails to open
        // leaves no entry to go back to.
        let content = crate::input::read_file(&file_path)
            .map_err(|e| format!("Failed to read file: {}", e))?;
        let document = crate::parser::parse_owned(content);

        // Save current state to history
        self.save_to_history();

        let filename = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown.md")
            .to_string();

        self.load_document(document, filename, file_path);
        self.resume_position();
        self.link_root = link_root_for(
            &self.current_file_path,
            self.config.security.trust_piped_documents,
        );

        // Exit picker mode
        self.mode = AppMode::Normal;
        self.file_picker.query.clear();
        self.file_picker.active = false;

        Ok(())
    }

    /// Cycle to the next item in file picker (files + dirs)
    pub fn next_file(&mut self) {
        let total = self.file_picker_item_count();
        if self.mode == AppMode::FilePicker && total > 0 {
            self.file_picker.selected = Some(match self.file_picker.selected {
                Some(idx) => {
                    if idx >= total - 1 {
                        0 // Wrap to first
                    } else {
                        idx + 1
                    }
                }
                None => 0,
            });
        }
    }

    /// Cycle to the previous item in file picker (files + dirs)
    pub fn previous_file(&mut self) {
        let total = self.file_picker_item_count();
        if self.mode == AppMode::FilePicker && total > 0 {
            self.file_picker.selected = Some(match self.file_picker.selected {
                Some(idx) => {
                    if idx == 0 {
                        total - 1 // Wrap to last
                    } else {
                        idx - 1
                    }
                }
                None => 0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `selected` is a row in the filtered files followed by the filtered
    /// directories. It used to be assigned the current file's index in the
    /// unfiltered `files` vector, so a retained query selected another row.
    #[test]
    fn entering_with_a_filter_selects_the_current_files_filtered_row() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["a.md", "b.md", "target.md"] {
            std::fs::write(root.join(name), "# note\n").unwrap();
        }
        let current = root.join("target.md");
        let mut app = App::new(
            crate::parser::parse_markdown("# note\n"),
            "target.md".into(),
            current.clone(),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.file_picker.query = "target".to_string();

        app.enter_file_picker();

        assert_eq!(app.file_picker.filtered_file_indices, [2]);
        assert_eq!(app.file_picker.selected, Some(0));
        assert_eq!(app.mode, AppMode::FilePicker);
        app.select_file_from_picker().unwrap();
        assert_eq!(app.current_file_path, current);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn entering_on_a_directory_selects_readme_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["aaa.md", "README.md", "zzz.md"] {
            std::fs::write(root.join(name), "# note\n").unwrap();
        }
        let mut app = App::new(
            crate::parser::parse_markdown("# select a file\n"),
            "stdin".into(),
            root.join(crate::input::STDIN_PATH),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.file_picker_dir = Some(root.clone());

        app.enter_file_picker();

        let selected = app.file_picker.selected.unwrap();
        let real = app.file_picker.filtered_file_indices[selected];
        assert_eq!(app.file_picker.files[real], root.join("README.md"));
    }

    #[test]
    fn entering_on_an_open_file_keeps_it_selected_over_readme() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["guide.md", "README.md"] {
            std::fs::write(root.join(name), "# note\n").unwrap();
        }
        let current = root.join("guide.md");
        let mut app = App::new(
            crate::parser::parse_markdown("# note\n"),
            "guide.md".into(),
            current.clone(),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        app.file_picker_dir = Some(root);

        app.enter_file_picker();

        let selected = app.file_picker.selected.unwrap();
        let real = app.file_picker.filtered_file_indices[selected];
        assert_eq!(app.file_picker.files[real], current);
    }
}
