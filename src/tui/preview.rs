//! A single background read for the file picker. Scrolling past files never
//! builds up a queue, and a late result cannot replace a newer selection.
use super::app::FilePickerState;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

const LIMIT: u64 = 128 * 1024;

#[derive(Debug)]
pub(super) struct Outline {
    pub headings: Vec<(usize, usize, String)>,
    pub partial: bool,
    pub lines: usize,
}

fn read_outline(path: &Path) -> io::Result<Outline> {
    let mut options = std::fs::File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    let partial = bytes.len() > LIMIT as usize;
    if partial {
        // Don't present half a heading or split a multibyte character.
        bytes.truncate(bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1));
    }
    let source = String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData)?;
    let doc = crate::parser::parse_owned(source);
    let lines = doc.content.lines().count();
    let headings = doc
        .heading_lines()
        .into_iter()
        .zip(doc.headings)
        .map(|(line, h)| {
            (
                line,
                h.level,
                h.text.chars().filter(|c| !c.is_control()).collect(),
            )
        })
        .collect();
    Ok(Outline {
        headings,
        partial,
        lines,
    })
}

#[derive(Debug)]
pub(super) enum Contents {
    Document(Outline),
    Folder { names: Vec<String>, partial: bool },
    Unavailable,
}

fn read_contents(path: &Path, hidden: bool) -> io::Result<Contents> {
    let kind = path.symlink_metadata()?.file_type();
    if kind.is_file() {
        return read_outline(path).map(Contents::Document);
    }
    if !kind.is_dir() {
        return Ok(Contents::Unavailable);
    }
    let (files, dirs, partial) = FilePickerState::scan(path, hidden, 512)?;
    let name = |p: PathBuf| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
    };
    let names = files
        .into_iter()
        .map(name)
        .chain(dirs.into_iter().map(|dir| format!("{}/", name(dir))))
        .collect();
    Ok(Contents::Folder { names, partial })
}

#[derive(Default, Debug)]
pub(crate) struct Preview {
    ready: Option<(PathBuf, Contents)>,
    pending: Option<(Option<PathBuf>, JoinHandle<Contents>)>,
}

impl Preview {
    pub(super) fn get(&self, path: &Path) -> Option<&Contents> {
        self.ready
            .as_ref()
            .filter(|(p, _)| p == path)
            .map(|(_, contents)| contents)
    }

    pub(super) fn clear(&mut self) {
        self.ready = None;
        if let Some((path, _)) = &mut self.pending {
            *path = None;
        }
    }
}

impl FilePickerState {
    pub(super) fn selected_path(&self) -> Option<&Path> {
        let row = self.selected?;
        if let Some(&index) = self.filtered_file_indices.get(row) {
            return self.files.get(index).map(PathBuf::as_path);
        }
        let index = *self
            .filtered_dir_indices
            .get(row - self.filtered_file_indices.len())?;
        self.dirs.get(index).map(PathBuf::as_path)
    }

    /// Called by the event loop, never by the renderer.
    pub(super) fn poll_preview(&mut self) -> bool {
        if !self.preview_visible {
            self.preview.clear();
            return false;
        }
        if let Some((_, job)) = &self.preview.pending {
            if !job.is_finished() {
                return false;
            }
            let (path, job) = self.preview.pending.take().unwrap();
            if let Some(path) = path
                && self.selected_path() == Some(&path)
            {
                self.preview.ready = Some((path, job.join().unwrap_or(Contents::Unavailable)));
                return true;
            }
        }
        let Some(path) = self.selected_path() else {
            return false;
        };
        if self.preview.get(path).is_some() {
            return false;
        }
        let path = path.to_owned();
        let source = path.clone();
        let hidden = self.show_hidden;
        match thread::Builder::new()
            .name("picker-preview".into())
            .spawn(move || read_contents(&source, hidden).unwrap_or(Contents::Unavailable))
        {
            Ok(job) => self.preview.pending = Some((Some(path), job)),
            Err(_) => {
                self.preview.ready = Some((path, Contents::Unavailable));
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_keeps_complete_lines_and_ignores_fenced_headings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("document.md");
        let text = format!("## Visible\n~~~\n# Hidden\n~~~\n# {}", "界".repeat(50000));
        std::fs::write(&file, text).unwrap();
        let outline = read_outline(&file).unwrap();
        assert!(outline.partial);
        assert_eq!(outline.headings, [(1, 2, "Visible".into())]);
    }

    #[test]
    fn folder_preview_respects_hidden_files_and_does_not_recurse() {
        let dir = tempfile::tempdir().unwrap();
        for file in ["a.md", ".hidden.md", "skip.txt"] {
            std::fs::write(dir.path().join(file), "").unwrap();
        }
        std::fs::create_dir(dir.path().join("child")).unwrap();
        let Contents::Folder { names, partial } = read_contents(dir.path(), false).unwrap() else {
            panic!("expected folder")
        };
        assert_eq!(names, ["a.md", "child/"]);
        assert!(!partial);
    }

    #[test]
    fn moving_while_a_read_is_pending_only_displays_the_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut picker = FilePickerState::default();
        for name in ["first.md", "second.md"] {
            let file = dir.path().join(name);
            std::fs::write(&file, format!("# {name}")).unwrap();
            picker.files.push(file);
        }
        picker.filtered_file_indices = vec![1, 0];
        picker.selected = Some(0);
        picker.preview_visible = true;
        assert!(!picker.poll_preview());
        picker.selected = Some(1);
        let start = std::time::Instant::now();
        while !picker.poll_preview() {
            assert!(start.elapsed().as_secs() < 5);
            thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(picker.preview.get(&picker.files[1]).is_none());
        let Some(Contents::Document(outline)) = picker.preview.get(&picker.files[0]) else {
            panic!("expected document")
        };
        assert_eq!(outline.headings[0].2, "first.md");
    }
}
