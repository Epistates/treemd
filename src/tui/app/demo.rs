//! Capture a walkthrough using only disposable copies of the current docs.
use super::{App, AppMode, Focus, ImageWorker, Target, TextInputEdit, handle_mouse};
use crate::keybindings::Action::*;
use crate::tui::{terminal_compat::ColorMode, ui};
use crossterm::event::{
    KeyModifiers,
    MouseButton::Left,
    MouseEvent,
    MouseEventKind::{self, Down, Drag, Up},
};
use ratatui::{Terminal, backend::TestBackend};
use ratatui_image::picker::{Picker, ProtocolType};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthStr;

struct Demo {
    app: App,
    dir: PathBuf,
    terminal: Terminal<TestBackend>,
    frames: Vec<serde_json::Value>,
    pointer: Option<(u16, u16)>,
    zoom: f64,
}

impl Demo {
    fn draw(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.process_image_results();
            self.terminal
                .draw(|frame| ui::render(frame, &mut self.app))
                .unwrap();
            let picker = &mut self.app.file_picker;
            let preview_pending = picker.preview_visible
                && picker
                    .selected_path()
                    .is_some_and(|path| picker.preview.get(path).is_none());
            picker.poll_preview();
            if !preview_pending && !self.app.has_pending_image_work() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "preview or image worker timed out"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn frame(&mut self, seconds: f64, key: &str, label: &str) {
        self.draw();
        let name = format!("screen-{}.svg", self.frames.len());
        let svg = ui::screenshots::svg(self.terminal.backend().buffer(), self.app.picker.as_ref());
        if self.app.is_image_modal_open()
            || matches!(self.app.selected_heading_text(), Some("Themes" | "Images"))
                && key == "Click"
        {
            assert!(svg.contains("<image "), "missing picture in {name}");
        }
        fs::write(self.dir.join(&name), svg).unwrap();
        self.frames.push(serde_json::json!({
            "src": name, "seconds": seconds, "key": key, "label": label,
            "pointer": self.pointer.take(), "file": self.app.filename, "zoom": self.zoom,
        }));
    }

    fn locate(&mut self, text: &str) -> (u16, u16) {
        self.draw();
        let buffer = self.terminal.backend().buffer();
        let mut rows = Vec::new();
        for y in 0..buffer.area.height {
            let row: String = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect();
            if let Some(at) = row.find(text) {
                return (row[..at].width() as u16, y);
            }
            rows.push(row);
        }
        panic!("Missing {text:?} in\n{}", rows.join("\n"));
    }

    fn mouse(&mut self, kind: MouseEventKind, at: (u16, u16), modifiers: KeyModifiers) {
        let event = MouseEvent {
            kind,
            column: at.0,
            row: at.1,
            modifiers,
        };
        if let (Some(action), _) = handle_mouse(&mut self.app, event) {
            self.app.execute_action(action);
        }
        self.pointer = Some(at);
    }

    fn click(&mut self, text: &str) {
        let at = self.locate(text);
        self.click_at(at);
    }

    // Click the padding so the pointer leaves the cell text readable.
    fn click_cell(&mut self, text: &str) {
        let (x, y) = self.locate(text);
        self.click_at((x + text.width() as u16 + 1, y));
    }

    fn click_at(&mut self, at: (u16, u16)) {
        self.mouse(Down(Left), at, KeyModifiers::NONE);
        self.mouse(Up(Left), at, KeyModifiers::NONE);
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.app.apply_text_input_edit(TextInputEdit::Insert(c));
        }
    }

    fn type_frames(&mut self, text: &str, key: &str, label: &str) {
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            self.app.apply_text_input_edit(TextInputEdit::Insert(c));
            self.frame(if chars.peek().is_some() { 0.125 } else { 1.1 }, key, label);
        }
    }
}

fn capture_table(d: &mut Demo) {
    let original = "Move through headings in the outline";
    let replacement = "Browse headings";
    d.click("Navigate a");
    d.frame(1.2, "Click", "Jump to the shortcut table");
    d.click_cell("Action");
    assert_eq!(d.app.tools.inspector.sort, Some((1, false)));
    d.frame(1.8, "Click", "Sort by the Action column");
    for (inline, label) in [
        (false, "Expand the table"),
        (true, "Return to the same cell inline"),
    ] {
        d.app.execute_action(ExploreTable);
        assert_eq!(d.app.tools.inspector.inline, inline);
        assert_eq!(
            d.app.table_copy_text(CopyTableCell).as_deref(),
            Some(original)
        );
        d.frame(if inline { 1.5 } else { 2.0 }, "z", label);
    }

    // Fit the document pane and stop the crop at a whole terminal row.
    let pane = d.app.targets.area(Target::Pane(Focus::Content)).unwrap();
    let screen = d.terminal.backend().buffer().area;
    let visible_rows = screen.height * pane.width / screen.width;
    d.zoom = f64::from(screen.height) / f64::from(visible_rows);
    d.click("/ Filter");
    assert!(d.app.tools.inspector.filtering);
    d.frame(0.6, "Click", "Find shortcuts for headings");
    d.type_frames("heading", "Type", "Find shortcuts for headings");
    d.app.execute_action(ConfirmAction);
    assert!(!d.app.tools.inspector.filtering);
    d.locate("3/10 rows");
    d.frame(1.6, "Enter", "Three matches, with original row numbers");
    d.click_cell(original);
    d.frame(1.2, "Click", "Select row 1");
    d.click_cell(original);
    assert!(d.app.editing_explorer());
    d.frame(0.8, "Click", "Edit the cell in place");
    d.app.apply_text_input_edit(TextInputEdit::Clear);
    d.frame(0.5, "Ctrl + U", "Edit the cell in place");
    d.type_frames(replacement, "Type", "Edit the cell in place");
    // Moving from M to B should sort this same source row above both other matches.
    assert_eq!(d.app.command_palette.selected, 2);
    d.app.execute_action(ConfirmAction);
    assert!(!d.app.pending_edits.is_empty());
    assert_eq!(d.app.command_palette.selected, 0);
    assert_eq!(
        d.app.table_copy_text(CopyTableCell).as_deref(),
        Some(replacement)
    );
    d.frame(1.9, "Enter", "Row 1 moves to the top");
    d.zoom = 1.0;
    d.app.execute_action(UndoEdit);
    assert!(d.app.pending_edits.is_empty());
    assert_eq!(d.app.command_palette.query, "heading");
    assert_eq!(d.app.command_palette.selected, 2);
    assert_eq!(
        d.app.table_copy_text(CopyTableCell).as_deref(),
        Some(original)
    );
    d.frame(1.6, "Ctrl + Z", "Undo without losing the filter");
    d.app.execute_action(ExitMode);
    d.frame(1.1, "Esc", "Return to the full table");
}

#[test]
#[ignore = "writes the README animation frames"]
fn capture_readme_demo() {
    let Some(dir) = std::env::var_os("TREEMD_DEMO").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("treemd");
    for path in [
        "README.md",
        "CHANGELOG.md",
        "docs/reference.md",
        "docs/operations.md",
        "docs/QUERY_LANGUAGE.md",
        "assets/themes.png",
    ] {
        let dest = root.join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(path, dest).unwrap();
    }
    let path = root.join("README.md");
    let mut app = App::new(
        crate::parser::parse_markdown(&fs::read_to_string(&path).unwrap()),
        "README.md".into(),
        path,
        crate::Config::default(),
        ColorMode::Rgb,
        false,
    );
    let mut picker = Picker::halfblocks();
    picker.set_protocol_type(ProtocolType::Iterm2);
    app.picker = Some(picker);
    app.image_worker = Some(ImageWorker::new());
    app.images_enabled = true;
    let mut d = Demo {
        app,
        dir,
        terminal: Terminal::new(TestBackend::new(108, 30)).unwrap(),
        frames: vec![],
        pointer: None,
        zoom: 1.0,
    };
    d.click("Quick start");
    d.pointer = None;
    d.frame(1.3, "j / k", "Browse the README by heading");
    d.app.execute_action(OpenCommandPalette);
    d.frame(0.85, ":", "Open the command palette");
    for c in ["o", "p", "e", "n"] {
        d.type_text(c);
        d.frame(
            if c == "n" { 0.85 } else { 0.17 },
            ":open",
            "Find the file picker by name",
        );
    }
    d.app.execute_action(ConfirmAction);
    assert_eq!(d.app.mode, AppMode::FilePicker);
    assert_eq!(d.app.effective_picker_dir(), root);
    d.frame(1.5, "Enter", "Browse Markdown files and folders");
    d.click("docs/");
    d.frame(0.8, "Click", "Select the docs folder");
    d.app.execute_action(FollowLink);
    assert_eq!(d.app.effective_picker_dir(), root.join("docs"));
    d.frame(1.4, "Enter", "Explore the documentation");
    d.app.execute_action(LinkSearch);
    d.type_text("query");
    assert_eq!(d.app.file_picker_item_count(), 1);
    d.frame(1.4, "/ query", "Filter files by name");
    d.app.execute_action(FollowLink);
    assert_eq!(d.app.current_file_path, root.join("docs/QUERY_LANGUAGE.md"));
    d.frame(1.4, "Enter", "Open the query language guide");
    d.click("Quick Reference");
    assert_eq!(d.app.selected_heading_text(), Some("Quick Reference"));
    d.frame(1.8, "Click", "Find the query examples");
    d.app.execute_action(OpenFilePicker);
    d.frame(0.9, "o", "Start from the current file’s folder");
    d.app.execute_action(ParentDirectory);
    assert_eq!(d.app.effective_picker_dir(), root);
    d.frame(1.2, "Backspace", "Move up to the project root");
    d.app.execute_action(ExitMode);
    d.app.execute_action(GoBack);
    assert_eq!(d.app.current_file_path, root.join("README.md"));
    d.frame(1.2, "b", "Return to your place in the README");
    d.app.execute_action(GoForward);
    assert_eq!(d.app.selected_heading_text(), Some("Quick Reference"));
    d.frame(1.5, "F", "Go forward to the examples");
    d.app.execute_action(GoBack);
    assert_eq!(d.app.selected_heading_text(), Some("Quick start"));
    d.frame(1.0, "b", "Resume reading Quick start");
    d.app.execute_action(ToggleExpand);
    d.frame(0.85, "Enter", "Fold a section");
    d.app.execute_action(ToggleExpand);
    d.app.execute_action(SetBookmark);
    d.frame(1.1, "m", "Bookmark Quick start");
    d.app.execute_action(EnterSearchMode);
    d.frame(0.5, "s", "Filter the outline");
    for query in ["i", "n", "s", "t"] {
        d.type_text(query);
        d.frame(0.25, &d.app.search_query.clone(), "Filter the outline");
    }
    d.app.execute_action(ExitMode);
    let command = "cargo install treemd --locked";
    let (x, y) = d.locate(command);
    d.frame(1.2, "Esc", "Keep the matching section in view");
    d.mouse(Down(Left), (x, y), KeyModifiers::NONE);
    for i in (1..command.len() as u16).step_by(3) {
        d.mouse(Drag(Left), (x + i, y), KeyModifiers::NONE);
        d.frame(1.0 / 12.0, "Drag", "Select just the command");
    }
    assert_eq!(d.app.selected_text().as_deref(), Some(command));
    // Finish without sending anything to the host clipboard.
    d.app.finish_text_selection();
    d.frame(1.2, "Release", "A mouse selection copies on release");
    d.app.execute_action(ExitMode);
    d.app.execute_action(JumpToBookmark);
    d.frame(1.0, "'", "Jump back to the bookmark");
    d.app.execute_action(EnterDocSearch);
    d.type_text("table");
    d.frame(1.4, "/ table", "Search inside the section");
    d.app.execute_action(ExitMode);
    capture_table(&mut d);
    let bar = d.app.targets.area(Target::Divider).unwrap();
    d.mouse(Down(Left), (bar.x, 10), KeyModifiers::NONE);
    for offset in [2, 4, 6, 8, 10, 12] {
        d.mouse(Drag(Left), (bar.x + offset, 10), KeyModifiers::NONE);
        d.frame(0.125, "Drag", "Resize the outline");
    }
    d.mouse(Up(Left), (bar.x + 12, 10), KeyModifiers::NONE);
    d.frame(0.7, "Release", "The table reflows to fit");
    d.click("Edit a local");
    d.frame(1.0, "Click", "Visit the interactive checklist");
    d.click("☐ Copy an install");
    d.locate("☑ Copy an install");
    d.frame(1.4, "Click", "Tick a task and save it immediately");
    d.app.execute_action(EnterLinkFollowMode);
    d.frame(1.2, "f", "List links in the current section");
    d.app.execute_action(ExitMode);
    let link = d.locate("theme gallery");
    d.mouse(MouseEventKind::Moved, link, KeyModifiers::NONE);
    d.frame(1.0, "Hover", "Inspect a local link");
    d.mouse(Down(Left), link, KeyModifiers::CONTROL);
    assert!(d.app.current_file_path.ends_with("docs/reference.md"));
    d.frame(
        1.7,
        "Ctrl + click",
        "Follow the link into the reference guide",
    );
    d.app.execute_action(EnterInteractiveMode);
    d.frame(0.8, "i", "Select the inline image");
    d.app.execute_action(InteractiveActivate);
    d.frame(1.2, "Enter", "Browse the image gallery");
    d.app.execute_action(ConfirmAction);
    assert!(d.app.is_image_modal_open());
    d.frame(2.2, "Enter", "View the theme gallery full screen");
    d.app.close_image_modal();
    d.app.execute_action(ExitMode);
    d.click("Images");
    assert_eq!(d.app.selected_heading_text(), Some("Images"));
    d.frame(2.0, "Click", "Render a Mermaid flowchart in the terminal");
    d.app.execute_action(ToggleRawSource);
    d.frame(1.5, "r", "Inspect the Markdown source");
    d.app.execute_action(ToggleRawSource);
    d.app.execute_action(ToggleThemePicker);
    d.frame(0.8, "t", "Preview themes on the open document");
    for _ in 0..3 {
        d.app.execute_action(ThemePickerNext);
        d.frame(0.75, "j", "Preview themes on the open document");
    }
    d.app.execute_action(ToggleThemePicker);
    d.app.execute_action(GoBack);
    d.frame(1.2, "b", "Go back to the README");
    d.click("Edit a local");
    d.pointer = None;
    d.frame(1.3, "e", "Open this heading directly in your editor");
    let super::ActionResult::RunEditor(file, Some(line)) = d.app.execute_action(OpenInEditor)
    else {
        panic!("expected an editor request with a source line");
    };
    assert_eq!(file, root.join("README.md"));
    let source = fs::read_to_string(file).unwrap();
    let start = line as usize - 1;
    assert_eq!(source.lines().nth(start), Some("### Edit a local file"));
    d.frames.push(serde_json::json!({
        "file": "README.md", "key": "Editor", "label": "Start editing at the selected source line",
        "seconds": 2.5, "line": line, "source": source.lines().skip(start).take(13).collect::<Vec<_>>()
    }));
    fs::write(
        d.dir.join("frames.json"),
        serde_json::to_vec_pretty(&d.frames).unwrap(),
    )
    .unwrap();
}
