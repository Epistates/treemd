//! The outline as a popup over the whole document.
//!
//! The content always shows the whole document. Moving through the open popup
//! scrolls it to each heading, a little below the top so what comes before
//! stays in view, its section highlighted; Enter keeps it there, the
//! highlight lasting a moment longer, and Esc goes back to where it was.

use super::*;
use std::time::{Duration, Instant};

/// Where to scroll the whole document once it is laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PopupScroll {
    /// To this heading, by its index in the document, while choosing.
    Heading(usize),
    /// To this heading, chosen: it is highlighted for a moment.
    Jump(usize),
    /// Back to this row.
    Row(usize),
}

/// How long the section jumped to stays highlighted.
const JUMP_HIGHLIGHT: Duration = Duration::from_millis(600);

impl App {
    /// Whether the outline is showing as a popup over the content.
    pub fn is_outline_popup_open(&self) -> bool {
        self.outline_popup && self.show_outline
    }

    /// Open the popup on the heading at the top of the screen, leaving the
    /// document where it is.
    pub(super) fn open_outline_popup(&mut self) {
        self.popup_return_row = self.content_scroll;
        let current = self.heading_at_row(self.content_scroll);
        self.show_outline = true;
        self.focus = Focus::Outline;
        if let Some(index) = current {
            self.select_by_heading_index(index);
        }
        // Selecting where the document already is moves nothing
        self.sync_previous_selection();
    }

    /// Close the popup and show the whole document again, at the selected
    /// heading when `jump`, else back where it was.
    pub(super) fn close_outline_popup(&mut self, jump: bool) {
        let scroll = if jump {
            self.selected_heading_index()
                .map_or(PopupScroll::Row(0), PopupScroll::Jump)
        } else {
            PopupScroll::Row(self.popup_return_row)
        };
        self.clear_outline_search();
        // The whole document is the first entry in popup mode
        self.select_outline_index(0);
        self.pending_popup_scroll = Some(scroll);
        self.show_outline = false;
        self.focus = Focus::Content;
    }

    /// Go to heading `index` of the document. In the sidebar that selects
    /// it, unfolding what hides it. With the outline a popup that is closed
    /// the document is scrolled to it, as choosing it in the popup would.
    ///
    /// Selecting it there moved nothing, the popup being the only thing a
    /// selection scrolled for, so a link to a heading and a bookmark did
    /// nothing at all, and left a heading selected under a pane showing
    /// the whole document.
    pub(super) fn go_to_heading(&mut self, index: usize) {
        if self.outline_popup && !self.show_outline {
            self.pending_popup_scroll = Some(PopupScroll::Jump(index));
            return;
        }
        self.reveal_heading(index);
        self.select_by_heading_index(index);
    }

    /// Scroll to the heading selected in the open popup. Once it has closed
    /// the scroll it asked for stands.
    pub(super) fn scroll_to_popup_selection(&mut self) {
        if self.is_outline_popup_open() {
            self.pending_popup_scroll = Some(
                self.selected_heading_index()
                    .map_or(PopupScroll::Row(0), PopupScroll::Heading),
            );
        }
    }

    /// Scroll as asked, now the whole document is laid out.
    pub(crate) fn apply_popup_scroll(&mut self) {
        let Some(scroll) = self.pending_popup_scroll.take() else {
            return;
        };
        let row = match scroll {
            PopupScroll::Heading(index) | PopupScroll::Jump(index) => {
                let rows = self.section_rows(index);
                let until =
                    matches!(scroll, PopupScroll::Jump(_)).then(|| Instant::now() + JUMP_HIGHLIGHT);
                let start = rows.start;
                self.section_highlight = Some((rows, until));
                // A quarter of the screen above the heading shows what leads to it
                let context = usize::from(self.content_viewport_height / 4);
                start.saturating_sub(context)
            }
            PopupScroll::Row(row) => {
                self.section_highlight = None;
                row
            }
        };
        self.content_scroll = row.min(self.max_content_scroll());
    }

    /// How long the jumped-to section stays highlighted, zero once it is due
    /// to go, `None` when no highlight is timed.
    pub fn section_highlight_expires_in(&self) -> Option<Duration> {
        let (_, until) = self.section_highlight.as_ref()?;
        until.map(|until| until.saturating_duration_since(Instant::now()))
    }

    /// The rows to highlight, if the highlight has not run out.
    pub(crate) fn section_highlight_rows(&mut self) -> Option<std::ops::Range<usize>> {
        if self.section_highlight_expires_in() == Some(Duration::ZERO) {
            self.section_highlight = None;
        }
        self.section_highlight
            .as_ref()
            .map(|(rows, _)| rows.clone())
    }

    /// The row each heading of the document starts on, in document order,
    /// in the layout the whole document was last drawn in. `None` for a
    /// heading that is not drawn as one of its own: in a quote, or in a
    /// `<details>` block.
    ///
    /// The headings drawn were taken to be the document's, one for one.
    /// They are the top-level ones only, so past a heading in a quote every
    /// later one was a row out, and the popup showed and jumped to the
    /// wrong section. In the raw view, which draws no headings, every jump
    /// went to the top.
    fn heading_starts(&self) -> Vec<Option<usize>> {
        let view = &self.content_view;
        let headings = &self.document.headings;
        if self.show_raw_source {
            // One line of the view for each line of the file.
            let content = &self.document.content;
            return headings
                .iter()
                .map(|heading| {
                    let before = &content[..heading.offset.min(content.len())];
                    Some(view.row_of_line(before.matches('\n').count()))
                })
                .collect();
        }
        let mut drawn = view.headings.iter().peekable();
        headings
            .iter()
            .map(|heading| {
                let anchor = crate::parser::content::slugify(&heading.text);
                let (line, ..) = drawn.next_if(|(_, level, drawn)| {
                    *level == heading.level && drawn.as_deref().is_none_or(|drawn| drawn == anchor)
                })?;
                Some(view.row_of_line(*line))
            })
            .collect()
    }

    /// The rows of a heading's section: from its heading to the next heading
    /// at its level or above, its subsections included.
    fn section_rows(&self, index: usize) -> std::ops::Range<usize> {
        let starts = self.heading_starts();
        // A heading not drawn as one is shown from the one before it.
        let Some(start) = starts
            .get(..=index)
            .and_then(|until| until.iter().rev().find_map(|start| *start))
        else {
            return 0..0;
        };
        let headings = &self.document.headings;
        let level = headings.get(index).map_or(1, |heading| heading.level);
        let end = (index + 1..starts.len())
            .filter(|&next| headings[next].level <= level)
            .find_map(|next| starts[next])
            .unwrap_or(self.content_view.rows.len());
        start..end.max(start)
    }

    /// The heading whose section the given row of the whole document is in.
    pub(super) fn heading_at_row(&self, row: usize) -> Option<usize> {
        self.heading_starts()
            .iter()
            .rposition(|start| start.is_some_and(|start| start <= row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keybindings::Action;

    fn popup_app() -> App {
        let mut config = Config::default();
        config.ui.outline_popup = true;
        App::new(
            crate::parser::parse_markdown("# One\n\none\n\n# Two\n\ntwo\n\n# Three\n\nthree\n"),
            "t.md".into(),
            PathBuf::from("t.md"),
            config,
            ColorMode::Rgb,
            false,
        )
    }

    /// The popup starts closed, on the whole document, keys on the content.
    #[test]
    fn popup_starts_closed_on_the_whole_document() {
        let app = popup_app();
        assert!(!app.is_outline_popup_open());
        assert_eq!(app.focus, Focus::Content);
        assert_eq!(app.selected_heading_text(), Some(DOCUMENT_OVERVIEW));
    }

    /// Enter goes back to the whole document, to scroll to the chosen heading.
    #[test]
    fn enter_shows_the_whole_document_at_the_heading() {
        let mut app = popup_app();
        app.execute_action(Action::ToggleOutline);
        assert!(app.is_outline_popup_open());
        assert_eq!(app.focus, Focus::Outline);

        app.execute_action(Action::Next);
        app.execute_action(Action::Next);
        assert_eq!(app.selected_heading_text(), Some("Two"));
        app.execute_action(Action::ToggleExpand);

        assert!(!app.is_outline_popup_open());
        assert_eq!(app.focus, Focus::Content);
        assert_eq!(app.selected_heading_text(), Some(DOCUMENT_OVERVIEW));
        assert_eq!(app.pending_popup_scroll, Some(PopupScroll::Jump(1)));
    }

    /// Esc goes back to the whole document where it was.
    #[test]
    fn escape_returns_to_where_it_was() {
        let mut app = popup_app();
        app.content_scroll = 3;
        app.execute_action(Action::ToggleOutline);
        app.execute_action(Action::Next);
        app.execute_action(Action::ExitMode);
        assert!(!app.is_outline_popup_open());
        assert_eq!(app.selected_heading_text(), Some(DOCUMENT_OVERVIEW));
        assert_eq!(app.pending_popup_scroll, Some(PopupScroll::Row(3)));
    }

    /// Tab, which moves to the outline in the sidebar, opens and closes the
    /// popup, as the footer says.
    #[test]
    fn tab_opens_and_closes_the_popup() {
        let mut app = popup_app();
        app.execute_action(Action::ToggleFocus);
        assert!(app.is_outline_popup_open());
        assert_eq!(app.focus, Focus::Outline);
        app.execute_action(Action::ToggleFocus);
        assert!(!app.is_outline_popup_open());
        assert_eq!(app.focus, Focus::Content);
    }

    /// The sidebar is untouched: Enter still folds there.
    #[test]
    fn sidebar_enter_still_folds() {
        let mut app = App::new(
            crate::parser::parse_markdown("# One\n\n## Sub\n\ntext\n"),
            "t.md".into(),
            PathBuf::from("t.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        );
        let before = app.outline_items.len();
        app.execute_action(Action::ToggleExpand);
        assert!(app.show_outline);
        assert_ne!(app.outline_items.len(), before);
    }

    fn popup_app_with(md: &str) -> App {
        let mut config = Config::default();
        config.ui.outline_popup = true;
        App::new(
            crate::parser::parse_markdown(md),
            "t.md".into(),
            PathBuf::from("t.md"),
            config,
            ColorMode::Rgb,
            false,
        )
    }

    /// Draw a frame, and return the rows of the content pane's text.
    fn draw(app: &mut App) -> Vec<String> {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| crate::tui::ui::render(frame, app))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (2..22)
            .map(|y| (2..78).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect()
    }

    fn long_doc() -> String {
        let body: String = (0..30).map(|i| format!("line {i}\n\n")).collect();
        format!("# One\n\n{body}# Two\n\n[to three](#three)\n\n{body}# Three\n\n{body}")
    }

    /// A link to a heading selected it, which with the popup closed moved
    /// nothing: the document stayed where it was, under a heading selected
    /// in an outline that was not showing. A bookmark did the same.
    #[test]
    fn a_link_to_a_heading_scrolls_the_whole_document_to_it() {
        let mut app = popup_app_with(&long_doc());
        draw(&mut app);
        app.jump_to_anchor("three").unwrap();
        let rows = draw(&mut app);
        assert!(app.content_scroll > 0);
        assert!(rows.iter().any(|row| row.starts_with("Three")), "{rows:#?}");
        assert_eq!(app.selected_heading_text(), Some(DOCUMENT_OVERVIEW));

        // Back to the top, and to the bookmark set on Two in the popup,
        // which opens on One.
        app.content_scroll = 0;
        app.execute_action(Action::ToggleOutline);
        app.execute_action(Action::Next);
        assert_eq!(app.selected_heading_text(), Some("Two"));
        app.execute_action(Action::SetBookmark);
        app.execute_action(Action::ExitMode);
        draw(&mut app);
        assert_eq!(app.content_scroll, 0);
        app.execute_action(Action::JumpToBookmark);
        let rows = draw(&mut app);
        assert!(rows.iter().any(|row| row.starts_with("Two")), "{rows:#?}");
    }

    /// The headings drawn were counted off against the document's, one for
    /// one, but a heading in a quote is not drawn as one. Every heading
    /// after it was then taken for the one before.
    #[test]
    fn a_heading_in_a_quote_does_not_put_the_later_ones_out() {
        let body: String = (0..30).map(|i| format!("line {i}\n\n")).collect();
        let md =
            format!("# One\n\n> ## Quoted\n>\n> text\n\n{body}# Two\n\n{body}# Three\n\n{body}");
        let mut app = popup_app_with(&md);
        assert_eq!(
            app.document.headings.len(),
            4,
            "the quoted one is a heading"
        );
        draw(&mut app);
        app.execute_action(Action::ToggleOutline);
        for _ in 0..4 {
            app.execute_action(Action::Next);
        }
        assert_eq!(app.selected_heading_text(), Some("Three"));
        app.execute_action(Action::ToggleExpand);
        let rows = draw(&mut app);
        let context = usize::from(app.content_viewport_height / 4);
        assert!(rows[context].starts_with("Three"), "{rows:#?}");
    }

    /// The raw view draws the file's lines and no headings, so every jump
    /// went to the top.
    #[test]
    fn a_jump_in_the_raw_view_lands_on_the_headings_line() {
        let mut app = popup_app_with(&long_doc());
        app.toggle_raw_source();
        draw(&mut app);
        app.jump_to_anchor("three").unwrap();
        let rows = draw(&mut app);
        let context = usize::from(app.content_viewport_height / 4);
        assert!(rows[context].contains("# Three"), "{rows:#?}");
    }

    /// The filter is over the outline, so asking for it opens the popup.
    #[test]
    fn filtering_the_outline_opens_the_popup() {
        let mut app = popup_app_with(&long_doc());
        app.execute_action(Action::EnterSearchMode);
        assert!(app.is_outline_popup_open());
        assert_eq!(app.outline_search, OutlineSearch::Typing);
    }

    /// With the whole document on screen, a task under any heading is one
    /// of the document's, whatever the outline has selected.
    #[test]
    fn a_task_is_ticked_wherever_it_is_in_the_whole_document() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("note.md");
        let md = "---\ntitle: t\n---\n\n# One\n\n- [ ] first\n\n# Two\n\n- [ ] second\n";
        std::fs::write(&path, md).unwrap();
        let mut config = Config::default();
        config.ui.outline_popup = true;
        let mut app = App::new(
            crate::parser::parse_markdown(md),
            "note.md".into(),
            path.clone(),
            config,
            ColorMode::Rgb,
            false,
        );
        draw(&mut app);
        // The filter leaves a heading selected once the popup has closed.
        app.execute_action(Action::ToggleOutline);
        app.execute_action(Action::ToggleTodoFilter);
        app.execute_action(Action::ExitMode);
        app.execute_action(Action::ExitMode);
        let rows = draw(&mut app);
        assert!(
            !rows.iter().any(|row| row.contains("title: t")),
            "{rows:#?}"
        );

        app.enter_interactive_mode();
        let task = app
            .interactive_state
            .elements
            .iter()
            .rposition(|e| matches!(e.element_type, ElementType::Checkbox { .. }))
            .unwrap();
        app.interactive_state.current_index = Some(task);
        app.activate_interactive_element().unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .ends_with("- [ ] first\n\n# Two\n\n- [x] second\n")
        );
    }
}
