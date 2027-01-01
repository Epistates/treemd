//! Text selection in the content pane.
//!
//! The mouse and the keyboard make the same selection: two cells in the
//! wrapped view, plus a mode. A selection is kept after it is copied, so it
//! can be adjusted and copied again; `Esc` lets it go.

use super::*;
use crate::tui::content_view::{SelectionLayout, SelectionMode, TextPoint, TextSelection};
use crate::tui::interactive::ElementId;
use ratatui::layout::{Position, Rect};
use std::sync::Arc;

/// Where the mode and the view were before a selection started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SelectionOrigin {
    pub(crate) mode: AppMode,
    pub(crate) focus: Focus,
    pub(crate) interactive_index: Option<usize>,
    pub(crate) scroll: usize,
}

/// A keyboard motion of the cursor end of a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectionMotion {
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
    First,
    Last,
    PageUp,
    PageDown,
}

type ElementSelection = (TextPoint, TextPoint, Option<(usize, usize)>);

impl App {
    /// Start a character or line selection, or return to the one already
    /// made. In interactive mode it starts on the selected element; in
    /// normal mode it starts on the first line on screen.
    pub(crate) fn start_text_selection(&mut self, line_mode: bool) {
        let mode = if line_mode {
            SelectionMode::Line
        } else {
            SelectionMode::Character
        };
        // v and V switch the shape of a selection already being made.
        if self.mode == AppMode::TextSelection {
            if let Some(selection) = &mut self.text_selection {
                selection.mode = mode;
            }
            return;
        }
        if !matches!(self.mode, AppMode::Normal | AppMode::Focused) {
            return;
        }
        let origin = self.selection_origin_now();

        if let Some(selection) = &mut self.text_selection {
            selection.mode = mode;
            self.selection_origin = Some(origin);
            self.mode = AppMode::TextSelection;
            self.focus = Focus::Content;
            return;
        }

        let view = Arc::clone(&self.content_view);
        if view.rows.is_empty() {
            self.set_status_message("Nothing to select");
            return;
        }
        let revision = self.document_revision;
        let width = view.width;
        let rows = view.rows.len();
        let top = self.content_scroll.min(rows - 1);

        let (anchor, cursor, bounds) = if origin.mode == AppMode::Focused {
            self.element_selection(&view, top, line_mode)
                .unwrap_or_else(|| {
                    let point = view.point_at(top, 0).unwrap_or(TextPoint {
                        row: top,
                        column: 0,
                    });
                    (point, point, None)
                })
        } else {
            let point = view.point_at(top, 0).unwrap_or(TextPoint {
                row: top,
                column: 0,
            });
            let end = view.point_at(top, usize::MAX).unwrap_or(point);
            if line_mode {
                (point, point, None)
            } else {
                (point, end, None)
            }
        };

        let marker = self.selected_interactive_element_id();
        let layout = SelectionLayout {
            revision,
            width,
            rows,
            content_key: view.content_key,
            marker,
        };
        let mut selection = TextSelection::new(anchor, cursor, mode, layout);
        selection.bounds_rows = bounds;
        self.text_selection = Some(selection);
        self.selection_origin = Some(origin);
        self.mode = AppMode::TextSelection;
        self.focus = Focus::Content;
        self.status_message = None;
    }

    /// Where the selected interactive element's text starts and the rows it
    /// is confined to. A code block's body leaves its fences out.
    fn element_selection(
        &self,
        view: &crate::tui::content_view::ContentView,
        top: usize,
        line_mode: bool,
    ) -> Option<ElementSelection> {
        let element = self.interactive_state.current_element()?;
        let scope = self.selection_scope(element).unwrap_or((top, top + 1));
        if scope.0 >= scope.1 {
            return None;
        }
        let first = scope.0.min(view.rows.len().saturating_sub(1));
        let last = scope
            .1
            .saturating_sub(1)
            .min(view.rows.len().saturating_sub(1));

        // A link is selected by its own text, not the whole line it is on.
        if !line_mode
            && matches!(element.element_type, ElementType::Link { .. })
            && let Some((row, columns)) = view.span_of(element.id)
            && row >= first
            && row <= last
            && !columns.is_empty()
        {
            return Some((
                TextPoint {
                    row,
                    column: columns.start,
                },
                TextPoint {
                    row,
                    column: columns.end - 1,
                },
                Some(scope),
            ));
        }

        let start = view.point_at(first, 0)?;
        let end = view.point_at(first, usize::MAX)?;
        Some((start, if line_mode { start } else { end }, Some(scope)))
    }

    /// The rows an interactive element's text is on.
    fn selection_scope(
        &self,
        element: &crate::tui::interactive::InteractiveElement,
    ) -> Option<(usize, usize)> {
        if let ElementType::CodeBlock {
            language, content, ..
        } = &element.element_type
        {
            // Equations have no fence rows, and can switch to compact form on resize.
            if language.as_deref() == Some("math") {
                return self
                    .content_view
                    .rows_of(element.id)
                    .or_else(|| self.element_rows(element));
            }
            // A diagram is a picture, not the code it was drawn from.
            if self
                .pictures
                .diagram_rows(language.as_deref(), content)
                .is_some()
            {
                return self.element_rows(element);
            }
            if let Some(body) = self.code_body_rows(element, language.as_deref()) {
                return Some(body);
            }
        }
        self.element_rows(element)
    }

    /// The code between a fenced block's fence or label rows, as wrapped
    /// rows. `None` when the block has no body to select.
    fn code_body_rows(
        &self,
        element: &crate::tui::interactive::InteractiveElement,
        language: Option<&str>,
    ) -> Option<(usize, usize)> {
        let lines = self.content_view.region_lines(element.id)?;
        let header = match self.code_fences {
            crate::config::CodeFences::Full => 1,
            crate::config::CodeFences::Label if language.is_some_and(|lang| !lang.is_empty()) => 1,
            _ => 0,
        };
        let footer = usize::from(matches!(self.code_fences, crate::config::CodeFences::Full));
        let body = lines.start + header..lines.end.saturating_sub(footer);
        if body.start >= body.end {
            return None;
        }
        let first = self.content_view.row_of_line(body.start);
        let end = self.content_view.row_of_line(body.end);
        (first < end).then_some((first, end))
    }

    /// Where a selection started, to go back to when it is done.
    pub(crate) fn selection_origin_now(&self) -> SelectionOrigin {
        SelectionOrigin {
            mode: self.mode,
            focus: self.focus,
            interactive_index: self.interactive_state.current_index,
            scroll: self.content_scroll,
        }
    }

    /// Start a mouse selection at the cell where the button went down.
    pub(crate) fn begin_mouse_text_selection(
        &mut self,
        origin: SelectionOrigin,
        area: Rect,
        at: Position,
    ) {
        let view = Arc::clone(&self.content_view);
        if view.rows.is_empty() {
            return;
        }
        let row = self.content_scroll + usize::from(at.y.saturating_sub(area.y));
        let column = usize::from(at.x.saturating_sub(area.x));
        let anchor = view
            .pointer_at(row, column)
            .unwrap_or(TextPoint { row: 0, column: 0 });
        let layout = SelectionLayout {
            revision: self.document_revision,
            width: view.width,
            rows: view.rows.len(),
            content_key: view.content_key,
            marker: self.selected_interactive_element_id(),
        };
        self.text_selection = Some(TextSelection::new(
            anchor,
            anchor,
            SelectionMode::Character,
            layout,
        ));
        self.selection_origin = Some(origin);
        self.mode = AppMode::TextSelection;
        self.focus = Focus::Content;
        self.text_dragging = true;
        // A drag is not a click: the next click starts the click pair afresh.
        self.selecting = None;
        self.status_message = None;
    }

    /// Move the cursor end of a mouse selection. The pointer is clamped to
    /// the text area, and going past its top or bottom scrolls the document.
    pub(crate) fn drag_mouse_text_selection(&mut self, area: Rect, at: Position) -> bool {
        if self.text_selection.is_none() {
            return false;
        }
        let mut changed = false;
        if at.y < area.y {
            let lines = usize::from(area.y - at.y).clamp(1, 8);
            let scroll = self.content_scroll.saturating_sub(lines);
            changed |= scroll != self.content_scroll;
            self.content_scroll = scroll;
        } else if at.y >= area.bottom() {
            let lines = usize::from(at.y - area.bottom() + 1).clamp(1, 8);
            let scroll = (self.content_scroll + lines).min(self.max_content_scroll());
            changed |= scroll != self.content_scroll;
            self.content_scroll = scroll;
        }

        let x = at.x.clamp(area.x, area.right().saturating_sub(1));
        let y = at.y.clamp(area.y, area.bottom().saturating_sub(1));
        let row = self.content_scroll + usize::from(y.saturating_sub(area.y));
        let column = usize::from(x.saturating_sub(area.x));
        let view = Arc::clone(&self.content_view);
        let Some(point) = view.pointer_at(row, column) else {
            return changed;
        };
        if let Some(selection) = &mut self.text_selection
            && selection.cursor != point
        {
            selection.cursor = point;
            changed = true;
        }
        changed
    }

    /// Keep scrolling while the button is held past the text's top or
    /// bottom. Terminals report a drag when the pointer moves, so without
    /// this a still pointer would stop at the edge.
    pub(crate) fn auto_scroll_text_selection(&mut self) -> bool {
        if !self.text_dragging {
            return false;
        }
        let Some(press) = self.text_press else {
            return false;
        };
        if press.at.y >= press.area.y && press.at.y < press.area.bottom() {
            return false;
        }
        self.drag_mouse_text_selection(press.area, press.at)
    }

    /// The interactive element whose marker should stay drawn while text is
    /// selected. Keeping it avoids shifting the text under the pointer.
    pub(crate) fn selected_interactive_element_id(&self) -> Option<ElementId> {
        let active = self.mode == AppMode::Focused
            || (self.mode == AppMode::CellEdit && !self.editing_explorer())
            || (self.mode == AppMode::TextSelection
                && self
                    .selection_origin
                    .is_some_and(|origin| origin.mode == AppMode::Focused));
        active
            .then(|| {
                self.interactive_state
                    .current_element()
                    .map(|element| element.id)
            })
            .flatten()
    }

    /// Drop the persistent selection without changing the mode.
    pub(crate) fn clear_text_selection(&mut self) {
        self.text_selection = None;
    }

    fn restore_selection_origin(&mut self, origin: SelectionOrigin, scroll: bool) {
        match origin.mode {
            AppMode::Focused => {
                // Never an index past the elements there are now.
                self.interactive_state.current_index = origin
                    .interactive_index
                    .filter(|&index| index < self.interactive_state.elements.len());
                if self.interactive_state.current_index.is_some() {
                    self.mode = AppMode::Focused;
                } else {
                    self.exit_interactive_mode();
                }
            }
            AppMode::Normal => {
                self.interactive_state.exit();
                self.mode = AppMode::Normal;
            }
            mode => self.mode = mode,
        }
        self.focus = origin.focus;
        if scroll {
            self.content_scroll = origin.scroll;
        }
    }

    /// Leave selection mode, keeping the selection and the text it names.
    pub(crate) fn finish_text_selection(&mut self) {
        self.text_dragging = false;
        self.text_press = None;
        if let Some(origin) = self.selection_origin.take() {
            self.restore_selection_origin(origin, false);
        }
        if self.mode == AppMode::TextSelection {
            self.mode = AppMode::Normal;
        }
    }

    /// Leave selection mode and let the selection go.
    pub(crate) fn cancel_text_selection(&mut self) {
        self.text_selection = None;
        self.finish_text_selection();
    }

    /// The selected text, if there is a selection.
    pub(crate) fn selected_text(&self) -> Option<String> {
        self.text_selection
            .as_ref()
            .map(|selection| self.content_view.selection_text(selection))
    }

    /// Copy the selection, leaving it in place. Returns whether there was
    /// something to copy.
    pub(crate) fn copy_text_selection(&mut self) -> bool {
        let Some(selection) = self.text_selection else {
            return false;
        };
        let mut text = self.selected_text().unwrap_or_default();
        if text.is_empty() && selection.mode == SelectionMode::Line {
            text.push('\n');
        }
        // A drag that stayed past the end of a line, or on an empty one,
        // names no text. Copying that would only empty the clipboard.
        if text.is_empty() {
            self.status_message = Some("Nothing selected to copy".to_string());
            return true;
        }
        let lines = text.bytes().filter(|&byte| byte == b'\n').count() + 1;
        let chars = text.chars().count();
        self.status_message = Some(match self.copy_to_clipboard(&text) {
            Ok(()) if lines == 1 => format!("✓ Copied {chars} character{}", plural(chars)),
            Ok(()) => format!("✓ Copied {lines} lines ({chars} characters)"),
            Err(error) => format!("✗ {error}"),
        });
        true
    }

    /// Copy the selection and leave selection mode, as `y` does in vim.
    pub(crate) fn yank_text_selection(&mut self) {
        if self.copy_text_selection() {
            self.finish_text_selection();
        }
    }

    /// A short description for the status bar.
    pub(crate) fn selection_summary(&self) -> Option<String> {
        let selection = self.text_selection.as_ref()?;
        let lines = selection.line_count();
        Some(format!(
            "{lines} line{} selected",
            if lines == 1 { "" } else { "s" }
        ))
    }

    /// Drop a selection whose document or layout has moved under it.
    pub(crate) fn validate_text_selection(&mut self) {
        let valid = self.text_selection.is_some_and(|selection| {
            selection.layout.content_key == self.content_view.content_key
                && selection.layout.marker == self.selected_interactive_element_id()
                && selection.layout.revision == self.document_revision
                && selection.layout.width == self.content_view.width
                && selection.layout.rows == self.content_view.rows.len()
        });
        if !valid && self.text_selection.is_some() {
            self.text_selection = None;
            if self.mode == AppMode::TextSelection {
                self.finish_text_selection();
            }
        }
    }

    /// Move the cursor end of the selection, keeping the anchor.
    pub(crate) fn move_text_selection(&mut self, motion: SelectionMotion) {
        let view = Arc::clone(&self.content_view);
        let Some(selection) = &mut self.text_selection else {
            return;
        };
        if view.rows.is_empty() {
            return;
        }
        let (first, last) = selection.bounds_rows.unwrap_or((0, view.rows.len() - 1));
        let first = first.min(view.rows.len() - 1);
        let last = last.min(view.rows.len() - 1).max(first);
        let clamp_row = |row: usize| row.clamp(first, last);
        let cursor = selection.cursor;
        let row_width = |row: usize| {
            view.point_at(row, usize::MAX)
                .map_or(0, |point| point.column.saturating_add(1))
        };
        let last_column = |row: usize| row_width(row).saturating_sub(1);
        let page = usize::from(self.content_viewport_height.max(1));

        let moved = match motion {
            SelectionMotion::Left => {
                if let Some(column) = view.step_column(cursor.row, cursor.column, false) {
                    TextPoint {
                        row: cursor.row,
                        column,
                    }
                } else if cursor.row > first {
                    let row = cursor.row - 1;
                    TextPoint {
                        row,
                        column: last_column(row),
                    }
                } else {
                    cursor
                }
            }
            SelectionMotion::Right => {
                if let Some(column) = view.step_column(cursor.row, cursor.column, true) {
                    TextPoint {
                        row: cursor.row,
                        column,
                    }
                } else if cursor.row < last {
                    TextPoint {
                        row: cursor.row + 1,
                        column: 0,
                    }
                } else {
                    cursor
                }
            }
            SelectionMotion::Up => TextPoint {
                row: clamp_row(cursor.row.saturating_sub(1)),
                column: cursor.column,
            },
            SelectionMotion::Down => TextPoint {
                row: clamp_row(cursor.row.saturating_add(1)),
                column: cursor.column,
            },
            SelectionMotion::LineStart => TextPoint {
                row: cursor.row,
                column: 0,
            },
            SelectionMotion::LineEnd => TextPoint {
                row: cursor.row,
                column: last_column(cursor.row),
            },
            SelectionMotion::First => TextPoint {
                row: first,
                column: cursor.column,
            },
            SelectionMotion::Last => TextPoint {
                row: last,
                column: cursor.column,
            },
            SelectionMotion::PageUp => TextPoint {
                row: clamp_row(cursor.row.saturating_sub(page)),
                column: cursor.column,
            },
            SelectionMotion::PageDown => TextPoint {
                row: clamp_row(cursor.row.saturating_add(page)),
                column: cursor.column,
            },
        };
        let row = clamp_row(moved.row);
        let column = view
            .point_at(row, moved.column)
            .map_or(0, |point| point.column);
        selection.cursor = TextPoint { row, column };

        // Keep the moving end visible, as a cursor is in an editor.
        let viewport = usize::from(self.content_viewport_height.max(1));
        if row < self.content_scroll {
            self.content_scroll = row;
        } else if row >= self.content_scroll + viewport {
            self.content_scroll = row + 1 - viewport;
        }
        self.content_scroll = self.content_scroll.min(self.max_content_scroll());
    }

    pub(crate) fn swap_text_selection_ends(&mut self) {
        if let Some(selection) = &mut self.text_selection {
            std::mem::swap(&mut selection.anchor, &mut selection.cursor);
        }
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::terminal_compat::ColorMode;
    use crate::tui::ui;

    fn app_with(md: &str) -> App {
        App::new(
            crate::parser::parse_markdown(md),
            "t.md".into(),
            std::path::PathBuf::from("t.md"),
            crate::Config::default(),
            ColorMode::Rgb,
            false,
        )
    }

    fn draw(app: &mut App) {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| ui::render(frame, app)).unwrap();
    }

    /// A kept selection does not take the Esc meant for a palette opened
    /// after it: the palette closes first, then the selection.
    #[test]
    fn esc_closes_a_later_palette_before_a_kept_selection() {
        let mut app = app_with("# A\n\nSome text here.\n");
        draw(&mut app);
        app.execute_action(Action::StartTextSelection);
        app.execute_action(Action::CopyTextSelection);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.text_selection.is_some());

        app.execute_action(Action::OpenCommandPalette);
        assert_eq!(app.mode, AppMode::CommandPalette);
        app.execute_action(Action::ExitMode);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.text_selection.is_some(), "the palette closed first");

        app.execute_action(Action::ExitMode);
        assert!(app.text_selection.is_none());
    }

    /// `l` and `h` move a character at a time, a wide one included, where
    /// a cell at a time made the first press on 漢 seem to do nothing.
    #[test]
    fn keyboard_motion_steps_over_a_wide_character_at_once() {
        let mut app = app_with("# A\n\n漢字ab\n");
        draw(&mut app);
        let row = (0..app.content_view.rows.len())
            .find(|&row| app.content_view.rows[row].to_string().starts_with('漢'))
            .unwrap();
        app.content_scroll = row;
        app.execute_action(Action::StartTextSelection);
        app.execute_action(Action::TextSelectionLineStart);
        assert_eq!(app.selected_text().as_deref(), Some("漢"));
        app.execute_action(Action::TextSelectionRight);
        assert_eq!(app.selected_text().as_deref(), Some("漢字"));
        app.execute_action(Action::TextSelectionRight);
        assert_eq!(app.selected_text().as_deref(), Some("漢字a"));
        app.execute_action(Action::TextSelectionLeft);
        assert_eq!(app.selected_text().as_deref(), Some("漢字"));
    }

    /// Without a fence or label row, the `→ ` marking the selected block is
    /// drawn on its first line of code. It marks the block and is not copied.
    #[test]
    fn the_selected_element_marker_is_not_copied() {
        for fences in [
            crate::config::CodeFences::None,
            crate::config::CodeFences::Label,
        ] {
            let mut app = app_with("# A\n\n```\nfoo bar\nbaz\n```\n");
            app.code_fences = fences;
            draw(&mut app);
            app.enter_interactive_mode();
            draw(&mut app);
            app.execute_action(Action::StartTextSelection);
            assert_eq!(
                app.selected_text().as_deref(),
                Some("foo bar"),
                "{fences:?}"
            );
            app.execute_action(Action::TextSelectionDown);
            assert_eq!(app.selected_text().as_deref(), Some("foo bar\nbaz"));
        }
    }

    #[test]
    fn an_equation_copies_as_source_and_visual_selection_includes_both_terms() {
        let mut app = app_with("# A\n\n$$\\frac{a}{b}$$\n");
        draw(&mut app);
        app.enter_interactive_mode();
        draw(&mut app);
        assert_eq!(app.current_element_text().unwrap().0.trim(), r"\frac{a}{b}");
        app.execute_action(Action::StartTextSelection);
        assert_eq!(app.selected_text().unwrap().trim(), "a");
        app.execute_action(Action::TextSelectionDown);
        app.execute_action(Action::TextSelectionDown);
        let selected = app.selected_text().unwrap();
        assert_eq!(
            selected.lines().map(str::trim).collect::<Vec<_>>(),
            ["a", "───", "b"]
        );
    }

    #[test]
    fn interactive_selection_of_code_leaves_the_fences_out() {
        let mut app = app_with("# A\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n");
        draw(&mut app);
        app.enter_interactive_mode();
        assert!(matches!(
            app.interactive_state
                .current_element()
                .map(|e| &e.element_type),
            Some(ElementType::CodeBlock { .. })
        ));

        app.execute_action(Action::StartTextSelection);
        let selection = app.text_selection.expect("selection");
        assert_eq!(app.mode, AppMode::TextSelection);
        assert_eq!(app.selected_text().as_deref(), Some("fn main() {"));
        assert!(selection.bounds_rows.is_some(), "scoped to the code body");
        assert!(!app.selected_text().unwrap().contains("```"));

        app.execute_action(Action::TextSelectionDown);
        assert_eq!(
            app.selected_text().as_deref(),
            Some("fn main() {\n    println")
        );

        app.execute_action(Action::TextSelectionLineEnd);
        assert_eq!(
            app.selected_text().as_deref(),
            Some("fn main() {\n    println!(\"hi\");")
        );

        app.execute_action(Action::CopyTextSelection);
        assert_eq!(app.mode, AppMode::Focused);
        assert!(app.text_selection.is_some(), "the copy keeps the selection");

        app.execute_action(Action::ExitInteractiveMode);
        assert_eq!(app.mode, AppMode::Focused);
        assert!(app.text_selection.is_none(), "Esc clears the selection");
    }

    #[test]
    fn interactive_selection_of_a_link_is_just_its_text() {
        let mut app = app_with("# A\n\n[treemd](https://example.com)\n");
        draw(&mut app);
        app.enter_interactive_mode();
        assert!(matches!(
            app.interactive_state
                .current_element()
                .map(|e| &e.element_type),
            Some(ElementType::Link { .. })
        ));

        app.execute_action(Action::StartTextSelection);
        assert_eq!(app.selected_text().as_deref(), Some("treemd"));
    }

    #[test]
    fn normal_y_prefers_a_persistent_selection() {
        let mut app = app_with("# A\n\nalpha beta\n");
        draw(&mut app);
        app.execute_action(Action::StartLineSelection);
        assert_eq!(app.mode, AppMode::TextSelection);
        app.execute_action(Action::CopyTextSelection);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.text_selection.is_some());

        app.execute_action(Action::CopyContent);
        assert!(app.text_selection.is_some());
        assert!(
            app.status_message
                .as_deref()
                .is_some_and(|message| message.contains("Copied") || message.contains("Clipboard")),
            "{:?}",
            app.status_message
        );

        app.execute_action(Action::ExitMode);
        assert!(app.text_selection.is_none());
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn keyboard_selection_scrolls_the_moving_end_into_view() {
        let body: String = (0..120).map(|i| format!("line {i}\n\n")).collect();
        let mut app = app_with(&format!("# A\n\n{body}"));
        draw(&mut app);
        app.content_scroll = 0;
        app.execute_action(Action::StartLineSelection);
        app.execute_action(Action::TextSelectionLast);

        let selection = app.text_selection.expect("selection");
        assert!(selection.cursor.row > 0);
        assert!(
            app.content_scroll > 0,
            "the cursor end is brought on screen"
        );
        assert!(
            selection.cursor.row < app.content_scroll + usize::from(app.content_viewport_height)
        );
    }

    /// Two sections with the same shape used to compare equal, so the
    /// selection stayed painted over text it was never made in.
    #[test]
    fn selection_is_dropped_when_another_section_has_the_same_layout() {
        let mut app = app_with("# A\n\nalpha beta\n\n# B\n\ngamma delta\n");
        draw(&mut app);
        app.execute_action(Action::StartLineSelection);
        app.execute_action(Action::CopyTextSelection);
        assert!(app.text_selection.is_some(), "the copy keeps it");
        let before = app.content_view.content_key;

        app.select_outline_index(1);
        draw(&mut app);
        assert_eq!(app.selected_heading_text(), Some("B"));
        assert_ne!(app.content_view.content_key, before);
        assert!(
            app.text_selection.is_none(),
            "the old section's selection is not drawn over this one"
        );
    }

    /// The selected element's marker is a glyph in the line, not paint:
    /// leaving it in place would make a copy include `→`/`▸`.
    #[test]
    fn selection_is_dropped_when_the_interactive_marker_changes() {
        let mut app = app_with("# A\n\n[treemd](https://example.com)\n");
        draw(&mut app);
        app.execute_action(Action::StartLineSelection);
        app.execute_action(Action::CopyTextSelection);
        assert!(app.text_selection.is_some());
        assert_eq!(app.selected_text().as_deref(), Some("treemd"));
        let before = app.content_view.content_key;

        app.enter_interactive_mode();
        draw(&mut app);
        assert_eq!(app.content_view.content_key, before);
        assert!(
            app.text_selection.is_none(),
            "the marker moves the text the selection named"
        );
    }
}
