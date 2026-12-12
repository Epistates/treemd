//! Opt-in local session state. Recovery copies are ordinary Markdown files.
//! Never automatically replay a recovery copy over a user's document.
use super::*;
use std::io;
use std::path::Path;

#[derive(serde::Serialize, serde::Deserialize)]
struct Position {
    revision: u64,
    heading: Option<usize>,
    scroll: usize,
    bookmark: Option<usize>,
    folds: Vec<usize>,
}

fn state_dir() -> io::Result<PathBuf> {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|dir| dir.join("treemd"))
        .ok_or_else(|| io::Error::other("No local state directory"))
}

impl App {
    fn position_path(&self) -> Option<PathBuf> {
        if !self.config.session.remember_position || !self.current_file_path.is_absolute() {
            return None;
        }
        let key = content_hash(self.current_file_path.as_os_str().as_encoded_bytes());
        Some(state_dir().ok()?.join(format!("{key:016x}.json")))
    }

    fn position(&self) -> Position {
        Position {
            revision: self.disk_hash,
            heading: self.selected_heading_index(),
            scroll: self.content_scroll,
            bookmark: self
                .bookmark_position
                .as_ref()
                .and_then(|key| self.heading_keys.iter().position(|k| k == key)),
            folds: self
                .heading_keys
                .iter()
                .enumerate()
                .filter_map(|(i, key)| self.collapsed_headings.contains(key).then_some(i))
                .collect(),
        }
    }

    pub(crate) fn remember_position(&self) {
        if let Some(path) = self.position_path()
            && let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_ok()
            && let Ok(bytes) = serde_json::to_vec(&self.position())
            && bytes.len() <= 1024 * 1024
        {
            let _ = crate::fsutil::replace_private(&path, &bytes);
        }
    }

    pub(crate) fn resume_position(&mut self) {
        if let Some(path) = self.position_path()
            && let Ok(file) = std::fs::File::open(path)
            && let Ok(position) =
                serde_json::from_reader::<_, Position>(std::io::Read::take(file, 1024 * 1024))
        {
            self.restore_position(position);
        }
    }

    fn restore_position(&mut self, position: Position) {
        if position.revision != self.disk_hash {
            return;
        }
        self.collapsed_headings = position
            .folds
            .into_iter()
            .filter_map(|i| self.heading_keys.get(i).cloned())
            .collect();
        self.bookmark_position = position
            .bookmark
            .and_then(|i| self.heading_keys.get(i).cloned());
        self.rebuild_outline_items();
        if self.select_section(position.heading) {
            self.update_content_metrics();
            self.restore_scroll(position.scroll);
        }
    }

    /// One independently named copy per editing session, even when the
    /// same document is open twice. Only remove a copy we created.
    pub(crate) fn checkpoint(&mut self) {
        if !self.config.session.recovery {
            return;
        }
        if let Err(e) = self.checkpoint_in(state_dir) {
            self.set_status_message(&format!("Recovery copy failed: {e}"));
        }
    }

    pub(super) fn checkpoint_in(
        &mut self,
        dir: impl FnOnce() -> io::Result<PathBuf>,
    ) -> io::Result<()> {
        if !self.has_unsaved_changes() {
            if let Some((path, _)) = &self.recovery {
                if let Err(error) = std::fs::remove_file(path)
                    && error.kind() != io::ErrorKind::NotFound
                {
                    return Err(error);
                }
                self.recovery = None;
            }
            return Ok(());
        }
        if !self.current_file_path.is_absolute() {
            return Ok(());
        }
        if let Some((path, rev)) = &mut self.recovery {
            if *rev != self.document_revision {
                crate::fsutil::replace_private(path, self.document.content.as_bytes())?;
                *rev = self.document_revision;
            }
            return Ok(());
        }
        let dir = dir()?.join("recovery");
        std::fs::create_dir_all(&dir)?;
        let mut temp = tempfile::Builder::new()
            .prefix("draft-")
            .suffix(".md")
            .tempfile_in(&dir)?;
        std::io::Write::write_all(&mut temp, self.document.content.as_bytes())?;
        temp.as_file().sync_all()?;
        let path = temp.keep().map_err(|e| e.error)?.1;
        self.recovery = Some((path, self.document_revision));
        Ok(())
    }

    pub(super) fn save_copy(&self, name: &str) -> Result<PathBuf, String> {
        if name.is_empty() {
            return Err("Use :saveas NEW_PATH".into());
        }
        let path = Path::new(name);
        let path = if path.is_absolute() {
            path.to_owned()
        } else {
            std::env::current_dir()
                .map_err(|e| e.to_string())?
                .join(path)
        };
        crate::fsutil::create_new(&path, self.document.content.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_is_bound_to_the_saved_revision() {
        let make = |md| {
            App::new(
                crate::parse_markdown(md),
                "x.md".into(),
                "x.md".into(),
                Config::default(),
                ColorMode::Mono,
                false,
            )
        };
        let md = "# Alpha\n## Child\n# Beta\n";
        let mut original = make(md);
        original.collapse();
        original.select_by_heading_index(2);
        original.set_bookmark();
        let mut reopened = make(md);
        reopened.restore_position(original.position());
        assert_eq!(reopened.selected_heading_index(), Some(2));
        assert_eq!(reopened.collapsed_headings, original.collapsed_headings);
        assert_eq!(reopened.bookmark_position, original.bookmark_position);
        let mut changed = make("# Other");
        changed.restore_position(original.position());
        assert!(changed.bookmark_position.is_none());
    }

    #[test]
    fn saveas_accepts_a_path_with_spaces_and_leaves_the_source_open() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("new copy.md");
        let mut app = App::new(
            crate::parse_markdown("# Alpha"),
            "x.md".into(),
            "x.md".into(),
            Config::default(),
            ColorMode::Mono,
            false,
        );
        app.open_command_palette();
        app.apply_text_input_paste(&format!("saveas {}", copy.display()));
        app.execute_selected_command();
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "# Alpha");
        assert_eq!(app.current_file_path, Path::new("x.md"));
    }
}
