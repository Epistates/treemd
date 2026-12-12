//! Table cell edits, checkbox toggles, and saving them to the file.

use super::*;

/// A table cell edit that has not been saved to the file yet.
///
/// It is undone where it was made: the bytes the new source took are
/// replaced by what was there. It used to be found again by its table, row
/// and column, which failed once the edit had changed what the parser made
/// of the table (a first cell of `- note` in a table without outer pipes
/// turns its row into a list), and the edit was then dropped from the list
/// with its text still in the document, where the next save wrote it.
#[derive(Debug, Clone)]
pub struct PendingEdit {
    /// Where in the document the cell's new source was written.
    offset: usize,
    /// The cell's source before the edit, exactly as written between its
    /// pipes, which undo writes back verbatim.
    original: String,
    /// The source written in its place.
    written: String,
}

impl App {
    pub(crate) fn disk_matches_baseline(&self) -> bool {
        crate::fsutil::unchanged(&self.current_file_path, self.disk_hash)
    }

    /// Whether there are table edits not yet written to the file.
    pub fn has_unsaved_changes(&self) -> bool {
        !self.pending_edits.is_empty()
    }

    /// Whether a change on disk has to wait: an edit is buffered, or a cell
    /// is being typed into. Reloading under the cell editor moved the edit
    /// to whatever cell had taken its row and column.
    pub fn holds_unsaved_work(&self) -> bool {
        self.has_unsaved_changes() || self.mode == AppMode::CellEdit
    }

    /// Put back every buffered edit, newest first, so the document is what
    /// was loaded. Clearing the list alone left the edits in the text, where
    /// the next save (a checkbox toggle) wrote them anyway.
    pub fn discard_pending_edits(&mut self) {
        while !self.pending_edits.is_empty() {
            if let Err(error) = self.undo_last_edit() {
                self.status_message = Some(format!("✗ Could not discard an edit: {error}"));
                return;
            }
        }
    }

    /// Forget the buffered edits without undoing them, once the document
    /// they were made in has been replaced by the file's.
    pub fn forget_pending_edits(&mut self) {
        self.pending_edits.clear();
    }

    /// Toggle a checkbox and save changes to the file
    pub(super) fn toggle_checkbox_and_save(
        &mut self,
        block_idx: usize,
        item_idx: usize,
        checked: bool,
    ) -> Result<(), String> {
        use crate::parser::content::parse_content;
        use crate::parser::output::Block;

        const MISMATCH: &str =
            "The tasks in this section could not be matched to the file, so nothing was changed";

        // Each task of the top-level lists, by its block and item, with
        // whether it is checked.
        let task_items = |blocks: &[Block]| -> Vec<(usize, usize, bool)> {
            blocks
                .iter()
                .enumerate()
                .filter_map(|(b_i, block)| match block {
                    Block::List { items, .. } => Some((b_i, items)),
                    _ => None,
                })
                .flat_map(|(b_i, items)| {
                    items
                        .iter()
                        .enumerate()
                        .filter_map(move |(i_i, item)| Some((b_i, i_i, item.checked?)))
                })
                .collect()
        };

        // The selected element's block and item index are in the section as
        // displayed, where hidden frontmatter or display math can remove
        // whole blocks. Hiding never adds or removes a list item, though, so
        // the item's place among the section's tasks is the same in the
        // source, and its place there is where the file is changed.
        //
        // It was found in the file by its text instead, among every line
        // that looked like a task, so a task with the same words in a
        // nested item or a `<details>` block was ticked in its place, and
        // one whose text the match could not reproduce was "not found".
        let displayed = task_items(&parse_content(&self.displayed_section_content(), 0));
        let ordinal = displayed
            .iter()
            .position(|(b_i, i_i, _)| (*b_i, *i_i) == (block_idx, item_idx))
            .ok_or_else(|| "Could not find checkbox content".to_string())?;

        let section = self.current_section_range();
        let source = &self.document.content[section.clone()];
        let tasks = crate::tui::edits::top_level_tasks(source);
        // Both readings of the section have to agree on its tasks, or the
        // place of one in the first says nothing about the second.
        let parsed = task_items(&parse_content(source, 0));
        let agree = parsed.len() == displayed.len()
            && parsed.len() == tasks.len()
            && parsed
                .iter()
                .zip(&tasks)
                .all(|((_, _, parsed), (_, found))| parsed == found);
        let (offset, _) = *tasks
            .get(ordinal)
            .filter(|(_, state)| agree && *state == checked)
            .ok_or_else(|| MISMATCH.to_string())?;

        // Apply the toggle on the in-memory content, which includes any
        // buffered table edits. A checkbox changes one byte, so those edits
        // keep their offsets and their undo entries.
        let new_content =
            crate::tui::edits::toggle_task(&self.document.content, section.start + offset)?;

        // Save the checkbox without silently committing buffered table edits.
        // The file gets the checkbox from the last saved state; the table
        // edits stay pending and can still be undone or saved explicitly.
        let pending_count = self.pending_edits.len();
        if pending_count == 0 {
            self.write_document(&new_content)?;
        } else {
            self.write_document(&self.content_without_pending_edits(&new_content)?)?;
        }

        // Keep the scroll, section and interactive selection across the
        // reparse. Unlike a reload, this must not replace the in-memory
        // document with the file, which has only the checkbox change.
        let saved_scroll = self.content_scroll;
        let saved_element_idx = self.interactive_state.current_index;
        let saved_row = self.outline_state.selected();
        let saved_heading = self.selected_heading_index();

        self.apply_edited_content(new_content);
        self.rebuild_outline_items();

        // Ticking the last open task can take this section out of the TODO
        // filter. Never leave the old row selected, which now names another
        // section, nor restore an element index into that section.
        let mut section_visible = self.select_section(saved_heading);
        let mut filter_cleared = false;
        if !section_visible && self.filter_by_todos && self.outline_items.is_empty() {
            self.filter_by_todos = false;
            filter_cleared = true;
            self.rebuild_outline_items();
            section_visible = self.select_section(saved_heading);
        }
        if !section_visible {
            if let Some(last) = self.outline_items.len().checked_sub(1) {
                self.select_outline_index(saved_row.unwrap_or(0).min(last));
            } else {
                self.outline_state.select(None);
            }
        }

        // Re-index interactive elements
        self.reindex_interactive_elements();

        // Restore scroll position only while it is still the same section.
        if section_visible {
            self.restore_scroll(saved_scroll);
        } else {
            self.content_scroll = 0;
        }

        // Restore interactive element selection if still valid
        if section_visible
            && let Some(idx) = saved_element_idx
            && idx < self.interactive_state.elements.len()
        {
            self.interactive_state.current_index = Some(idx);
        } else if !section_visible {
            self.interactive_state.current_index = None;
        }

        // IMPORTANT: Sync previous_selection to prevent update_content_metrics() from resetting scroll
        // After reload, load_document() sets previous_selection = None, but current selection is restored.
        // Without this sync, update_content_metrics() thinks selection changed and resets scroll to 0.
        self.previous_selection = self.outline_state.selected().map(|i| {
            self.outline_items
                .get(i)
                .and_then(|item| item.heading_index)
        });

        let new_state = if checked { "unchecked" } else { "checked" };
        let note = if filter_cleared {
            " · no open todos, TODO filter off"
        } else if !section_visible {
            " · section complete"
        } else {
            ""
        };
        self.status_message = Some(if pending_count > 0 {
            format!(
                "✓ Checkbox {new_state} · {pending_count} table edit{} still unsaved{note}",
                if pending_count == 1 { "" } else { "s" },
            )
        } else {
            format!("✓ Checkbox {new_state} and saved{note}")
        });

        Ok(())
    }

    /// `content` with every buffered table edit put back, newest first.
    ///
    /// The checkbox toggle that brings us here changes one byte, so the
    /// pending edits still occupy the ranges recorded here. Writing this
    /// version saves only the checkbox; the in-memory document keeps the
    /// edits and their undo history.
    fn content_without_pending_edits(&self, content: &str) -> Result<String, String> {
        let mut base = content.to_string();
        for edit in self.pending_edits.iter().rev() {
            let range = edit.offset..edit.offset + edit.written.len();
            if base.get(range.clone()) != Some(edit.written.as_str()) {
                return Err("the document is no longer as an edit left it".to_string());
            }
            base = crate::tui::edits::replace_range(&base, range, &edit.original);
        }
        Ok(base)
    }

    /// 0-indexed line number of a byte offset in the document content.
    pub(super) fn line_of_offset(&self, offset: usize) -> usize {
        let clamped = offset.min(self.document.content.len());
        self.document.content[..clamped].matches('\n').count()
    }

    /// The bytes of the document the content pane shows a section of: the
    /// selected heading's section, trimmed as [`Self::current_section_content`]
    /// trims it, or the whole document when no heading is selected or the
    /// outline is a popup over all of it.
    pub(super) fn current_section_range(&self) -> std::ops::Range<usize> {
        let content = &self.document.content;
        let Some(index) = self.shown_heading_index() else {
            return 0..content.len();
        };
        let end = self.document.section_end(index);
        let start = self.document.body_start(index).min(end);
        let body = &content[start..end];
        let start = start + (body.len() - body.trim_start().len());
        start..start + body.trim().len()
    }

    /// 0-indexed `[start, end)` source line range of the currently selected
    /// section (heading line through the line before the next heading at the
    /// same or higher level), or the whole document when nothing is selected
    /// or the outline is a popup over all of it: the tables on screen are
    /// then the whole document's, and are counted from its top.
    pub(super) fn current_section_line_range(&self) -> (usize, usize) {
        // Exclusive upper bound in the same 0-indexed line space as
        // `line_of_offset` (newline count), so start/end/total never disagree.
        let total = self.line_of_offset(self.document.content.len()) + 1;
        let Some(idx) = self.shown_heading_index() else {
            return (0, total);
        };
        let heading = &self.document.headings[idx];
        let start = self.line_of_offset(heading.offset);
        let end = self.document.headings[idx + 1..]
            .iter()
            .find(|h| h.level <= heading.level)
            .map(|h| self.line_of_offset(h.offset))
            .unwrap_or(total);
        (start, end)
    }

    /// Enter cell edit mode for the currently selected table cell
    pub fn enter_cell_edit_mode(&mut self) -> Result<(), String> {
        if let Some((headers, rows)) = self.get_current_table_data()
            && let Some((row, col)) = self.interactive_state.get_table_position()
        {
            // Get current cell value
            let cell_value = if row == 0 {
                // Header row
                headers.get(col).cloned().unwrap_or_default()
            } else {
                // Data row
                rows.get(row - 1)
                    .and_then(|r| r.get(col))
                    .cloned()
                    .unwrap_or_default()
            };

            // Edit the cell as written, so formatting the parser strips from
            // its text (`**bold**`) survives the edit, and undo can put back
            // exactly what was there.
            let table_index = self.calculate_current_table_index()?;
            let source = crate::tui::edits::table_cell_source(
                &self.document.content,
                self.current_section_line_range().0,
                table_index,
                row,
                col,
            )?;
            // The cell found in the file has to be the one on screen. If the
            // two disagree, refusing is better than editing another cell.
            let letters = |s: &str| -> String {
                s.chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect()
            };
            if letters(&source) != letters(&cell_value) {
                return Err(
                    "Could not find this cell in the file, so it cannot be edited safely"
                        .to_string(),
                );
            }

            let editable = source.trim().replace("\\|", "|");
            self.cell_edit_value = editable.clone();
            self.cell_edit_original_value = editable;
            self.cell_edit_original_source = source;
            self.cell_edit_row = row;
            self.cell_edit_col = col;
            self.mode = AppMode::CellEdit;
            return Ok(());
        }
        Err("No cell selected for editing".to_string())
    }

    /// Sanitize table cell content to prevent markdown injection
    pub(super) fn sanitize_table_cell(value: &str) -> String {
        value
            .replace('|', "\\|") // Escape pipe characters (table delimiters)
            .replace(['\n', '\r'], " ") // Replace newlines and carriage returns
    }

    /// Buffer the edited cell value in memory (does not write to file)
    /// Use save_pending_edits_to_file() to write changes to disk
    pub fn save_edited_cell(&mut self) -> Result<(), String> {
        // Skip if no actual change was made
        if self.cell_edit_value == self.cell_edit_original_value {
            self.status_message = Some("No changes made".to_string());
            return Ok(());
        }

        // Sanitize the cell value to prevent table structure corruption
        let sanitized_value = Self::sanitize_table_cell(&self.cell_edit_value);

        // Calculate the table index for this edit
        let table_index = self.calculate_current_table_index()?;
        let section_start_line = self.current_section_line_range().0;

        // The cell has to be the one the editor opened on. The document can
        // change while the editor is up, and its row and column then name
        // another cell.
        let range = crate::tui::edits::table_cell_range(
            &self.document.content,
            section_start_line,
            table_index,
            self.cell_edit_row,
            self.cell_edit_col,
        )?;
        if self.document.content[range.clone()] != self.cell_edit_original_source {
            return Err("the cell changed while it was being edited".to_string());
        }

        // Apply the edit to the in-memory document content first; only
        // record it as pending once it has actually been applied.
        let written = crate::tui::edits::cell_source_for(&sanitized_value);
        let new_content =
            crate::tui::edits::replace_range(&self.document.content, range.clone(), &written);
        self.apply_edited_content(new_content);

        // Store the edit in the pending buffer for undo capability
        self.pending_edits.push(PendingEdit {
            offset: range.start,
            original: self.cell_edit_original_source.clone(),
            written,
        });

        let edit_count = self.pending_edits.len();
        self.status_message = Some(format!(
            "✓ Cell updated ({} unsaved change{})",
            edit_count,
            if edit_count == 1 { "" } else { "s" }
        ));
        Ok(())
    }

    /// Calculate the table index (0-based, within the current section) for
    /// the currently selected table element. Paired with the section start
    /// line, this unambiguously identifies the table for the file writer.
    pub(super) fn calculate_current_table_index(&self) -> Result<usize, String> {
        use crate::parser::content::parse_content;
        use crate::parser::output::Block;

        // Get the current section content to find the right table
        let section_content = self.compute_displayed_section();

        // Parse to find the table block
        let blocks = parse_content(&section_content, 0);

        // Find the block index of the current table element
        if let Some(element) = self.interactive_state.current_element() {
            let block_idx = element.id.block_idx;

            if let Some(Block::Table { .. }) = blocks.get(block_idx) {
                // Count tables before this one in the section
                let tables_before_in_section: usize = blocks[..block_idx]
                    .iter()
                    .filter(|b| matches!(b, Block::Table { .. }))
                    .count();

                return Ok(tables_before_in_section);
            }
        }

        Err("Could not locate table".to_string())
    }

    /// Write `content` over the current file, the one place a TUI edit saves.
    ///
    /// Refuses when the document is not a file on disk (stdin or a fetched
    /// URL, whose placeholder path used to have a file named `<stdin>`
    /// written into the working directory), and when the file has changed
    /// since treemd last read or wrote it: the in-memory copy predates that
    /// change, so writing it would quietly undo whatever was done elsewhere.
    pub(super) fn write_document(&mut self, content: &str) -> Result<(), String> {
        self.disk_hash = self.persist_document(content)?;
        Ok(())
    }

    fn persist_document(&self, content: &str) -> Result<u64, String> {
        let path = &self.current_file_path;
        if !(path.is_absolute() && path.is_file()) {
            return Err("Not a file on disk, so there is nowhere to save".to_string());
        }
        crate::fsutil::save_document(path, content.as_bytes(), self.disk_hash)
            .map_err(|e| format!("Failed to save file: {e}"))?;
        Ok(content_hash(content.as_bytes()))
    }

    /// Write all pending edits to the file
    pub fn save_pending_edits_to_file(&mut self) -> Result<(), String> {
        if !self.has_unsaved_changes() {
            self.status_message = Some("No changes to save".to_string());
            return Ok(());
        }

        self.disk_hash = self.persist_document(&self.document.content)?;

        // Clear the pending edits buffer
        let edit_count = self.pending_edits.len();
        self.pending_edits.clear();

        self.status_message = Some(format!(
            "✓ Saved {} change{} to {}",
            edit_count,
            if edit_count == 1 { "" } else { "s" },
            self.filename
        ));
        Ok(())
    }

    /// Swap in content edited in place, by a table cell edit or its undo.
    ///
    /// Sections are cut from the content at their headings' byte offsets,
    /// and an edit moves every heading after it. Keeping the old parse
    /// sliced later sections at stale offsets: a shorter cell panicked on the
    /// next frame and lost the edit, a longer one cut sections short or
    /// split a character. The outline is left alone unless the headings
    /// themselves changed, which a first cell starting with `#` in a table
    /// without outer pipes can do.
    pub(super) fn apply_edited_content(&mut self, content: String) {
        let document = crate::parser::parse_owned(content);
        let same_headings = document.headings.len() == self.document.headings.len()
            && document
                .headings
                .iter()
                .zip(&self.document.headings)
                .all(|(new, old)| new.level == old.level && new.text == old.text);
        self.document = document;
        self.document_revision += 1;
        if same_headings {
            // Preserve allocations, selection and folds. The heading text and
            // tree shape are unchanged, but source offsets may have moved.
            fn refresh(nodes: &mut [HeadingNode], doc: &Document) {
                for node in nodes {
                    let heading = &doc.headings[node.index];
                    node.heading.offset = heading.offset;
                    node.heading.source_len = heading.source_len;
                    refresh(&mut node.children, doc);
                }
            }
            refresh(&mut self.tree, &self.document);
        } else {
            self.heading_keys = heading_keys(&self.document);
            self.tree = self.document.build_tree();
            let selected = self.outline_state.selected();
            self.rebuild_outline_items();
            let last = self.outline_items.len().checked_sub(1);
            self.outline_state
                .select(selected.zip(last).map(|(i, last)| i.min(last)));
            self.previous_selection = None;
        }
        self.metrics_dirty = true;
    }

    /// Undo the last pending edit
    pub fn undo_last_edit(&mut self) -> Result<(), String> {
        let Some(edit) = self.pending_edits.last() else {
            self.status_message = Some("Nothing to undo".to_string());
            return Ok(());
        };
        // Put the original source back exactly, escapes and formatting
        // included, where the new source was written. Later edits were
        // undone first, so it is still there.
        let written = edit.offset..edit.offset + edit.written.len();
        if self.document.content.get(written.clone()) != Some(edit.written.as_str()) {
            return Err("the document is no longer as the edit left it".to_string());
        }
        let new_content =
            crate::tui::edits::replace_range(&self.document.content, written, &edit.original);
        // Only now is it undone: popped first, a failure above lost the
        // edit from the list and kept its text.
        self.pending_edits.pop();
        self.apply_edited_content(new_content);

        if self.pending_edits.is_empty() {
            self.status_message = Some("✓ Undone - no unsaved changes".to_string());
        } else {
            let remaining = self.pending_edits.len();
            self.status_message = Some(format!(
                "✓ Undone ({} unsaved change{} remaining)",
                remaining,
                if remaining == 1 { "" } else { "s" }
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;

    fn app_for(path: &std::path::Path) -> App {
        let content = std::fs::read_to_string(path).unwrap_or_default();
        App::new(
            crate::parser::parse_markdown(&content),
            "note.md".into(),
            path.to_path_buf(),
            Config::default(),
            ColorMode::Rgb,
            false,
        )
    }

    #[test]
    fn a_save_writes_the_file_and_keeps_its_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        std::fs::write(&path, "# t\n- [ ] a\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }

        let mut app = app_for(&path);
        app.write_document("# t\n- [x] a\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# t\n- [x] a\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o644);
        }

        // A second save from the state the first one left is fine too.
        app.write_document("# t\n- [ ] a\n").unwrap();
    }

    /// The in-memory copy predates an edit made elsewhere, so writing it
    /// would undo that edit. It has to refuse and leave the file alone.
    #[test]
    fn a_save_refuses_to_overwrite_a_change_made_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        std::fs::write(&path, "# t\n- [ ] a\n").unwrap();
        let mut app = app_for(&path);

        std::fs::write(&path, "# t\n- [ ] a\n- [ ] added elsewhere\n").unwrap();
        let error = app.write_document("# t\n- [x] a\n").unwrap_err();
        assert!(error.contains("changed on disk"), "{error}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# t\n- [ ] a\n- [ ] added elsewhere\n"
        );
    }

    /// A file with bare CR line endings is shown with them read as `\n`.
    /// Saving that would change every line ending, so it is refused with
    /// the reason, rather than as a change made on disk.
    #[test]
    fn a_file_with_bare_cr_line_endings_is_shown_but_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        std::fs::write(&path, "# t\r- [ ] a\r## u\r").unwrap();
        let mut app = app_for(&path);
        assert_eq!(app.document.headings.len(), 2);

        let error = app.write_document("# t\n- [x] a\n## u\n").unwrap_err();
        assert!(error.contains("bare CR"), "{error}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# t\r- [ ] a\r## u\r"
        );
    }

    /// Edit the first body cell of the first table in the selected section.
    fn edit_first_body_cell(app: &mut App, value: &str) {
        app.enter_interactive_mode();
        let table = app
            .interactive_state
            .elements
            .iter()
            .position(|e| matches!(e.element_type, ElementType::Table { .. }))
            .expect("a table in the section");
        app.interactive_state.current_index = Some(table);
        app.interactive_state.enter_table_mode().unwrap();
        app.interactive_state.table_move_down(1);
        app.enter_cell_edit_mode().unwrap();
        app.cell_edit_value = value.to_string();
        app.save_edited_cell().unwrap();
    }

    /// A cell edit moves every heading after it. Sections are cut at heading
    /// offsets, which the edit left stale: shortening a cell panicked on the
    /// next frame, and lengthening one cut the next section's text.
    #[test]
    fn a_cell_edit_keeps_the_sections_after_it_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        let original =
            "# A\n\n| a | b |\n|---|---|\n| a long cell value | 2 |\n\n# B\n\nlast 日本語\n";
        std::fs::write(&path, original).unwrap();
        let mut app = app_for(&path);

        edit_first_body_cell(&mut app, "x");
        app.select_outline_index(1);
        assert_eq!(app.current_section_content().trim(), "last 日本語");

        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "a much, much longer cell value than before");
        app.select_outline_index(1);
        assert_eq!(app.current_section_content().trim(), "last 日本語");

        app.undo_last_edit().unwrap();
        app.undo_last_edit().unwrap();
        assert_eq!(app.document.content, original);
        assert_eq!(app.current_section_content().trim(), "last 日本語");
    }

    /// The document is reloaded from the file after the editor, so opening
    /// it lost buffered edits even when the editor changed nothing.
    #[test]
    fn the_editor_waits_for_unsaved_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        std::fs::write(&path, "# A\n\n| a | b |\n|---|---|\n| one | 2 |\n").unwrap();
        let mut app = app_for(&path);
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "x");

        let result = app.execute_action(crate::keybindings::Action::OpenInEditor);
        assert!(matches!(result, ActionResult::Continue));
        assert_eq!(app.pending_edits.len(), 1);
    }

    /// Discarding cleared the list of edits and left them in the text,
    /// where the next save wrote them anyway.
    #[test]
    fn discarding_edits_puts_the_text_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        let original = "# A\n\n| a | b |\n|---|---|\n| one | 2 |\n";
        std::fs::write(&path, original).unwrap();
        let mut app = app_for(&path);
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "x");
        edit_first_body_cell(&mut app, "y");

        app.discard_pending_edits();
        assert!(!app.has_unsaved_changes());
        assert_eq!(app.document.content, original);
    }

    /// A checkbox saves immediately, but a table edit waiting in the same
    /// document must not be committed with it. It stays pending, undoable,
    /// and is written only by the save the user asks for.
    #[test]
    fn a_checkbox_save_leaves_buffered_table_edits_pending() {
        let original = "# A\n\n| a | b |\n|---|---|\n| one | 2 |\n\n- [ ] task\n";
        let (_dir, path, mut app) = file_app(original);
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "changed");
        assert_eq!(app.pending_edits.len(), 1);

        toggle_task_element(&mut app, 0).unwrap();

        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(on_disk.contains("- [x] task"), "{on_disk}");
        assert!(on_disk.contains("| one | 2 |"), "{on_disk}");
        assert!(!on_disk.contains("changed"), "{on_disk}");
        assert_eq!(app.pending_edits.len(), 1);
        assert!(app.document.content.contains("changed"));

        app.save_pending_edits_to_file().unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("changed"), "{saved}");
        assert!(saved.contains("- [x] task"), "{saved}");
        assert!(app.pending_edits.is_empty());
    }

    /// The one-byte checkbox write keeps the offsets of every buffered
    /// edit valid, on either side of the table and for edits that replace
    /// one another in the same cell.
    #[test]
    fn checkbox_saves_keep_multiple_table_edits_pending() {
        let original = "# A\n\n- [ ] before\n\n| a | b |\n|---|---|\n| one | 2 |\n\n- [ ] after\n";
        let (_dir, path, mut app) = file_app(original);
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "changed");
        edit_first_body_cell(&mut app, "changed again");
        assert_eq!(app.pending_edits.len(), 2);

        toggle_task_element(&mut app, 0).unwrap();
        toggle_task_element(&mut app, 1).unwrap();

        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(on_disk.contains("- [x] before"), "{on_disk}");
        assert!(on_disk.contains("- [x] after"), "{on_disk}");
        assert!(on_disk.contains("| one | 2 |"), "{on_disk}");
        assert!(!on_disk.contains("changed"), "{on_disk}");
        assert_eq!(app.pending_edits.len(), 2);

        app.save_pending_edits_to_file().unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("| changed again | 2 |"), "{saved}");
        assert!(saved.matches("- [x]").count() == 2, "{saved}");
    }

    /// Ticking a section's last open task removes that section from the
    /// TODO filter. The old numeric row then belongs to another section;
    /// restoring the old element index there made the next Enter tick a
    /// task the user had not chosen.
    #[test]
    fn a_filtered_checkbox_does_not_restore_into_another_section() {
        let original = "# A\n\n- [ ] a\n\n# B\n\n- [ ] b\n";
        let (_dir, path, mut app) = file_app(original);
        app.select_outline_index(0);
        app.toggle_todo_filter();
        assert_eq!(app.outline_items.len(), 2);

        toggle_task_element(&mut app, 0).unwrap();

        assert!(app.filter_by_todos, "B still has an open task");
        assert_eq!(app.selected_heading_index(), Some(1));
        assert_eq!(app.interactive_state.current_index, None);
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("# A\n\n- [x] a"), "{saved}");
        assert!(saved.contains("# B\n\n- [ ] b"), "{saved}");
    }

    /// With no open task left anywhere, an empty TODO outline is no use.
    /// Turn the filter off, as toggling it by hand does, and keep the
    /// section and its interactive selection in place.
    #[test]
    fn the_last_filtered_checkbox_turns_the_empty_filter_off() {
        let (_dir, _path, mut app) = file_app("# A\n\n- [ ] a\n");
        app.select_outline_index(0);
        app.toggle_todo_filter();
        assert!(app.filter_by_todos);

        toggle_task_element(&mut app, 0).unwrap();

        assert!(!app.filter_by_todos);
        assert_eq!(app.selected_heading_index(), Some(0));
        assert_eq!(app.interactive_state.current_index, Some(0));
        assert_eq!(app.outline_items.len(), 1);
    }

    /// Restored by text, a reload selected the first of two sections with
    /// the same name, so the next checkbox toggle went to the other one.
    #[test]
    fn a_reload_keeps_the_section_among_namesakes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        std::fs::write(&path, "# Tasks\n\n- [ ] a\n\n# Tasks\n\n- [ ] c\n").unwrap();
        let mut app = app_for(&path);
        app.select_outline_index(1);

        std::fs::write(&path, "# Tasks\n\n- [ ] a\n\n# Tasks\n\n- [x] c\n").unwrap();
        assert!(app.reload_current_file().unwrap());
        assert_eq!(app.selected_heading_index(), Some(1));
    }

    /// Stdin and fetched documents have a placeholder path. A save used to
    /// write a file named `<stdin>` into the working directory.
    #[test]
    fn a_document_that_is_not_a_file_is_not_saved() {
        let mut app = App::new(
            crate::parser::parse_markdown("# t\n- [ ] a\n"),
            "stdin".into(),
            PathBuf::from("<stdin>"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        assert!(app.write_document("# t\n- [x] a\n").is_err());
        assert!(!std::path::Path::new("<stdin>").exists());
    }

    /// Tick the task that is the `nth` interactive element of the section.
    fn toggle_task_element(app: &mut App, nth: usize) -> Result<(), String> {
        app.enter_interactive_mode();
        let tasks: Vec<usize> = app
            .interactive_state
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.element_type, ElementType::Checkbox { .. }))
            .map(|(index, _)| index)
            .collect();
        app.interactive_state.current_index = Some(tasks[nth]);
        app.activate_interactive_element()
    }

    fn file_app(content: &str) -> (tempfile::TempDir, std::path::PathBuf, App) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        std::fs::write(&path, content).unwrap();
        let app = app_for(&path);
        (dir, path, app)
    }

    /// Ticked elsewhere, the last open task leaves the reload with nothing
    /// to filter to; the filter turns off rather than show an empty outline.
    /// Another document starts unfiltered, as it starts unfolded.
    #[test]
    fn the_todo_filter_ends_with_its_last_task_and_its_document() {
        let (dir, path, mut app) = file_app("# A\n\n- [ ] a\n\n# B\n");
        app.toggle_todo_filter();
        assert!(app.filter_by_todos);

        std::fs::write(&path, "# A\n\n- [x] a\n\n# B\n").unwrap();
        assert!(app.reload_current_file().unwrap());
        assert!(!app.filter_by_todos);
        assert_eq!(app.outline_items.len(), 2);

        std::fs::write(&path, "# A\n\n- [ ] a\n\n# B\n").unwrap();
        app.reload_current_file().unwrap();
        app.toggle_todo_filter();
        assert!(app.filter_by_todos);
        let other = dir.path().canonicalize().unwrap().join("other.md");
        std::fs::write(&other, "# C\n\n- [ ] c\n\n# D\n").unwrap();
        app.load_document(
            crate::parse_markdown("# C\n\n- [ ] c\n\n# D\n"),
            "other.md".into(),
            other,
        );
        assert!(!app.filter_by_todos);
        assert_eq!(app.outline_items.len(), 2);
    }

    /// The task was found in the file by its text, so with the same words
    /// in a nested item or a `<details>` block, another task was ticked and
    /// the status said saved.
    #[test]
    fn the_task_that_is_selected_is_the_one_ticked() {
        let original = "# A\n\n- [ ] parent\n  - [ ] review\n- [ ] review\n\n<details>\n<summary>S</summary>\n\n- [ ] review\n\n</details>\n\n- [ ] review\n";
        let (_dir, path, mut app) = file_app(original);
        app.select_outline_index(0);

        // The second top-level task: line 4, not the nested line 3.
        toggle_task_element(&mut app, 1).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            saved,
            original.replacen(
                "\n- [ ] review\n\n<details>",
                "\n- [x] review\n\n<details>",
                1
            )
        );

        // The third: the one after the `<details>` block, not the one in it.
        toggle_task_element(&mut app, 2).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.ends_with("</details>\n\n- [x] review\n"), "{saved}");
        assert_eq!(saved.matches("[x]").count(), 2);
    }

    /// A task whose text the old line match could not reproduce was "not
    /// found": a wikilink, inline HTML, an expression with asterisks.
    #[test]
    fn a_task_is_ticked_whatever_its_text() {
        let original =
            "# A\n\n- [ ] see [[Note|the note]]\n- [ ] press <kbd>x</kbd>\n- [ ] 2 * 3 * 4\n";
        let (_dir, path, mut app) = file_app(original);
        app.select_outline_index(0);
        for nth in 0..3 {
            toggle_task_element(&mut app, nth).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            original.replace("[ ]", "[x]")
        );
    }

    /// With a table inside a `<details>` block above it, an edit to the
    /// table below was written into the one in the block.
    #[test]
    fn a_cell_edit_goes_to_the_table_selected_and_not_one_in_details() {
        let original = "# A\n\n<details>\n<summary>S</summary>\n\n| k | v |\n|---|---|\n| - | - |\n\n</details>\n\n| a | b |\n|---|---|\n| - | - |\n";
        let (_dir, _path, mut app) = file_app(original);
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "edited");
        assert!(
            app.document
                .content
                .ends_with("| a | b |\n|---|---|\n| edited | - |\n"),
            "{}",
            app.document.content
        );
        assert!(
            app.document
                .content
                .contains("| k | v |\n|---|---|\n| - | - |\n\n</details>")
        );
    }

    /// The document changing under the cell editor moved the edit to
    /// whatever cell had taken its row and column.
    #[test]
    fn a_cell_that_changed_while_it_was_edited_is_not_overwritten() {
        let original = "# A\n\n| a | b |\n|---|---|\n| one | 2 |\n";
        let (_dir, _path, mut app) = file_app(original);
        app.select_outline_index(0);
        app.enter_interactive_mode();
        app.interactive_state.current_index = Some(0);
        app.interactive_state.enter_table_mode().unwrap();
        app.interactive_state.table_move_down(1);
        app.enter_cell_edit_mode().unwrap();
        assert!(app.holds_unsaved_work(), "a reload waits for the editor");

        // A row appears above the cell all the same.
        let changed = "# A\n\n| a | b |\n|---|---|\n| new | row |\n| one | 2 |\n";
        app.apply_edited_content(changed.to_string());
        app.cell_edit_value = "typed".to_string();
        let error = app.save_edited_cell().unwrap_err();
        assert!(
            error.contains("changed while it was being edited"),
            "{error}"
        );
        assert_eq!(app.document.content, changed);
        assert!(app.pending_edits.is_empty());
    }

    /// An edit can change what the parser makes of its own table: a first
    /// cell of `- note` in a table without outer pipes turns the row into a
    /// list. Undo then could not find the cell, dropped the edit from the
    /// list, and left its text in the document for the next save to write.
    #[test]
    fn an_edit_that_breaks_its_table_is_still_undone() {
        let original = "# A\n\na | b\n--|--\none | 2\n";
        let (_dir, _path, mut app) = file_app(original);
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "- note");
        assert_ne!(app.document.content, original);
        assert_eq!(app.pending_edits.len(), 1);

        app.undo_last_edit().unwrap();
        assert_eq!(app.document.content, original);
        assert!(app.pending_edits.is_empty());
    }

    /// The scroll is in rows of the wrapped text. After a reload it was held
    /// to the number of lines in the source, so a section of a few long
    /// paragraphs, many rows from few lines, went back to its top.
    #[test]
    fn a_reload_keeps_the_view_where_it_was_in_wrapped_text() {
        let paragraph = "word ".repeat(400);
        let original = format!("# A\n\n{paragraph}\n\n{paragraph}\n");
        let (_dir, path, mut app) = file_app(&original);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        let mut draw = |app: &mut App| {
            terminal
                .draw(|frame| crate::tui::ui::render(frame, app))
                .unwrap();
        };
        draw(&mut app);
        assert!(
            app.max_content_scroll() > 40,
            "{}",
            app.max_content_scroll()
        );
        app.content_scroll = 40;
        draw(&mut app);

        std::fs::write(&path, format!("{original}\nadded elsewhere\n")).unwrap();
        assert!(app.reload_current_file().unwrap());
        app.update_content_metrics();
        draw(&mut app);
        assert_eq!(app.content_scroll, 40);
    }

    /// Every dialog closed to Normal mode. Cancelled over a table being
    /// edited, that left the table's cursor set under a mode that could
    /// not move it.
    #[test]
    fn a_cancelled_dialog_goes_back_to_the_mode_it_was_opened_over() {
        let (_dir, _path, mut app) = file_app("# A\n\n| a | b |\n|---|---|\n| one | 2 |\n");
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "x");
        // As Enter leaves it once the cell is saved.
        app.mode = AppMode::Interactive;
        assert!(app.interactive_state.is_in_table_mode());

        app.execute_action(crate::keybindings::Action::Quit);
        assert_eq!(app.mode, AppMode::ConfirmSaveBeforeQuit);
        app.execute_action(crate::keybindings::Action::CancelAction);
        assert_eq!(app.mode, AppMode::Interactive);
        assert!(app.interactive_state.is_in_table_mode());
    }

    /// Creating a file a link named, with edits unsaved: opening it asks
    /// about the edits. That question was closed unanswered, and the status
    /// said the file was opened.
    #[test]
    fn creating_a_linked_file_still_asks_about_unsaved_edits() {
        let (_dir, path, mut app) = file_app("# A\n\n| a | b |\n|---|---|\n| one | 2 |\n");
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "x");

        let new = path.with_file_name("new.md");
        app.pending_file_create = Some(new.clone());
        app.ask(AppMode::ConfirmFileCreate);
        app.confirm_file_create().unwrap();
        assert!(new.is_file());
        assert_eq!(app.mode, AppMode::ConfirmSaveBeforeNav);
        assert!(app.pending_navigation.is_some());
        assert_eq!(app.current_file_path, path, "not opened yet");
    }

    #[test]
    fn checkpoint_survives_interruption_and_save_as_is_exclusive() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("note.md");
        let mut app = App::new(
            crate::parse_markdown("# A"),
            "note.md".into(),
            file.clone(),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        let name = file.to_str().unwrap();
        app.save_copy(name).unwrap();
        assert!(app.save_copy(name).is_err());
        let md = "# A\n\n| x | y |\n|---|---|\n| one | two |\n";
        app.load_document(crate::parse_markdown(md), "note.md".into(), file);
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "new");
        app.checkpoint_in(|| Ok(dir.path().to_owned())).unwrap();
        let path = app.recovery.as_ref().unwrap().0.clone();
        drop(app);
        assert!(std::fs::read_to_string(path).unwrap().contains("new"));
    }

    #[test]
    fn checkpoint_tracks_edits_and_retries_failed_cleanup() {
        let (dir, _, mut app) = file_app("# A\n\n| a | b |\n|---|---|\n| one | 2 |\n");
        let state = || Ok(dir.path().to_owned());
        app.select_outline_index(0);
        edit_first_body_cell(&mut app, "first");
        app.checkpoint_in(state).unwrap();
        let path = app.recovery.as_ref().unwrap().0.clone();
        edit_first_body_cell(&mut app, "second");
        app.checkpoint_in(state).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            app.document.content
        );
        app.undo_last_edit().unwrap();
        app.checkpoint_in(state).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("first"));
        app.save_pending_edits_to_file().unwrap();

        // A directory in place of the draft makes remove_file fail even as root.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(app.checkpoint_in(state).is_err());
        assert!(app.recovery.is_some());
        std::fs::remove_dir(&path).unwrap();
        app.checkpoint_in(state).unwrap();
        assert!(app.recovery.is_none());
    }

    #[test]
    fn oversized_replacement_is_refused() {
        let (dir, path, mut app) = file_app("# A");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(101 * 1024 * 1024).unwrap();
        assert!(app.write_document("new").unwrap_err().contains("too large"));
        assert_eq!(file.metadata().unwrap().len(), 101 * 1024 * 1024);
        drop(dir);
    }

    #[cfg(unix)]
    #[test]
    fn concurrent_writer_keeps_the_lock() {
        let (_dir, path, mut app) = file_app("# A");
        let file = std::fs::File::open(path).unwrap();
        file.try_lock().unwrap();
        assert!(app.write_document("new").unwrap_err().contains("lock"));
    }
}
