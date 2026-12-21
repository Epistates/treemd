//! Section inspectors share the palette cursor. Filtered entries always point
//! into the original data, never into another filtered or sorted projection.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Code,
    Table,
    Gallery,
    Tasks,
    Links,
    Diff,
    History,
}

impl Panel {
    pub(super) fn includes(self, item: &crate::tui::interactive::InteractiveElement) -> bool {
        use ElementType::*;
        match (self, &item.element_type) {
            (Self::Table, Table { .. }) => item.explorable_table(),
            (Self::Code, CodeBlock { .. })
            | (Self::Gallery, Image { .. })
            | (Self::Tasks, Checkbox { .. })
            | (Self::Links, Link { .. }) => true,
            _ => false,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Code => "Code inspector",
            Self::Table => "Table explorer",
            Self::Gallery => "Image gallery",
            Self::Tasks => "Task dashboard",
            Self::Links => "Link inspector",
            Self::Diff => "Diff viewer",
            Self::History => "Reading history",
        }
    }
}

#[derive(Default, Debug)]
pub(crate) struct Inspector {
    /// Both layouts share the same cursor, sort, filter and source rows.
    pub inline: bool,
    pub return_scroll: Option<usize>,
    pub filtering: bool,
    pub first_click: Option<(ratatui::layout::Position, std::time::Instant)>,
    pub elements: Vec<usize>,
    pub block: usize,
    pub column: usize,
    pub sort: Option<(usize, bool)>,
    pub mark: Option<usize>,
    pub(crate) pick: super::code_selection::CodeSelection,
    pub zoom: u16,
    pub offset: u16,
    pub alignments: Vec<crate::parser::output::Alignment>,
    pub widths: Vec<usize>,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub changes: Vec<(usize, String, String)>,
    pub code: Vec<String>,
    pub language: String,
    pub colored: Vec<ratatui::text::Line<'static>>,
}

impl Inspector {
    pub fn range(&self, line: usize) -> std::ops::RangeInclusive<usize> {
        let anchor = self.mark.unwrap_or(line);
        anchor.min(line)..=anchor.max(line)
    }
}

impl App {
    pub(crate) fn open_inline_table(&mut self, id: crate::tui::interactive::ElementId) {
        if !matches!(self.mode, AppMode::Normal | AppMode::Focused) || self.show_raw_source {
            return;
        }
        let Some(block) = self
            .interactive_state
            .elements
            .iter()
            .filter(|e| e.explorable_table())
            .position(|e| e.id == id)
        else {
            self.status_message =
                Some("Select a table in the document or an expanded section".into());
            return;
        };
        self.exit_interactive_mode();
        self.mode = AppMode::CommandPalette;
        self.command_palette.query.clear();
        self.tools.active = Tool::Inspect(Panel::Table);
        self.schedule_tool();
        self.prepare_inspector(Panel::Table, block);
        let v = &mut self.tools.inspector;
        v.inline = true;
        v.return_scroll = Some(self.content_scroll);
    }

    pub(crate) fn table_open(&self) -> bool {
        self.mode == AppMode::CommandPalette && self.tools.active == Tool::Inspect(Panel::Table)
    }

    pub(super) fn table_action(&mut self, action: Action) -> bool {
        use Action::*;
        if !self.table_open() {
            return false;
        }
        self.tools.inspector.first_click = None;
        self.tools.message = None;
        match action {
            ExitMode | ExitInteractiveMode => self.close_command_palette(),
            EnterSearchMode => self.tools.inspector.filtering = true,
            EditTableHeader => {
                let v = &self.tools.inspector;
                if self.tools.revision == self.document_revision
                    && let Some(&element) = v.elements.get(v.block)
                    && let Some(value) = v.headers.get(v.column).cloned()
                {
                    self.tools.message = self.begin_cell_edit(element, 0, v.column, &value).err();
                }
            }
            ExploreTable => {
                let v = &mut self.tools.inspector;
                v.return_scroll.get_or_insert(self.content_scroll);
                v.inline = !v.inline;
            }
            InteractiveNext => self.command_palette_next(),
            InteractivePrevious => self.command_palette_prev(),
            InteractiveLeft | InteractiveRight => {
                let v = &mut self.tools.inspector;
                v.column = if action == InteractiveLeft {
                    v.column.saturating_sub(1)
                } else {
                    (v.column + 1).min(v.headers.len().saturating_sub(1))
                };
            }
            InteractiveActivate | ConfirmAction => self.confirm_inspector(Panel::Table),
            CopyTableRow | CopyTableCell | CopyTableMarkdown => {
                if let Some(value) = self.table_copy_text(action) {
                    self.copy_inspected(&value);
                }
            }
            FocusNextWidget | FocusPreviousWidget | ToggleFocus | ToggleFocusBack
            | StartTextSelection | StartLineSelection => {
                let v = &self.tools.inspector;
                let index = v.elements.get(v.block).copied();
                self.close_command_palette();
                if let Some(index) = index {
                    self.focus_widget(index, false);
                }
                return false;
            }
            UndoEdit => {
                if let Err(error) = self.undo_last_edit() {
                    self.tools.message = Some(error);
                } else {
                    self.refresh_table();
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn table_copy_text(&self, action: Action) -> Option<String> {
        let v = &self.tools.inspector;
        if action == Action::CopyTableMarkdown {
            return (!v.headers.is_empty()).then(|| Self::format_table(&v.headers, &v.rows));
        }
        let p = &self.command_palette;
        let row = v.rows.get(*p.filtered.get(p.selected)?)?;
        if action == Action::CopyTableRow {
            Some(row.join("\t"))
        } else {
            row.get(v.column).cloned()
        }
    }

    pub(crate) fn inline_table_rows(&self) -> Option<(usize, usize)> {
        let v = &self.tools.inspector;
        if !v.inline {
            return None;
        }
        let id = self
            .interactive_state
            .elements
            .get(*v.elements.get(v.block)?)?
            .id;
        self.content_view.rows_of(id)
    }

    pub(super) fn prepare_inspector(&mut self, panel: Panel, block: usize) {
        use ElementType::*;
        if panel == Panel::History {
            self.record_heading();
        } else if panel != Panel::Diff {
            self.update_content_metrics();
            self.reindex_interactive_elements();
        }
        let mut view = Inspector::default();
        for (idx, item) in self.interactive_state.elements.iter().enumerate() {
            if panel.includes(item) {
                view.elements.push(idx);
            }
        }
        view.block = block.min(view.elements.len().saturating_sub(1));
        if let Some(&idx) = view.elements.get(view.block) {
            match &self.interactive_state.elements[idx].element_type {
                CodeBlock {
                    language, content, ..
                } => {
                    view.language = language.clone().unwrap_or_default();
                    view.code = content.split_inclusive('\n').map(str::to_owned).collect();
                    view.colored = self.highlighter.highlight_code(content, &view.language);
                }
                Table { .. } => {
                    if let Some(crate::parser::output::Block::Table {
                        headers,
                        rows,
                        alignments,
                    }) = self.table_block(idx)
                    {
                        view.widths = crate::tui::ui::table::measure(&headers, &rows);
                        view.alignments = alignments;
                        view.headers = headers;
                        view.rows = rows;
                    }
                }
                _ => {}
            }
        }
        if panel == Panel::Diff && self.has_unsaved_changes() {
            // Buffered cell edits cannot add a newline. Compare final lines,
            // coalescing repeated edits and leaving saved task toggles out.
            match self.content_without_pending_edits(&self.document.content) {
                Ok(base) => {
                    for (i, (old, new)) in
                        base.lines().zip(self.document.content.lines()).enumerate()
                    {
                        if old != new {
                            view.changes.push((i + 1, old.into(), new.into()));
                        }
                    }
                }
                Err(err) => self.tools.message = Some(err),
            }
        }
        self.tools.inspector = view;
        self.filter_inspector();
    }

    pub(super) fn filter_inspector(&mut self) {
        let Tool::Inspect(panel) = self.tools.active else {
            return;
        };
        if panel == Panel::Table {
            self.tools.message = None;
        }
        if panel == Panel::Code {
            self.tools.inspector.pick = Default::default();
            self.tools.inspector.mark = None;
            self.tools.message = None;
        }
        let v = &self.tools.inspector;
        let query = self.command_palette.query.to_lowercase();
        let matches = |s: &str| query.is_empty() || s.to_lowercase().contains(&query);
        let mut indices: Vec<usize> = match panel {
            Panel::Code => (0..v.code.len()).filter(|&i| matches(&v.code[i])).collect(),
            Panel::Table => (0..v.rows.len())
                .filter(|&i| v.rows[i].iter().any(|s| matches(s)))
                .collect(),
            Panel::Diff => (0..v.changes.len())
                .filter(|&i| matches(&v.changes[i].1) || matches(&v.changes[i].2))
                .collect(),
            Panel::History => self
                .tools
                .history
                .iter()
                .copied()
                .filter(|&i| {
                    self.document
                        .headings
                        .get(i)
                        .is_some_and(|h| matches(&h.text))
                })
                .collect(),
            _ => {
                v.elements
                    .iter()
                    .copied()
                    .filter(|&i| {
                        self.interactive_state.elements.get(i).is_some_and(|e| {
                            match &e.element_type {
                                ElementType::Image { alt, src, .. } => matches(alt) || matches(src),
                                ElementType::Checkbox {
                                    content, checked, ..
                                } => match query.as_str() {
                                    "[ ]" => !*checked,
                                    "[x]" => *checked,
                                    _ => matches(content),
                                },
                                ElementType::Link { link, .. } => {
                                    matches(&link.text) || matches(&link.target.as_str())
                                }
                                _ => false,
                            }
                        })
                    })
                    .collect()
            }
        };
        if let Some((col, desc)) = v.sort {
            let value = |i: usize| v.rows[i].get(col).map_or("", String::as_str);
            let number = |i| {
                value(i)
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
            };
            // Keep empty cells at the bottom in both directions.
            indices.sort_by_key(|&i| value(i).trim().is_empty());
            let end = indices.partition_point(|&i| !value(i).trim().is_empty());
            let indices = &mut indices[..end];
            // Preserve exact ordering for integer identifiers above 2^53.
            let integer = |i| value(i).trim().parse::<i128>().ok();
            if indices.iter().all(|&i| integer(i).is_some()) {
                if desc {
                    indices.sort_by_cached_key(|&i| std::cmp::Reverse(integer(i)));
                } else {
                    indices.sort_by_cached_key(|&i| integer(i));
                }
            } else if indices.iter().all(|&i| number(i).is_some()) {
                indices.sort_by(|&i, &j| {
                    let order = number(i)
                        .partial_cmp(&number(j))
                        .unwrap_or(std::cmp::Ordering::Equal);
                    if desc { order.reverse() } else { order }
                });
            } else if desc {
                indices.sort_by_cached_key(|&i| std::cmp::Reverse(value(i).to_lowercase()));
            } else {
                indices.sort_by_cached_key(|&i| value(i).to_lowercase());
            }
        }
        self.command_palette.filtered = indices;
        self.command_palette.selected = 0;
    }

    pub(crate) fn inspector_key(&mut self, key: KeyCode, mods: KeyModifiers) -> bool {
        let Tool::Inspect(panel) = self.tools.active else {
            return false;
        };
        if self.mode != AppMode::CommandPalette || self.is_image_modal_open() {
            return false;
        }
        if matches!(panel, Panel::Table | Panel::Code) {
            self.tools.message = None;
        }
        if panel == Panel::Code && mods == KeyModifiers::SHIFT && self.code_shift(key) {
            return true;
        }
        let view = &mut self.tools.inspector;

        match key {
            KeyCode::Left | KeyCode::Right if mods.is_empty() => {
                let right = key == KeyCode::Right;
                match panel {
                    Panel::Table => {
                        if !view.filtering {
                            return false;
                        }
                        self.table_action(if right {
                            Action::InteractiveRight
                        } else {
                            Action::InteractiveLeft
                        });
                    }
                    Panel::Gallery => {
                        view.zoom = if right {
                            (view.zoom + 1).min(3)
                        } else {
                            view.zoom.saturating_sub(1)
                        }
                    }
                    _ => {
                        view.offset = if right {
                            view.offset.saturating_add(12)
                        } else {
                            view.offset.saturating_sub(12)
                        }
                    }
                }
            }
            KeyCode::Home | KeyCode::End if panel == Panel::Table && mods.is_empty() => {
                view.column = if key == KeyCode::Home {
                    0
                } else {
                    view.headers.len().saturating_sub(1)
                };
            }
            KeyCode::Char('y') if panel == Panel::Table && mods == KeyModifiers::CONTROL => {
                self.table_action(Action::CopyTableCell);
            }
            KeyCode::PageDown | KeyCode::PageUp
                if matches!(panel, Panel::Code | Panel::Table) && !view.elements.is_empty() =>
            {
                let n = view.elements.len();
                let block = (view.block + if key == KeyCode::PageDown { 1 } else { n - 1 }) % n;
                self.tools.message = None;
                let (inline, origin, filtering) = (view.inline, view.return_scroll, view.filtering);
                self.prepare_inspector(panel, block);
                self.tools.inspector.inline = inline;
                self.tools.inspector.return_scroll = origin;
                self.tools.inspector.filtering = filtering;
            }
            KeyCode::Char('s') if mods == KeyModifiers::CONTROL && panel == Panel::Diff => {
                if self.tools.revision == self.document_revision && self.has_unsaved_changes() {
                    match self.save_pending_edits_to_file() {
                        Ok(()) => self.close_command_palette(),
                        Err(err) => self.tools.message = Some(err),
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn inspector_tab(&mut self, panel: Panel) {
        if self.tools.revision != self.document_revision {
            return;
        }
        let p = &self.command_palette;
        let current = p.filtered.get(p.selected).copied();
        let v = &mut self.tools.inspector;
        match panel {
            Panel::Code => {
                v.pick = Default::default();
                v.mark = if v.mark.is_some() { None } else { current };
                self.tools.message = None;
            }
            Panel::Table => {
                v.sort = match v.sort {
                    Some((c, false)) if c == v.column => Some((c, true)),
                    Some((c, true)) if c == v.column => None,
                    _ => Some((v.column, false)),
                };
                self.filter_inspector();
                // Sorting moves the cursor with its source row.
                if let Some(row) =
                    current.and_then(|i| self.command_palette.filtered.iter().position(|&r| r == i))
                {
                    self.command_palette.selected = row;
                }
            }
            Panel::Links | Panel::Gallery => {
                if let Some(item) = current.and_then(|i| self.interactive_state.elements.get(i)) {
                    let text = match &item.element_type {
                        ElementType::Link { link, .. } => link.target.as_str(),
                        ElementType::Image { src, .. } => src.clone(),
                        _ => return,
                    };
                    self.copy_inspected(&text);
                }
            }
            Panel::Tasks => {
                self.command_palette.query = if p.query == "[ ]" {
                    String::new()
                } else {
                    "[ ]".into()
                };
                self.filter_inspector();
            }
            _ => {}
        }
    }

    fn copy_inspected(&mut self, text: &str) {
        self.tools.message = Some(match self.copy_to_clipboard(text) {
            Ok(()) => "Copied to clipboard".into(),
            Err(err) => err,
        });
    }

    pub(crate) fn editing_explorer(&self) -> bool {
        self.mode == AppMode::CellEdit && self.tools.active == Tool::Inspect(Panel::Table)
    }

    pub(super) fn finish_cell_edit(&mut self, applied: bool) {
        if !self.editing_explorer() {
            self.mode = AppMode::Focused;
            return;
        }
        self.mode = AppMode::CommandPalette;
        if !applied || self.tools.revision == self.document_revision {
            return;
        }

        self.refresh_table();
    }

    fn refresh_table(&mut self) {
        // Reparse only on commit. A changed value may move the row under
        // the current sort, or remove it from the filter entirely.
        let old = std::mem::take(&mut self.tools.inspector);
        let selected = self.command_palette.selected;
        let source = self.command_palette.filtered.get(selected).copied();
        self.schedule_tool();
        self.prepare_inspector(Panel::Table, old.block);
        let v = &mut self.tools.inspector;
        v.inline = old.inline;
        v.return_scroll = old.return_scroll;
        v.column = old.column.min(v.headers.len().saturating_sub(1));
        v.sort = old.sort.filter(|&(c, _)| c < v.headers.len());
        self.filter_inspector();
        let p = &mut self.command_palette;
        p.selected = p
            .filtered
            .iter()
            .position(|&i| Some(i) == source)
            .unwrap_or_else(|| selected.min(p.filtered.len().saturating_sub(1)));
    }

    pub(super) fn confirm_inspector(&mut self, panel: Panel) {
        if panel == Panel::Table && std::mem::take(&mut self.tools.inspector.filtering) {
            return;
        }
        if self.tools.revision != self.document_revision {
            return;
        }
        let p = &self.command_palette;
        let Some(&i) = p.filtered.get(p.selected) else {
            return;
        };
        let v = &self.tools.inspector;
        match panel {
            Panel::Code => {
                if let Some(text) = v.code_selection(i) {
                    self.copy_inspected(&text);
                }
            }
            Panel::History => {
                self.close_command_palette();
                self.visit_heading(i);
            }
            Panel::Table => {
                let Some(&element) = v.elements.get(v.block) else {
                    return;
                };
                let col = v.column;
                let value = v.rows[i].get(col).cloned().unwrap_or_default();
                self.tools.message = self.begin_cell_edit(element, i + 1, col, &value).err();
            }
            Panel::Diff => {}
            Panel::Gallery | Panel::Tasks | Panel::Links => {
                let Some(item) = self.interactive_state.elements.get(i) else {
                    return;
                };
                match &item.element_type {
                    ElementType::Image { src, .. } => {
                        let src = src.clone();
                        if self.images_enabled {
                            self.open_image_modal(&src);
                            if !self.is_image_modal_open() {
                                self.tools.message = Some("Image unavailable".into());
                            }
                        } else {
                            self.tools.message = Some("Images disabled".into());
                        }
                    }
                    ElementType::Link { link, .. } => {
                        let link = link.clone();
                        self.close_command_palette();
                        if let Err(err) = self.follow_link_from_interactive(&link) {
                            self.set_status_message(&err);
                        }
                    }
                    ElementType::Checkbox {
                        block_idx,
                        item_idx,
                        checked,
                        ..
                    } => {
                        let selected = p.selected;
                        let query = p.query.clone();
                        match self.toggle_checkbox_and_save(*block_idx, *item_idx, *checked) {
                            Ok(()) => {
                                self.open_tool(Tool::Inspect(panel), query);
                                self.command_palette.selected = selected
                                    .min(self.command_palette.filtered.len().saturating_sub(1));
                            }
                            Err(err) => self.tools.message = Some(err),
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reader(md: &str) -> App {
        App::new(
            crate::parser::parse_markdown(md),
            "sample.md".into(),
            "sample.md".into(),
            Config::default(),
            ColorMode::Rgb,
            false,
        )
    }
    fn open(app: &mut App, cmd: &str, panel: Panel) {
        app.open_command_palette();
        app.apply_text_input_paste(cmd);
        app.execute_selected_command();
        assert_eq!(app.tools.active, Tool::Inspect(panel));
    }
    #[test]
    fn code_selection_includes_intervening_filtered_lines() {
        let mut app =
            reader("# Examples\n\n```rust\nlet a = 1;\n// 中\nlet b = 2;\n```\n\n```sh\nls\n```");
        open(&mut app, "code", Panel::Code);
        app.apply_text_input_paste("let");
        assert_eq!(app.command_palette.filtered, [0, 2]);
        app.command_palette_next();
        app.command_palette_autocomplete();
        app.command_palette_prev();
        let v = &app.tools.inspector;
        assert_eq!(v.language, "rust");
        assert_eq!(v.code_selection(0).unwrap(), v.code.concat());
        assert!(v.code_selection(0).unwrap().contains("// 中"));
        assert!(app.inspector_key(KeyCode::PageDown, KeyModifiers::NONE));
        assert_eq!(app.tools.inspector.language, "sh");
        assert_eq!(app.tools.inspector.mark, None);
    }
    #[test]
    fn link_preview_and_history_use_heading_identity() {
        let mut app = reader("# Start\n\n[go](#end)\n\n# End\n\nHello\n");
        app.visit_heading(0);
        app.poll_tools();
        open(&mut app, "inspect", Panel::Links);
        assert_eq!(app.reading_heading(), Some(0));
        app.execute_selected_command();
        assert_eq!(app.reading_heading(), Some(1));
        open(&mut app, "history", Panel::History);
        assert_eq!(app.command_palette.filtered, [1, 0]);
        app.command_palette_next();
        app.execute_selected_command();
        assert_eq!(app.reading_heading(), Some(0));
    }

    #[test]
    fn cell_cursor_edits_whole_graphemes() {
        let mut app = reader("# T\n\n| Name |\n|---|\n| Bob |\n");
        open(&mut app, "table", Panel::Table);
        app.execute_selected_command();
        let key = |app: &mut App, code| assert!(app.cell_cursor_key(code, KeyModifiers::NONE));
        key(&mut app, KeyCode::Home);
        app.apply_text_input_paste("🧑‍💻e\u{301}界");
        key(&mut app, KeyCode::Left);
        app.text_input_backspace();
        assert_eq!(app.cell_edit_value, "🧑‍💻界Bob");
        key(&mut app, KeyCode::Delete);
        key(&mut app, KeyCode::Left);
        key(&mut app, KeyCode::Right);
        app.text_input_backspace();
        assert_eq!(app.cell_edit_value, "Bob");
        key(&mut app, KeyCode::End);
        app.apply_text_input_edit(TextInputEdit::Insert('!'));
        assert_eq!(app.cell_edit_value, "Bob!");
    }

    #[test]
    fn sorted_filtered_edit_and_saved_task_have_separate_lifetimes() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let md = "# Plan\n\n| Name | Rank |\n|---|---|\n| Zoe | 3 |\n| Amy | 2 |\n| Bob | 1 |\n\n- [ ] Ship\n- [x] Build\n";
        std::fs::write(file.path(), md).unwrap();
        let mut app = App::new(
            crate::parser::parse_markdown(md),
            "plan.md".into(),
            file.path().into(),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        open(&mut app, "table", Panel::Table);
        app.command_palette_autocomplete();
        assert_eq!(app.command_palette.filtered, [1, 2, 0]);
        app.execute_action(Action::EnterSearchMode);
        app.apply_text_input_paste("am");
        app.execute_selected_command();
        app.execute_action(Action::InteractiveRight);
        app.execute_selected_command();
        assert_eq!(app.mode, AppMode::CellEdit);
        assert_eq!(app.cell_edit_value, "2");
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.apply_text_input_paste("42");
        app.execute_action(Action::ConfirmAction);
        app.close_command_palette();
        open(&mut app, "tasks", Panel::Tasks);
        app.command_palette_autocomplete();
        assert_eq!(app.command_palette.filtered.len(), 1);
        app.execute_selected_command();
        let saved = md.replace("[ ]", "[x]");
        assert_eq!(std::fs::read_to_string(file.path()).unwrap(), saved);
        assert!(app.has_unsaved_changes());
        app.close_command_palette();
        open(&mut app, "diff", Panel::Diff);
        assert_eq!(
            app.tools.inspector.changes,
            [(6, "| Amy | 2 |".into(), "| Amy | 42 |".into())]
        );
        app.execute_selected_command();
        assert!(app.has_unsaved_changes());
        app.inspector_key(KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert_eq!(
            std::fs::read_to_string(file.path()).unwrap(),
            saved.replace(" 2 ", " 42 ")
        );
        assert!(!app.has_unsaved_changes());
    }
}
