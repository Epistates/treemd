mod popups;
#[cfg(test)]
pub(crate) mod screenshots;
pub(crate) mod table;
pub mod util;
mod widgets;

use crate::config::CodeFences;
use crate::keybindings::{Action, KeybindingMode};
use crate::tui::app::{App, AppMode, Focus, OutlineSearch, Overlay, Target, Targets};
use crate::tui::content_view::{ContentView, Region, Rendered};
use crate::tui::interactive::{ElementId, Pictures};
use crate::tui::theme::Theme;
use popups::{
    render_command_palette, render_file_create_confirm, render_file_picker, render_help_popup,
    render_link_picker, render_save_before_nav_confirm, render_save_before_quit_confirm,
    render_save_width_confirm, render_theme_picker,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, HighlightSpacing, List, ListItem, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState,
};
use table::document_table;
use util::detect_checkbox_in_text;

/// The narrowest the outline is drawn, and the narrowest the content beside
/// it. A terminal with room for less than both shows the content alone.
pub(crate) const MIN_OUTLINE_WIDTH: u16 = 20;
pub(crate) const MIN_CONTENT_WIDTH: u16 = 40;

pub fn render(frame: &mut Frame, app: &mut App) {
    if app.is_image_modal_open() {
        app.clear_expired_status_message();
        app.section_highlight_rows();
        app.targets = Targets::new(frame.area());
        render_image_modal(frame, app, frame.area());
        return;
    }

    // Lay the section out again if what is drawn as pictures has changed:
    // a diagram's size arrived, or one could not be drawn.
    app.reindex_if_pictures_changed();

    // Update content metrics before rendering to ensure content height and scroll are correct
    app.update_content_metrics();

    // Clear expired status messages (auto-dismiss after timeout)
    app.clear_expired_status_message();

    let area = frame.area();

    // The theme's background and text color under everything, so no cell a
    // widget leaves unstyled shows the terminal's own: a light theme had a
    // dark title bar. The terminal theme's colors are the terminal's.
    frame.render_widget(Block::new().style(app.theme.content_style()), area);

    // The rows of the screen, top to bottom. The search bar takes one only
    // while a search is on: the outline's filter, or the document's (typing
    // or reading its results).
    let show_search_bar = app.outline_search.is_on() || app.mode == AppMode::DocSearch;
    let [title, search, content_area, status, footer] = area.layout(&Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(u16::from(show_search_bar)),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ]));

    // What this frame draws that the mouse can act on, front-most last. A
    // popup covers everything but the footer, whose hints are its keys.
    let mut targets = Targets::new(Rect {
        height: area.height.saturating_sub(footer.height),
        ..area
    });

    // Render title bar
    render_title_bar(frame, app, title, &mut targets);

    // Update viewport height for scroll calculations (subtract 2 for block borders)
    app.set_viewport_height(content_area.height.saturating_sub(2));

    // Decide whether to show outline based on terminal width
    let effective_show_outline = app.show_outline
        && !app.outline_popup
        && content_area.width >= MIN_OUTLINE_WIDTH + MIN_CONTENT_WIDTH;
    // With no outline on screen the keys go to what is. In a terminal too
    // narrow for it they still moved through the outline, unseen, and the
    // section changed where the text should have scrolled.
    if !effective_show_outline && !app.is_outline_popup_open() {
        app.focus = Focus::Content;
    }

    // Render outline (left pane) only if effectively visible (user toggle AND enough width)
    if effective_show_outline {
        // The outline takes its share and the content the rest. As two
        // shares, the second was 100 less the first, which a width past
        // 100 in the config took below zero.
        let [outline, content] = content_area.layout(&Layout::horizontal([
            Constraint::Length(
                ((u32::from(content_area.width) * u32::from(app.outline_width) / 100) as u16)
                    .clamp(MIN_OUTLINE_WIDTH, content_area.width - MIN_CONTENT_WIDTH),
            ),
            Constraint::Fill(1),
        ]));
        targets.add(outline, Target::Pane(Focus::Outline));
        targets.add(content, Target::Pane(Focus::Content));
        render_outline(frame, app, outline, &mut targets);
        // Render content (right pane)
        render_content(frame, app, content, &mut targets);
        // The border between them, and the padding beside it, so there is
        // more than one column to catch.
        targets.add(
            Rect {
                width: 2,
                ..content.inner(ratatui::layout::Margin::new(0, 1))
            },
            Target::Divider,
        );
    } else {
        // Full-width content
        targets.add(content_area, Target::Pane(Focus::Content));
        render_content(frame, app, content_area, &mut targets);
    }

    if app.is_outline_popup_open() {
        render_outline_popup(frame, app, content_area, &mut targets);
    }

    // The search bar, once the content is laid out: its count is of the
    // matches in what is now on screen.
    if show_search_bar {
        render_search_bar(frame, app, search);
    }

    // Render status bar at bottom
    render_status_bar(frame, app, status, &mut targets);

    // Render keybinding hints footer
    render_footer(frame, app, footer, &mut targets);

    // Render the popup in front, if any
    match app.overlay {
        Some(Overlay::Help) => render_help_popup(frame, app, area, &mut targets),
        Some(Overlay::ThemePicker) => render_theme_picker(frame, app, area, &mut targets),
        None => {}
    }

    // Render link picker if in link follow mode with links
    if matches!(app.mode, crate::tui::app::AppMode::LinkFollow) && !app.links_in_view.is_empty() {
        render_link_picker(frame, app, area, &mut targets);
    }

    // Render file picker modal (FileSearch is only used as a fallback for old code)
    app.file_picker.preview_visible =
        app.mode == AppMode::FilePicker && area.width >= 88 && area.height >= 16;
    if app.mode == AppMode::FilePicker {
        render_file_picker(frame, app, area, &mut targets);
    }

    // Render file creation confirmation dialog
    if matches!(app.mode, AppMode::ConfirmFileCreate)
        && let Some(message) = &app.pending_file_create_message
    {
        render_file_create_confirm(frame, message, &app.theme, &mut targets);
    }

    // Render save width confirmation dialog
    if matches!(app.mode, AppMode::ConfirmSaveWidth) {
        render_save_width_confirm(frame, app.outline_width, &app.theme, &mut targets);
    }

    // Render save before quit confirmation dialog
    if matches!(app.mode, AppMode::ConfirmSaveBeforeQuit) {
        render_save_before_quit_confirm(frame, app.pending_edits.len(), &app.theme, &mut targets);
    }

    // Render save before navigate confirmation dialog
    if matches!(app.mode, AppMode::ConfirmSaveBeforeNav) {
        render_save_before_nav_confirm(frame, app.pending_edits.len(), &app.theme, &mut targets);
    }

    // Render command palette
    if app.mode == AppMode::CommandPalette || app.editing_explorer() {
        render_command_palette(frame, app, &mut targets);
    }

    if app.mode == AppMode::CellEdit {
        let rect = targets.area(if app.cell_edit_row == 0 {
            Target::Sort(app.cell_edit_col)
        } else {
            Target::Cell(app.command_palette.selected, app.cell_edit_col)
        });
        let area = rect.filter(|r| !r.is_empty()).unwrap_or(status);
        // Keep the draft in the explorer’s active cell.
        targets.add(area, Target::Popup);
        popups::render_cell_input(frame, app, area);
    }
    app.targets = targets;
}

/// The top row: the app and the document on the left, its size on the right.
fn render_title_bar(frame: &mut Frame, app: &App, area: Rect, targets: &mut Targets) {
    let theme = &app.theme;
    let brand = Span::styled(
        " treemd  ",
        Style::default()
            .fg(theme.title_bar_fg)
            .add_modifier(Modifier::BOLD),
    );
    let count = app.document.headings.len();
    let right = Span::styled(
        format!("{count} heading{} ", if count == 1 { "" } else { "s" }),
        Style::default().fg(theme.help_desc_fg),
    );
    // Draw and hit-test the same clipped filename. Reserve a gap before
    // the heading count and give the filename priority on small screens.
    let prefix = brand.width() as u16;
    let available = area.width.saturating_sub(prefix);
    let show_count = available as usize >= right.width() + 9;
    let room = if show_count {
        available as usize - right.width() - 1
    } else {
        available as usize
    };
    let name = util::truncate_with_ellipsis(&app.filename, room);
    if matches!(
        app.current_keybinding_mode(),
        KeybindingMode::Normal | KeybindingMode::Interactive | KeybindingMode::InteractiveTable
    ) {
        targets.add(
            Rect::new(
                area.x.saturating_add(prefix),
                area.y,
                util::terminal_width(&name) as u16,
                area.height,
            ),
            Target::Filename,
        );
    }
    let filename = Span::styled(
        name,
        Style::default()
            .fg(theme.bold_fg)
            .add_modifier(Modifier::BOLD),
    );
    frame.render_widget(Line::from(vec![brand, filename]), area);
    if show_count {
        frame.render_widget(Line::from(right).right_aligned(), area);
    }
}

/// A pane's frame: rounded, its border in the focus color, and the focused
/// pane's title drawn as a chip, so which pane has the keys shows in its
/// shape as well as its color.
fn pane_block(theme: &Theme, title: String, focused: bool) -> Block<'static> {
    let title = if focused {
        Span::styled(format!(" {title} "), theme.chip_style(theme.border_focused))
    } else {
        Span::styled(
            format!(" {title} "),
            Style::default().fg(theme.help_desc_fg),
        )
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(theme.border_style(focused))
        .title(title)
}

/// A pane's scrollbar on its right border: a thumb and no track or arrows.
/// `positions` is how many places the thumb can be, and `position` the one
/// it is at.
///
/// The state is made here, from what the frame is drawing. It was kept on
/// the app, written in thirty places to follow the scroll, and read in two.
///
/// ratatui 0.31 moves the thumb by the content's length less the viewport's,
/// where 0.30 moves it by the length given. When moving to it, the content
/// pane should give its rows as the length and the pane's height through
/// `viewport_content_length`, or its thumb will reach the end a screen early.
fn render_pane_scrollbar(
    frame: &mut Frame,
    theme: &Theme,
    area: Rect,
    positions: usize,
    position: usize,
) {
    let mut state = ScrollbarState::new(positions).position(position);
    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None)
        .thumb_symbol("┃")
        .style(Style::default().fg(theme.help_desc_fg));
    frame.render_stateful_widget(
        scrollbar,
        area.inner(ratatui::layout::Margin {
            vertical: 1,
            horizontal: 0,
        }),
        &mut state,
    );
}

/// The search bar: one row, the kind of search, the query, and how many
/// match, on the right. Its keys are in the footer.
fn render_search_bar(frame: &mut Frame, app: &App, area: Rect) {
    let is_doc_search = app.mode == AppMode::DocSearch;

    let (query, is_active, match_info) = if is_doc_search {
        let info = if !app.doc_search.matches.is_empty() {
            let current = app.doc_search.current_idx.unwrap_or(0) + 1;
            let total = app.doc_search.matches.len();
            format!("{current}/{total}")
        } else if !app.doc_search.query.is_empty() {
            "no matches".to_string()
        } else {
            String::new()
        };
        (&app.doc_search.query, app.doc_search.active, info)
    } else {
        // Outline search — show how many headings the filter currently matches
        let total = app.document.headings.len();
        let shown = app
            .outline_items
            .iter()
            .filter(|item| item.heading_index.is_some())
            .count();
        let info = if app.search_query.is_empty() {
            String::new()
        } else if shown == 0 {
            "no matches".to_string()
        } else {
            format!("{shown}/{total} headings")
        };
        (
            &app.search_query,
            app.outline_search == OutlineSearch::Typing,
            info,
        )
    };

    let theme = &app.theme;
    let label = if is_doc_search {
        " search "
    } else {
        " filter "
    };
    let label_color = if is_doc_search {
        theme.heading_4
    } else {
        theme.border_focused
    };
    let bar = theme.status_bar_style();
    let left = Line::from(vec![
        Span::styled(label, theme.chip_style(label_color)),
        Span::raw(" "),
        Span::styled(
            query.clone(),
            Style::default()
                .fg(theme.status_bar_fg)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    let right = Line::from(Span::styled(
        format!("{match_info} "),
        Style::default().fg(theme.help_desc_fg),
    ))
    .right_aligned();
    frame.render_widget(Paragraph::new(left).style(bar), area);
    frame.render_widget(Paragraph::new(right), area);

    if is_active && area.width > 2 {
        use unicode_width::UnicodeWidthStr;
        let cursor_offset = format!("{label} {query}").width() as u16;
        let cursor_x = area
            .x
            .saturating_add(cursor_offset)
            .min(area.right().saturating_sub(1));
        frame.set_cursor_position((cursor_x, area.y));
    }
}

/// The outline as a popup centered over the content, sized to its headings.
fn render_outline_popup(
    frame: &mut Frame,
    app: &mut App,
    content_area: Rect,
    targets: &mut Targets,
) {
    let rows = u16::try_from(app.outline_items.len()).unwrap_or(u16::MAX);
    let max = util::popup_area(content_area, 60, 80, 30, 5);
    let height = rows
        .saturating_add(2)
        .clamp(5, max.height.max(5))
        .min(content_area.height);
    let area = Rect {
        y: content_area.y + (content_area.height - height) / 2,
        height,
        ..max
    };
    targets.popup(area);
    targets.add(area, Target::Pane(Focus::Outline));
    frame.render_widget(Clear, area);
    render_outline(frame, app, area, targets);
}

fn render_outline(frame: &mut Frame, app: &mut App, area: Rect, targets: &mut Targets) {
    use crate::tui::app::DOCUMENT_OVERVIEW;
    use util::build_highlighted_line;

    let theme = &app.theme;
    let search_query = if app.outline_search.is_on() && !app.search_query.is_empty() {
        Some(app.search_query.as_str())
    } else {
        None
    };

    // Every outline item occupies one row. Keep the absolute offset for
    // mouse hit testing and give ratatui just the visible rows.
    let height = usize::from(area.height.saturating_sub(2));
    let width = usize::from(area.width.saturating_sub(3));
    let padding = 2.min(height.saturating_sub(1) / 2);
    let mut first = app.outline_state.offset();
    if let Some(i) = app.outline_state.selected() {
        first = first
            .min(i.saturating_sub(padding))
            .max((i + padding + 1).saturating_sub(height));
    }
    first = first.min(app.outline_items.len().saturating_sub(height));
    *app.outline_state.offset_mut() = first;
    let mut window = ratatui::widgets::ListState::default().with_selected(
        app.outline_state
            .selected()
            .and_then(|i| i.checked_sub(first)),
    );
    let indent_width = |level: usize| (2 * level.saturating_sub(1)).min(width.saturating_sub(14));
    let items: Vec<ListItem> = app
        .outline_items
        .iter()
        .skip(first)
        .take(height)
        .map(|item| {
            let indent = " ".repeat(indent_width(item.level));

            // Show expand/collapse indicator if heading has children
            let expand_indicator = if item.has_children {
                if item.expanded { "▼ " } else { "▶ " }
            } else {
                "  "
            };

            // Show bookmark indicator if this item's text matches the bookmark
            let bookmark_indicator = if app.is_bookmarked(item) { "⚑ " } else { "" };

            // Color headings by level using theme
            let color = theme.heading_color(item.level);
            let base_style = Style::default().fg(color);

            // Build prefix (indent + indicators + optional #'s)
            let prefix_text = if item.text == DOCUMENT_OVERVIEW {
                format!("{}{}{}📄 ", indent, expand_indicator, bookmark_indicator)
            } else if app.show_heading_markers && width >= indent.len() + item.level + 16 {
                let hashes = "#".repeat(item.level);
                format!(
                    "{}{}{}{} ",
                    indent, expand_indicator, bookmark_indicator, hashes
                )
            } else {
                format!("{}{}{}", indent, expand_indicator, bookmark_indicator)
            };

            // Build line with search highlighting using shared utility
            let text = util::truncate_with_ellipsis(
                &item.text,
                width.saturating_sub(util::terminal_width(&prefix_text)),
            );
            let line = build_highlighted_line(
                vec![Span::styled(prefix_text, base_style)],
                &text,
                search_query,
                base_style,
                theme.search_match_style(),
            );

            ListItem::new(line)
        })
        .collect();

    let list = List::new(items)
        .block(pane_block(
            theme,
            "Outline".to_string(),
            app.focus == Focus::Outline
                && app.selected_interactive_element_id().is_none()
                && !app.tools.inspector.inline,
        ))
        .style(theme.content_style())
        .highlight_style(theme.selection_style())
        .highlight_symbol("▌")
        .highlight_spacing(HighlightSpacing::Always)
        .scroll_padding(2);

    let overflows = app.outline_items.len() > usize::from(area.height.saturating_sub(2));
    let theme = theme.clone();
    frame.render_stateful_widget(list, area, &mut window);
    // The outline scrolls by its selection, which is where its thumb is.
    if overflows {
        render_pane_scrollbar(
            frame,
            &theme,
            area,
            app.outline_items.len(),
            app.outline_state.selected().unwrap_or(0),
        );
    }

    // Each visible row, and on it the arrow that folds the heading. The
    // list has scrolled itself to keep the selection in view.
    let rows = area.inner(ratatui::layout::Margin::new(1, 1));
    let first = app.outline_state.offset();
    for (row, (index, item)) in app
        .outline_items
        .iter()
        .enumerate()
        .skip(first)
        .take(usize::from(rows.height))
        .enumerate()
    {
        let line = Rect {
            y: rows.y + row as u16,
            height: 1,
            ..rows
        };
        targets.add(line, Target::Heading(index));
        if item.has_children && item.heading_index.is_some() {
            // Past the selection bar and the indent.
            let indent = 1 + indent_width(item.level) as u16;
            let arrow = Rect {
                x: line.x.saturating_add(indent),
                width: 2,
                ..line
            };
            targets.add(arrow.intersection(line), Target::Fold(index));
        }
    }
    if overflows {
        targets.add(scrollbar_column(area), Target::Scrollbar(Focus::Outline));
    }
}

/// The column of a pane's right border its scrollbar is drawn on.
fn scrollbar_column(pane: Rect) -> Rect {
    Rect {
        x: pane.right().saturating_sub(1),
        width: 1,
        ..pane.inner(ratatui::layout::Margin::new(0, 1))
    }
}

fn render_content(frame: &mut Frame, app: &mut App, area: Rect, targets: &mut Targets) {
    // Clone theme early to avoid borrow conflicts
    let theme = app.theme.clone();

    let heading = app
        .selected_heading_text()
        .map_or_else(|| "Content".to_string(), str::to_string);
    let title = if app.show_raw_source {
        format!("{heading} · source")
    } else {
        heading
    };

    // A column of space each side of the text, which used to run into the
    // border. Images and diagrams are placed in the same area.
    // With the outline hidden, by the user or for want of width, the keys
    // act on what is left, and this pane looks it.
    let focused = app.focus == Focus::Content
        || app.tools.inspector.inline
        || app.selected_interactive_element_id().is_some()
        || targets.area(Target::Pane(Focus::Outline)).is_none();
    let block =
        pane_block(&theme, title, focused).padding(ratatui::widgets::Padding::horizontal(1));
    let text_area = block.inner(area);

    // The section, wrapped to the pane: built only when something it depends
    // on changed, so a frame that only scrolls slices rows out of it.
    let view = content_view(app, &theme, text_area.width);
    // The selection is tied to the document and layout it was made in.
    app.validate_text_selection();
    app.content_height = view.rows.len();
    app.apply_scroll_restore();
    // A reflow can put the focused cell or link outside the new viewport.
    // Leave ordinary wheel scrolling alone when the pane has not resized.
    if app.selected_interactive_element_id().is_some()
        && app
            .targets
            .area(Target::Text)
            .is_some_and(|old| old.width != text_area.width || old.height != text_area.height)
    {
        app.scroll_to_interactive_element(text_area.height);
    }
    app.apply_element_scroll();
    app.apply_popup_scroll();

    // Keep the expanded widget within its own table, even after resizing
    // or jumping to a different table with Page Up / Page Down.
    if let Some((top, bottom)) = app.inline_table_rows() {
        let height = text_area.height as usize;
        app.content_scroll = app
            .content_scroll
            .clamp(bottom.saturating_sub(height).min(top), top);
    }

    // Clamp scroll so we stop when last line reaches viewport bottom
    let max_scroll = app.max_content_scroll();
    if app.content_scroll > max_scroll {
        app.content_scroll = max_scroll;
    }

    // Only the visible rows are drawn. They are already wrapped to the pane,
    // so the paragraph does no wrapping of its own.
    let visible = usize::from(area.height.saturating_sub(2));
    let start = app.content_scroll.min(view.rows.len());
    let end = (start + visible).min(view.rows.len());
    let paragraph = Paragraph::new(view.rows[start..end].to_vec())
        .block(block)
        .style(theme.content_style());
    frame.render_widget(paragraph, area);

    // Mark the visible edge of a widget in the existing padding. Pointer
    // movement never changes line wrapping or invalidates the layout.
    if text_area.width > 0 && text_area.x > area.x {
        let hover = app.hovered_element().map(|e| e.id);
        let focus = app.selected_interactive_element_id();
        for (id, mark, color) in [
            (hover, "▏", theme.border_focused),
            (focus, "┃", theme.heading_2),
        ] {
            let Some(id) = id else { continue };
            let Some((first, last)) = view
                .rows_of(id)
                .or_else(|| view.span_of(id).map(|(row, _)| (row, row + 1)))
            else {
                continue;
            };
            let row = first.max(start);
            if row < last.min(end) {
                frame.buffer_mut()[(text_area.x - 1, text_area.y + (row - start) as u16)]
                    .set_symbol(mark)
                    .set_fg(color);
            }
        }
    }

    if let Some((row, col)) = app.hover_cell
        && let Some(element) = app.hovered_element()
        && let Some(bands) = view.table_crosshair(element.id, row, col)
    {
        for (rows, cols) in bands {
            let x = cols.start.min(text_area.width as usize);
            let y = rows.start.max(start);
            let width = cols.end.min(text_area.width as usize).saturating_sub(x);
            let height = rows.end.min(end).saturating_sub(y);
            if width > 0 && height > 0 {
                let area = Rect::new(
                    text_area.x + x as u16,
                    text_area.y + (y - start) as u16,
                    width as u16,
                    height as u16,
                );
                frame.buffer_mut().set_style(
                    area,
                    Style::default()
                        .bg(theme.inline_code_bg)
                        .fg(theme.heading_2),
                );
            }
        }
    }
    // The section chosen in the outline popup, or just jumped to
    if let Some(rows) = app.section_highlight_rows() {
        for row in rows.start.max(start)..rows.end.min(end) {
            let line = Rect {
                y: text_area.y + (row - start) as u16,
                height: 1,
                ..text_area
            };
            frame
                .buffer_mut()
                .set_style(line, theme.section_highlight_style());
        }
    }

    // The selection is painted over the finished rows, so it works the same
    // for prose, code and tables. Code's background fill is outside its text.
    if let Some(selection) = app.text_selection {
        for (row, columns) in
            view.selection_segments(&selection, start..end, usize::from(text_area.width))
        {
            let line = Rect {
                x: text_area.x.saturating_add(columns.start as u16),
                y: text_area.y + (row - start) as u16,
                width: columns.len() as u16,
                height: 1,
            };
            frame
                .buffer_mut()
                .set_style(line, theme.text_selection_style());
        }
    }

    // Render inline images (first image in content)
    render_inline_images(frame, app, text_area);

    // Render mermaid diagrams as image overlays
    #[cfg(all(feature = "mermaid", unix))]
    render_mermaid_images(frame, app, text_area);

    if max_scroll > 0 {
        render_pane_scrollbar(frame, &theme, area, max_scroll, app.content_scroll);
        if app.mode == AppMode::DocSearch && !app.doc_search.query.is_empty() {
            frame.render_widget(
                widgets::SearchMarks {
                    view: &view,
                    search: &app.doc_search,
                    theme: &theme,
                },
                scrollbar_column(area),
            );
        }
    }

    targets.add(text_area, Target::Text);
    if matches!(app.mode, AppMode::Normal | AppMode::Focused)
        && app.outline_search != OutlineSearch::Typing
        && text_area.width >= 12
    {
        let first = view.tables.partition_point(|entry| entry.0 < start);
        for &(row, id, _) in view.tables[first..]
            .iter()
            .take_while(|entry| entry.0 < end)
        {
            let indent = if id.sub_idx.is_some() { 2 } else { 0 };
            targets.add(
                Rect::new(
                    text_area.x + 1 + indent,
                    text_area.y + (row - start) as u16,
                    8,
                    1,
                ),
                Target::TableFilter(id),
            );
        }
    }
    if max_scroll > 0 {
        targets.add(scrollbar_column(area), Target::Scrollbar(Focus::Content));
    }
}

/// Hash of anything with a `Hash` impl, for a cache key.
fn key_of(parts: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

/// The current section as the content pane shows it, wrapped to `width`.
///
/// Three stages, each cached on everything it reads, so a frame only redoes
/// the stages whose inputs changed: the displayed text (frontmatter and
/// LaTeX filtering, a set of regexes over the whole section), the rendered
/// lines (parsing, highlighting, tables), and the wrapped rows with any
/// search highlighting. Re-running all three every frame took about a
/// second on a 50k-line document, so every keypress and scroll step did.
fn content_view(app: &mut App, theme: &Theme, width: u16) -> std::sync::Arc<ContentView> {
    use crate::tui::app::AppMode;
    use std::sync::Arc;

    let (displayed_key, displayed) = app.displayed_section();

    let selected_element_id = app.selected_interactive_element_id();
    // The content's identity, for a selection to be anchored to. The
    // selected element's marker only paints a glyph and must not be part of
    // it: entering or leaving interactive mode would otherwise drop a
    // selection made in the same text.
    let content_key = key_of((
        displayed_key,
        width,
        app.code_fences,
        app.interactive_state.render_state_key(),
        app.pictures.key(),
    ));
    let render_key = key_of((content_key, theme, selected_element_id));
    let rendered = match &app.content_cache.rendered {
        Some((key, rendered)) if *key == render_key => Arc::clone(rendered),
        _ => {
            let rendered = Arc::new(if app.show_raw_source {
                Rendered {
                    lines: render_raw_markdown(&displayed, theme).lines,
                    ..Rendered::default()
                }
            } else {
                render_markdown_with_blocks(
                    &displayed,
                    &app.highlighter,
                    theme,
                    selected_element_id,
                    Some(&app.interactive_state),
                    Some(width),
                    &app.pictures,
                    app.code_fences,
                )
            });
            app.content_cache.rendered = Some((render_key, Arc::clone(&rendered)));
            rendered
        }
    };

    // Search highlighting only for document/content search mode; outline
    // search (s) only filters headings.
    let searching = app.mode == AppMode::DocSearch && !app.doc_search.query.is_empty();
    if searching {
        app.refresh_doc_search_matches(&rendered.lines, render_key);
    }
    let view_key = key_of((
        render_key,
        searching.then_some((&app.doc_search.query, app.doc_search.current_idx)),
    ));
    if let Some((key, view)) = &app.content_cache.view
        && *key == view_key
    {
        let view = Arc::clone(view);
        app.content_view = Arc::clone(&view);
        return view;
    }

    let mut rendered = rendered.as_ref().clone();
    if searching {
        rendered.lines = apply_search_highlighting(
            Text::from(rendered.lines),
            &app.doc_search.query,
            app.doc_search.current_idx,
            app.doc_search.matches.len(),
            theme,
        )
        .lines;
    }
    let mut view = ContentView::laid_out(rendered, width);
    view.content_key = content_key;
    let view = Arc::new(view);
    app.content_cache.view = Some((view_key, Arc::clone(&view)));
    app.content_view = Arc::clone(&view);
    view
}

fn render_inline_images(frame: &mut Frame, app: &mut App, area: Rect) {
    use crate::tui::interactive::ElementType;
    use ratatui_image::{FilterType, Resize, StatefulImage};

    // Don't render inline when viewing modal
    if app.image_modal.path.is_some() {
        return;
    }

    let theme = app.theme.clone();

    // `area` is the pane's text area, inside its border and padding.
    let inner = area;

    // Maximum image width: 80% of content area
    let max_image_width = ((inner.width as usize * 80) / 100).max(20) as u16;
    // Use the full placeholder height reserved for images
    let max_image_height = crate::tui::interactive::IMAGE_PLACEHOLDER_LINES as u16;

    // Get currently selected image if in interactive mode
    let selected_image_id = app.selected_interactive_element_id().filter(|id| {
        app.interactive_state.elements.iter().any(|element| {
            element.id == *id && matches!(element.element_type, ElementType::Image { .. })
        })
    });

    // Clone the small amount of layout metadata needed below. Rendering marks
    // animations visible and mutates protocol state, which intentionally must
    // not hold a borrow into the interactive element index.
    let images: Vec<_> = app
        .interactive_state
        .elements
        .iter()
        .filter_map(|element| match &element.element_type {
            // The rows the renderer left for it. An image in a paragraph or
            // a list item is drawn from the row above them, which is where
            // its frame goes when it is selected: the last row of its text.
            // It was placed from the first row of its text, so under a
            // paragraph that wrapped it covered every row but the first.
            ElementType::Image { src, .. } => {
                let (start, end) = app.content_view.rows_of(element.id)?;
                let start = if element.id.sub_idx.is_some() {
                    start.saturating_sub(1)
                } else {
                    start
                };
                Some((element.id, (start, end), src.clone()))
            }
            _ => None,
        })
        .collect();

    // Render all images that are visible in the current scroll viewport.
    // Only render images that have placeholder space reserved (line_range > 1 line).
    // Nested images in details/lists have 1-line ranges with no placeholder space.
    for (element_id, (line_start, line_end), src) in images {
        // Skip images without placeholder space (nested in details/lists)
        if line_end.saturating_sub(line_start) < 3 {
            continue;
        }

        // Check if this image is visible in current scroll window
        let scroll = app.content_scroll;
        let viewport_height = app.content_viewport_height as usize;
        let viewport_end = scroll + viewport_height;

        // Skip if image is outside visible area
        if line_end < scroll || line_start >= viewport_end {
            continue;
        }

        // An image whose top has scrolled off is not drawn. Pinning it to the
        // top of the pane at full height put it over the text below it.
        if line_start < scroll {
            continue;
        }
        let image_y = inner.y + (line_start - scroll) as u16;

        // Only render if there's space on screen
        if image_y >= inner.bottom() {
            continue;
        }

        let available_height = inner.bottom().saturating_sub(image_y);
        if available_height < 3 {
            continue; // Not enough space for image
        }

        // No taller than the rows reserved for it, or it covers what follows.
        let reserved = u16::try_from(line_end - line_start).unwrap_or(u16::MAX);
        let image_height = available_height.min(max_image_height).min(reserved);

        // Resolve image path and use cached protocol
        if let Ok(image_path) = app.resolve_image_path(&src) {
            // Check if this image is selected
            let is_selected = selected_image_id == Some(element_id);

            // Reserve border padding unconditionally so changing selection
            // never changes the StatefulImage resize target.
            let image_area = Rect {
                x: inner.x,
                y: image_y,
                width: max_image_width.min(inner.width),
                height: image_height,
            };
            let render_area = image_area.inner(ratatui::layout::Margin {
                vertical: 1,
                horizontal: 1,
            });

            if !app.image_protocol_cache.contains_key(&image_path) {
                // Still being read from disk on the image worker.
                if app.image_decoding.contains_key(&image_path) {
                    let loading = Paragraph::new("Loading image…")
                        .alignment(ratatui::layout::Alignment::Center)
                        .style(Style::default().fg(theme.blockquote_fg));
                    frame.render_widget(loading, render_area);
                }
                continue;
            }

            // If selected, render a selection border around the image
            if is_selected {
                let border_style = theme.marker_style();

                let border = Block::default()
                    .borders(Borders::ALL)
                    .border_style(border_style)
                    .title(" ▶ Selected ")
                    .title_alignment(ratatui::layout::Alignment::Left);

                // Render border first
                frame.render_widget(border, image_area);
            }

            let Some(protocol_state) = app.image_protocol_cache.get_mut(&image_path) else {
                continue;
            };
            if !protocol_state.has_completed_frame() {
                let loading = Paragraph::new("Rendering image…")
                    .alignment(ratatui::layout::Alignment::Center)
                    .style(Style::default().fg(theme.blockquote_fg));
                frame.render_widget(loading, render_area);
            }

            let resize = Resize::Scale(Some(FilterType::Triangle));
            let img_widget = StatefulImage::new().resize(resize);
            frame.render_stateful_widget(img_widget, render_area, protocol_state);
        }
    }
}

#[cfg(all(feature = "mermaid", unix))]
fn render_mermaid_images(frame: &mut Frame, app: &mut App, area: Rect) {
    use crate::tui::app::App as MermaidApp;
    use crate::tui::interactive::ElementType;
    use ratatui_image::sliced::{SignedPosition, SlicedImage};

    if app.image_modal.path.is_some() || !app.pictures.diagrams {
        return;
    }

    let theme = app.theme.clone();
    // `area` is the pane's text area, inside its border and padding.
    let inner = area;

    // Use full content width for mermaid diagrams (block-level elements)
    let image_width = inner.width.max(20);

    let selected_code_id = app.selected_interactive_element_id().filter(|id| {
        app.interactive_state.elements.iter().any(|element| {
            element.id == *id
                && matches!(
                    &element.element_type,
                    ElementType::CodeBlock { language, .. }
                        if language.as_deref() == Some("mermaid")
                )
        })
    });

    // Collect mermaid elements info before mutable borrow
    let mermaid_elements: Vec<_> = app
        .interactive_state
        .elements
        .iter()
        .filter_map(|elem| {
            // Those given rows to be drawn in. One nested in another block,
            // or that could not be drawn, is shown as its source, which is
            // not to be drawn over.
            if let ElementType::CodeBlock {
                language, content, ..
            } = &elem.element_type
                && elem.id.sub_idx.is_none()
                && app
                    .pictures
                    .diagram_rows(language.as_deref(), content)
                    .is_some()
            {
                return app
                    .element_rows(elem)
                    .map(|rows| (elem.id, rows, content.clone()));
            }
            None
        })
        .collect();

    let scroll = app.content_scroll;
    let viewport_end = scroll + usize::from(app.content_viewport_height);

    for (elem_id, (line_start, line_end), source) in &mermaid_elements {
        let (line_start, line_end) = (*line_start, *line_end);

        if line_end.saturating_sub(line_start) < 3
            || line_end <= scroll
            || line_start >= viewport_end
        {
            continue;
        }

        // Trigger rendering (caches on first call)
        let rendered = app.render_mermaid_if_needed(source, image_width);
        let hash = MermaidApp::mermaid_source_hash(source);

        // Rows from the pane's top to the diagram's, negative once its top
        // has scrolled off: the part still on screen is drawn, and the
        // image moves with the text without being encoded again.
        let offset = line_start as isize - scroll as isize;
        let top = i16::try_from(offset).unwrap_or(i16::MIN);

        if rendered && let Some(protocol) = app.mermaid_protocol_cache.get(&hash) {
            let size = protocol.size();
            let width = size.width.min(inner.width);
            let left = (inner.width - width) / 2;
            frame.render_widget(
                SlicedImage::new(protocol, SignedPosition::from((left as i16, top))),
                inner,
            );

            if selected_code_id == Some(*elem_id) {
                // A frame around the part of the diagram on screen
                let first = offset.max(0) as u16;
                let last = (offset + size.height as isize).min(inner.height as isize) as u16;
                let border_area = Rect {
                    x: inner.x + left,
                    y: inner.y + first,
                    width,
                    height: last.saturating_sub(first),
                };
                frame.render_widget(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(theme.marker_style())
                        .title(" ▶ Mermaid ")
                        .title_alignment(ratatui::layout::Alignment::Left),
                    border_area,
                );
            }
            continue;
        }

        // A status line where the diagram goes, while its top is on screen
        if offset < 0 {
            continue;
        }
        let line_area = Rect {
            x: inner.x,
            y: inner.y + offset as u16,
            width: inner.width,
            height: 1,
        };
        if app.mermaid_pending.contains(&hash) {
            let pending_line = Line::from(Span::styled(
                "⧗ rendering mermaid diagram…",
                Style::default().fg(theme.help_desc_fg),
            ));
            frame.render_widget(Paragraph::new(pending_line), line_area);
        }
    }
}

fn render_image_modal(frame: &mut Frame, app: &mut App, area: Rect) {
    use ratatui_image::{FilterType, Resize, StatefulImage};

    if app.image_modal.state.is_none() {
        let label = if app.image_modal.animation_paused {
            "Loading image…  ⏸  ·  Esc to close"
        } else {
            "Loading image…  ·  Esc to close"
        };
        frame.render_widget(Block::default().style(app.theme.content_style()), area);
        let line = Rect::new(
            area.x,
            area.y + area.height / 2,
            area.width,
            area.height.min(1),
        );
        frame.render_widget(Paragraph::new(label).centered(), line);
        return;
    }

    // Clone theme colors we need before any mutable borrows
    let theme_background = app.theme.background;
    let theme_foreground = app.theme.foreground;
    let theme_heading_1 = app.theme.heading_1;

    let frame_count = app.image_modal_frame_count();
    let is_multi_frame = frame_count > 1;
    let indexing = app.image_modal.is_loading();

    // Calculate modal area - centered on screen with padding
    // (u32 math: u16 multiplication can overflow on very wide terminals)
    let modal_width = (u32::from(area.width) * 80 / 100) as u16;
    let modal_height = (u32::from(area.height) * 80 / 100) as u16;
    let modal_x = area.x + (area.width.saturating_sub(modal_width)) / 2;
    let modal_y = area.y + (area.height.saturating_sub(modal_height)) / 2;

    let modal_area = Rect {
        x: modal_x,
        y: modal_y,
        width: modal_width,
        height: modal_height,
    };

    // Get inner area (inside modal border)
    let inner_area = Rect {
        x: modal_area.x + 1,
        y: modal_area.y + 1,
        width: modal_area.width.saturating_sub(2),
        height: modal_area.height.saturating_sub(2),
    };

    // Get the active protocol for sizing
    if let Some(protocol_state) = &mut app.image_modal.state {
        // Calculate image area
        let resize = Resize::Scale(Some(FilterType::Triangle));

        let image_size = protocol_state.size_for(resize.clone(), inner_area.as_size());
        let image_area = Rect {
            x: inner_area.x + (inner_area.width.saturating_sub(image_size.width)) / 2,
            y: inner_area.y + (inner_area.height.saturating_sub(image_size.height)) / 2,
            width: image_size.width,
            height: image_size.height,
        };

        // Clear and render the modal normally. ratatui-image marks protocol
        // cells with the appropriate diff options and must be the final widget
        // rendered into its area.
        let bg_style = Style::default()
            .bg(theme_background)
            .fg(theme_foreground)
            .add_modifier(Modifier::DIM);
        frame.render_widget(Clear, area);
        frame.render_widget(Block::default().style(bg_style), area);

        // Build title with frame info and controls for GIFs
        let title = if is_multi_frame {
            let state = if app.image_modal.animation_paused {
                "⏸"
            } else {
                "▶"
            };
            let total = if indexing {
                "…".to_string()
            } else {
                frame_count.to_string()
            };
            format!(
                " GIF {}/{} {} | ←/→:step Space:play/pause q:close ",
                app.image_modal.frame_index + 1,
                total,
                state
            )
        } else {
            " Image | q/Esc: Close ".to_string()
        };

        let modal_border = ratatui::widgets::Block::default()
            .borders(Borders::ALL)
            .border_style(
                Style::default()
                    .fg(theme_heading_1)
                    .add_modifier(Modifier::BOLD),
            )
            .title(title)
            .title_alignment(ratatui::layout::Alignment::Center)
            .style(Style::default().bg(theme_background).fg(theme_foreground));

        frame.render_widget(modal_border, modal_area);

        if !protocol_state.has_completed_frame() {
            frame.render_widget(Paragraph::new("Preparing image…").centered(), inner_area);
        }
        frame.render_stateful_widget(
            StatefulImage::new().resize(resize),
            image_area,
            protocol_state,
        );
    }
}

/// The persistent mode chip shown at the left edge of the status bar.
/// Visible even while a status message occupies the rest of the bar, so the
/// user never loses track of which mode they're in.
fn mode_chip(app: &App) -> (&'static str, Color) {
    use crate::keybindings::KeybindingMode as M;
    let theme = &app.theme;
    match app.current_keybinding_mode() {
        M::Interactive => {
            use crate::tui::interactive::ElementType::*;
            let label = match app
                .interactive_state
                .current_element()
                .map(|e| &e.element_type)
            {
                Some(Link { .. }) => " LINK ",
                Some(CodeBlock { .. }) => " CODE ",
                Some(Details { .. }) => " DETAILS ",
                Some(Image { .. }) => " IMAGE ",
                Some(Checkbox { .. }) => " TASK ",
                Some(Table { .. }) => " TABLE ",
                None => " READ ",
            };
            (label, theme.heading_2)
        }
        M::InteractiveTable => (" CELL ", theme.heading_2),
        M::TextSelection => (" SELECT ", theme.selection_bg),
        M::LinkFollow | M::LinkSearch => (" LINKS ", theme.heading_3),
        M::DocSearch => (" SEARCH ", theme.heading_4),
        M::CellEdit => (" EDIT ", theme.heading_5),
        M::CommandPalette if app.table_open() => (" FILTER ", theme.heading_2),
        M::CommandPalette => (" COMMAND ", theme.heading_1),
        M::FilePicker | M::FileSearch => (" FILES ", theme.heading_3),
        M::Help => (" HELP ", theme.heading_1),
        M::ThemePicker => (" THEME ", theme.heading_1),
        M::ConfirmDialog => (" CONFIRM ", theme.heading_4),
        M::ImageViewer => (" IMAGE ", theme.heading_2),
        // Outline search is a panel over Normal mode rather than a mode of
        // its own.
        M::Search => (" FILTER ", theme.heading_4),
        M::Normal if app.outline_search.is_on() => (" FILTER ", theme.heading_4),
        M::Normal => (" READ ", theme.border_focused),
    }
}

/// The headings above and including the selected one, as `A › B › C`.
fn breadcrumb(app: &App) -> Option<Vec<usize>> {
    let index = app.reading_heading()?;
    let headings = &app.document.headings;
    let mut level = headings.get(index)?.level;
    let mut path = vec![index];
    for (i, heading) in headings[..index].iter().enumerate().rev() {
        if heading.level < level {
            path.push(i);
            level = heading.level;
        }
        if level == 1 {
            break;
        }
    }
    path.reverse();
    Some(path)
}

/// Where the selection or the view is, for the right end of the status bar.
fn position(app: &App) -> String {
    use crate::tui::app::AppMode;
    match app.mode {
        AppMode::Focused => {
            let total = app.interactive_state.elements.len();
            let current = app.interactive_state.current_index.map_or(0, |i| i + 1);
            format!("{current}/{total}")
        }
        AppMode::TextSelection => app
            .selection_summary()
            .unwrap_or_else(|| "selecting".to_string()),
        AppMode::LinkFollow => {
            let total = app.links_in_view.len();
            let current = app.link_picker.selected.map_or(0, |i| i + 1);
            format!("link {current}/{total}")
        }
        _ => match app.focus {
            Focus::Outline => {
                let total = app.outline_items.len();
                let current = app.outline_state.selected().map_or(0, |i| i + 1);
                format!("{current}/{total}")
            }
            Focus::Content => {
                let bottom = (app.content_scroll + app.content_viewport_height as usize)
                    .min(app.content_height);
                let percent = (bottom * 100)
                    .checked_div(app.content_height)
                    .unwrap_or(100)
                    .min(100);
                format!("ln {} · {percent}%", app.content_scroll + 1)
            }
        },
    }
}

/// The status bar: the mode chip, then what is selected and any state worth
/// keeping in view (unsaved edits, the todo filter, a bookmark), and the
/// position pinned to the right. A status message takes the middle while it
/// lasts.
fn render_status_bar(frame: &mut Frame, app: &App, area: Rect, targets: &mut Targets) {
    use crate::tui::app::AppMode;

    let theme = &app.theme;
    let bar = theme.status_bar_style();
    let muted = Style::default()
        .fg(theme.help_desc_fg)
        .bg(theme.status_bar_bg);
    let chip = |label: String, color: Color| Span::styled(label, theme.chip_style(color));

    let (mode, mode_color) = mode_chip(app);
    let mut crumbs = None;
    let mut left: Vec<Span> = vec![chip(mode.to_string(), mode_color), Span::raw(" ")];
    if app.filter_by_todos {
        left.push(chip(" TODO ".to_string(), theme.heading_4));
        left.push(Span::raw(" "));
    }
    if let Some(count) = app.count_prefix {
        left.push(chip(format!(" {count} "), theme.selection_bg));
        left.push(Span::raw(" "));
    }

    if let Some(ref msg) = app.status_message {
        left.push(Span::styled(
            msg.clone(),
            Style::default()
                .fg(theme.status_bar_fg)
                .add_modifier(Modifier::BOLD),
        ));
    } else if app.mode == AppMode::CellEdit {
        let label = if app.cell_edit_row == 0 {
            "Header".to_owned()
        } else {
            format!("Row {}", app.cell_edit_row)
        };
        let label = format!("{label} · Column {}", app.cell_edit_col + 1);
        let room = (area.width as usize).saturating_sub(label.len() + 20);
        left.push(Span::styled(label, bar));
        if !app.editing_explorer() && room > 0 {
            left.push(Span::styled("  ·  ", muted));
            left.push(Span::styled(
                util::tail_with_ellipsis(&app.cell_edit_value, room),
                bar,
            ));
        }
    } else if let Some(element) = app.hovered_element() {
        // What the pointer is over: where a link goes, before it is clicked.
        left.push(Span::styled(app.interactive_state.describe(element), bar));
    } else {
        let context = match app.mode {
            AppMode::Focused => app.interactive_state.get_status_hint(),
            AppMode::TextSelection => app
                .selection_summary()
                .map(|summary| format!("{summary} · y copy · Esc clear"))
                .unwrap_or_else(|| "Select text".to_string()),
            AppMode::LinkFollow => app
                .link_picker
                .selected
                .and_then(|i| app.links_in_view.get(i))
                .map(|link| {
                    use crate::parser::LinkTarget;
                    let target = match &link.target {
                        LinkTarget::Anchor(a) => format!("#{a}"),
                        LinkTarget::RelativeFile { path, anchor } => match anchor {
                            Some(a) => format!("{}#{a}", path.display()),
                            None => path.display().to_string(),
                        },
                        LinkTarget::WikiLink { target, .. } => format!("[[{target}]]"),
                        LinkTarget::External(url) => util::truncate_with_ellipsis(url, 48),
                    };
                    format!("{} → {target}", link.text)
                })
                .unwrap_or_else(|| "No links in this section".to_string()),
            _ => {
                crumbs = breadcrumb(app);
                crumbs
                    .as_ref()
                    .map(|path| {
                        path.iter()
                            .map(|&i| app.document.headings[i].text.as_str())
                            .collect::<Vec<_>>()
                            .join(" › ")
                    })
                    .unwrap_or_else(|| app.filename.clone())
            }
        };
        left.push(Span::styled(context, bar));
    }

    let mut right: Vec<Span> = Vec::new();
    if app.has_unsaved_changes() {
        let count = app.pending_edits.len();
        right.push(Span::styled(
            format!("● {count} unsaved  "),
            Style::default()
                .fg(theme.search_current_bg)
                .bg(theme.status_bar_bg)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if app.show_raw_source {
        right.push(Span::styled("raw  ", muted));
    }
    if app.latex_filter_active() {
        right.push(Span::styled("latex hidden  ", muted));
    }
    if app.bookmark_position.is_some() {
        right.push(Span::styled("⚑  ", muted));
    }
    if !app.file_history.is_empty() {
        right.push(Span::styled(
            format!("← {}  ", app.file_history.len()),
            muted,
        ));
    }
    if app.mode != AppMode::TextSelection
        && let Some(summary) = app.selection_summary()
    {
        right.push(Span::styled(format!("{summary}  "), muted));
    }
    right.push(Span::styled(format!("{} ", position(app)), bar));

    let right = Line::from(right);
    let right_width = (right.width() as u16).min(area.width / 2);
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(right_width)]).areas(area);
    if app.mode == AppMode::Normal
        && app.status_message.is_none()
        && app.hovered_element().is_none()
        && let Some((context, prefix)) = left.split_last_mut()
    {
        let room =
            usize::from(left_area.width).saturating_sub(prefix.iter().map(Span::width).sum());
        if context.width() > room {
            context.content = util::tail_with_ellipsis(&context.content, room).into();
        }
    }
    if app.mode == AppMode::Normal
        && let Some(path) = crumbs
        && let Some(context) = left.last()
    {
        let mut end = left_area.x
            + left
                .iter()
                .map(Span::width)
                .sum::<usize>()
                .min(left_area.width as usize) as u16;
        let start = end.saturating_sub(context.width() as u16);
        for i in path.into_iter().rev() {
            let x = end
                .saturating_sub(
                    util::terminal_width(&app.document.headings[i].text).min(u16::MAX as usize)
                        as u16,
                )
                .max(start);
            targets.add(
                Rect::new(x, area.y, end.saturating_sub(x), 1),
                Target::Crumb(i),
            );
            if x <= start + 3 {
                break;
            }
            end = x - 3;
        }
    }
    frame.render_widget(Paragraph::new(Line::from(left)).style(bar), left_area);
    frame.render_widget(Paragraph::new(right.right_aligned()).style(bar), right_area);
}

/// A footer hint: keys bound to actions, or a note with no key.
enum Hint {
    Keys(KeybindingMode, &'static [Action], &'static str),
    Note(&'static str),
}

/// The hints for the mode the keys are read in, most useful first.
fn footer_hints(app: &App) -> Vec<Hint> {
    use crate::tui::app::OutlineSearch;
    use crate::tui::interactive::ElementType;
    use Action::*;
    use Hint::{Keys, Note};
    use KeybindingMode as M;

    match app.current_keybinding_mode() {
        M::Normal if app.outline_search == OutlineSearch::Applied => vec![
            Keys(M::Normal, &[Next, Previous], "move"),
            Keys(M::Normal, &[NextMatch, PrevMatch], "next match"),
            Keys(M::Normal, &[EnterSearchMode], "new filter"),
            Keys(M::Normal, &[ExitMode], "clear"),
        ],
        M::Normal => match app.focus {
            Focus::Outline if app.is_outline_popup_open() => vec![
                Keys(M::Normal, &[Next, Previous], "move"),
                Keys(M::Normal, &[ToggleExpand], "jump"),
                Keys(M::Normal, &[Collapse, Expand], "fold"),
                Keys(M::Normal, &[EnterSearchMode], "filter"),
                Keys(M::Normal, &[ToggleFocus, ExitMode], "close"),
            ],
            Focus::Outline => vec![
                Keys(M::Normal, &[Next, Previous], "move"),
                Keys(M::Normal, &[ToggleExpand], "fold"),
                Keys(M::Normal, &[EnterDocSearch], "search"),
                Keys(M::Normal, &[EnterSearchMode], "filter"),
                Keys(M::Normal, &[ToggleFocus], "content"),
                Keys(M::Normal, &[FocusNextWidget], "focus"),
                Keys(M::Normal, &[EnterLinkFollowMode], "links"),
                Keys(M::Normal, &[OpenFilePicker], "files"),
                Keys(M::Normal, &[ToggleThemePicker], "theme"),
                Keys(M::Normal, &[OpenCommandPalette], "commands"),
            ],
            Focus::Content => vec![
                Keys(M::Normal, &[Next, Previous], "scroll"),
                Keys(M::Normal, &[EnterDocSearch], "search"),
                Keys(M::Normal, &[FocusNextWidget], "focus"),
                Keys(M::Normal, &[EnterLinkFollowMode], "links"),
                Keys(M::Normal, &[CopyContent], "copy"),
                Keys(M::Normal, &[ToggleFocus], "outline"),
                Keys(M::Normal, &[OpenCommandPalette], "commands"),
            ],
        },
        M::Search => vec![
            Note("type to filter headings"),
            Keys(M::Search, &[ConfirmAction], "keep"),
            Keys(M::Search, &[ToggleSearchMode], "search text"),
            Keys(M::Search, &[ExitMode], "cancel"),
        ],
        M::DocSearch if app.doc_search.active => vec![
            Note("type to search"),
            Keys(M::DocSearch, &[ConfirmAction], "done"),
            Keys(M::DocSearch, &[ToggleSearchMode], "filter headings"),
            Keys(M::DocSearch, &[ExitMode], "cancel"),
        ],
        M::DocSearch => vec![
            Keys(M::DocSearch, &[NextMatch, PrevMatch], "next/prev"),
            Keys(M::DocSearch, &[ScrollDown, ScrollUp], "scroll"),
            Keys(M::DocSearch, &[EnterDocSearch], "edit"),
            Keys(M::DocSearch, &[ExitMode], "clear"),
        ],
        M::Help => vec![
            Keys(M::Help, &[HelpScrollDown, HelpScrollUp], "scroll"),
            Keys(M::Help, &[First, Last], "top/end"),
            Keys(M::Help, &[ToggleHelp], "close"),
        ],
        M::ThemePicker => vec![
            Keys(
                M::ThemePicker,
                &[ThemePickerNext, ThemePickerPrevious],
                "preview",
            ),
            Keys(M::ThemePicker, &[ApplyTheme], "keep"),
            Keys(M::ThemePicker, &[ToggleThemePicker], "cancel"),
        ],
        M::Interactive => {
            let nav = Keys(
                M::Interactive,
                &[InteractiveNextLink, InteractivePreviousLink],
                "focus",
            );
            let act = |what| Keys(M::Interactive, &[InteractiveActivate], what);
            let mut hints = vec![nav];
            match app
                .interactive_state
                .current_element()
                .map(|elem| &elem.element_type)
            {
                Some(ElementType::Checkbox { .. }) => hints.push(act("toggle & save")),
                Some(ElementType::Table { .. }) => hints.push(act("cells")),
                Some(ElementType::Link { .. }) => hints.push(act("follow")),
                Some(ElementType::Details { .. }) => hints.push(act("toggle")),
                Some(ElementType::Image { .. }) => hints.push(act("open image")),
                Some(ElementType::CodeBlock { .. }) => hints.push(act("inspect")),
                None => {}
            }
            hints.push(Keys(M::Interactive, &[CopyContent], "copy"));
            hints.push(Keys(M::Interactive, &[OpenInEditor], "edit"));
            hints.push(Keys(M::Interactive, &[ExitInteractiveMode], "done"));
            hints
        }
        M::InteractiveTable => vec![
            Keys(
                M::InteractiveTable,
                &[InteractiveNext, InteractivePrevious],
                "row",
            ),
            Keys(
                M::InteractiveTable,
                &[InteractiveLeft, InteractiveRight],
                "column",
            ),
            Keys(M::InteractiveTable, &[InteractiveActivate], "edit"),
            Keys(M::InteractiveTable, &[EnterSearchMode], "filter"),
            Keys(M::InteractiveTable, &[CommandPaletteAutocomplete], "sort"),
            Keys(
                M::InteractiveTable,
                &[ExploreTable],
                if app.tools.inspector.inline {
                    "expand"
                } else {
                    "inline"
                },
            ),
            Keys(M::InteractiveTable, &[FocusNextWidget], "focus"),
            Keys(M::InteractiveTable, &[CopyTableCell], "copy"),
            Keys(M::InteractiveTable, &[ExitMode], "done"),
        ],
        M::TextSelection => vec![
            Keys(
                M::TextSelection,
                &[
                    TextSelectionLeft,
                    TextSelectionDown,
                    TextSelectionUp,
                    TextSelectionRight,
                ],
                "move",
            ),
            Keys(
                M::TextSelection,
                &[StartTextSelection, StartLineSelection],
                "char/line",
            ),
            Keys(M::TextSelection, &[SwapTextSelectionEnds], "swap ends"),
            Keys(M::TextSelection, &[CopyTextSelection], "copy"),
            Keys(M::TextSelection, &[CancelTextSelection], "clear"),
        ],
        M::LinkFollow => vec![
            Keys(M::LinkFollow, &[NextLink, PreviousLink], "move"),
            Keys(M::LinkFollow, &[FollowLink], "follow"),
            Keys(M::LinkFollow, &[LinkSearch], "search"),
            Keys(M::LinkFollow, &[CopyContent], "copy"),
            Keys(M::LinkFollow, &[ExitMode], "done"),
        ],
        M::LinkSearch => vec![
            Note("type to filter links"),
            Keys(M::LinkSearch, &[FollowLink], "follow"),
            Keys(M::LinkSearch, &[ExitMode], "stop"),
        ],
        M::FilePicker => vec![
            Keys(M::FilePicker, &[Next, Previous], "move"),
            Keys(M::FilePicker, &[FollowLink], "open"),
            Keys(M::FilePicker, &[LinkSearch], "search"),
            Keys(M::FilePicker, &[ParentDirectory], "up"),
            Keys(M::FilePicker, &[ToggleHidden], "hidden"),
            Keys(M::FilePicker, &[ExitMode], "close"),
        ],
        M::FileSearch => vec![
            Note("type to filter files"),
            Keys(M::FileSearch, &[FollowLink], "open"),
            Keys(M::FileSearch, &[ExitMode], "stop"),
        ],
        M::CommandPalette if matches!(app.tools.active, crate::tui::app::Tool::Inspect(_)) => {
            let crate::tui::app::Tool::Inspect(panel) = app.tools.active else {
                unreachable!()
            };
            use crate::tui::app::Panel::*;
            let (enter, tab) = match panel {
                Code => ("copy", "mark range"),
                Table => ("apply", "sort"),
                Tasks => ("toggle & save", "open/all"),
                Links => ("follow", "copy target"),
                Gallery => ("full screen", "copy path"),
                History => ("jump", ""),
                Diff => ("", ""),
            };
            let mut hints = vec![];
            if !enter.is_empty() {
                hints.push(Keys(M::CommandPalette, &[ConfirmAction], enter));
            }
            if !tab.is_empty() {
                hints.push(Keys(M::CommandPalette, &[CommandPaletteAutocomplete], tab));
            }
            hints.push(Keys(
                M::CommandPalette,
                &[CommandPaletteNext, CommandPalettePrev],
                "move",
            ));
            hints.push(Keys(M::CommandPalette, &[ExitMode], "close"));
            if panel == Table {
                hints.push(Note("← → column   Ctrl+Y copy   PgUp/PgDn tables"));
            }
            hints
        }
        M::CommandPalette if app.tools.active == crate::tui::app::Tool::Map => vec![
            Note("filter headings"),
            Keys(
                M::CommandPalette,
                &[CommandPaletteNext, CommandPalettePrev],
                "move",
            ),
            Keys(M::CommandPalette, &[ConfirmAction], "jump"),
            Keys(M::CommandPalette, &[ExitMode], "close"),
        ],
        M::CommandPalette if app.tools.active == crate::tui::app::Tool::Query => vec![
            Keys(M::CommandPalette, &[ConfirmAction], "copy CLI"),
            Keys(
                M::CommandPalette,
                &[CommandPaletteAutocomplete],
                "copy output",
            ),
            Keys(
                M::CommandPalette,
                &[CommandPaletteNext, CommandPalettePrev],
                "scroll",
            ),
            Keys(M::CommandPalette, &[ExitMode], "close"),
        ],
        M::CommandPalette => vec![
            Note("type a command"),
            Keys(
                M::CommandPalette,
                &[CommandPaletteNext, CommandPalettePrev],
                "move",
            ),
            Keys(M::CommandPalette, &[CommandPaletteAutocomplete], "complete"),
            Keys(M::CommandPalette, &[ConfirmAction], "run"),
            Keys(M::CommandPalette, &[ExitMode], "cancel"),
        ],
        M::CellEdit => vec![
            Keys(M::CellEdit, &[ConfirmAction], "apply"),
            Keys(M::CellEdit, &[CancelAction], "cancel"),
            Note("← → move   Ctrl+U clear"),
        ],
        M::ConfirmDialog => vec![
            Keys(M::ConfirmDialog, &[ConfirmAction], "yes"),
            Keys(M::ConfirmDialog, &[CancelAction], "no"),
        ],
        M::ImageViewer => vec![
            Keys(M::ImageViewer, &[TogglePlayback], "play/pause"),
            Keys(M::ImageViewer, &[PreviousFrame, NextFrame], "frame"),
            Keys(M::ImageViewer, &[ExitMode], "close"),
        ],
    }
}

/// Render the footer with context-aware keybinding hints.
///
/// The hints are the ones for the mode the keys are read in, so they never
/// name a key that is typing text or driving a popup. Key labels come from
/// the live keybindings, so they follow a remap. On a narrow terminal hints
/// drop from the end, but the one for help always stays.
///
/// A hint is also something to click, which does what its key does. One for
/// a single key takes the click anywhere on it. One for a pair, `j/k move`,
/// takes it on either key.
fn render_footer(frame: &mut Frame, app: &App, area: Rect, targets: &mut Targets) {
    use unicode_width::UnicodeWidthStr;

    let theme = &app.theme;
    let key_style = theme.help_key_style();
    let desc_style = theme.help_desc_style();

    // A hint's spans, and each thing to click in it: the columns from the
    // hint's start, and the action.
    type Drawn = (Vec<Span<'static>>, Vec<(std::ops::Range<usize>, Action)>);
    let render = |hint: &Hint| -> Drawn {
        match hint {
            Hint::Keys(mode, actions, desc) => {
                let keys: Vec<(String, Action)> = actions
                    .iter()
                    .filter_map(|action| {
                        let key = app.keybindings.keys_for_action(*mode, *action);
                        Some((key.into_iter().next()?, *action))
                    })
                    .collect();
                if keys.is_empty() {
                    // Unbound in the user's config: there is no key to show.
                    return (Vec::new(), Vec::new());
                }
                let label = keys
                    .iter()
                    .map(|(key, _)| key.as_str())
                    .collect::<Vec<_>>()
                    .join("/");
                let chip = format!(" {label} ");
                let text = format!(" {desc}  ");
                let clicks = match keys.as_slice() {
                    // The trailing gap belongs to no hint.
                    [(_, action)] => vec![(0..chip.width() + text.width() - 2, *action)],
                    keys => {
                        let mut at = 1;
                        keys.iter()
                            .map(|(key, action)| {
                                let columns = at..at + key.width();
                                at = columns.end + 1;
                                (columns, *action)
                            })
                            .collect()
                    }
                };
                (
                    vec![
                        Span::styled(chip, key_style),
                        Span::styled(text, desc_style),
                    ],
                    clicks,
                )
            }
            Hint::Note(text) => (
                vec![Span::styled(
                    format!(" {text}  "),
                    desc_style.add_modifier(Modifier::ITALIC),
                )],
                Vec::new(),
            ),
        }
    };
    let width = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();

    // Every other mode's hints say how to leave it.
    let help = if app.current_keybinding_mode() == KeybindingMode::Normal {
        render(&Hint::Keys(
            KeybindingMode::Normal,
            &[Action::ToggleHelp],
            "help",
        ))
    } else {
        (Vec::new(), Vec::new())
    };

    let budget = usize::from(area.width).saturating_sub(width(&help.0));
    let mut spans: Vec<Span> = Vec::new();
    let mut place = |spans: &mut Vec<Span<'static>>, (hint, clicks): Drawn| {
        let start = width(spans);
        for (columns, action) in clicks {
            let hint = Rect {
                x: area.x.saturating_add((start + columns.start) as u16),
                width: columns.len() as u16,
                ..area
            };
            targets.add(hint.intersection(area), Target::Hint(action));
        }
        spans.extend(hint);
    };
    for hint in footer_hints(app) {
        let hint = render(&hint);
        if width(&spans) + width(&hint.0) > budget {
            break;
        }
        place(&mut spans, hint);
    }
    place(&mut spans, help);

    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(theme.footer_style()),
        area,
    );
}

use crate::parser::content::parse_content;
use crate::parser::output::{Block as ContentBlock, InlineElement};
use crate::parser::utils::parse_inline_html;
use crate::tui::syntax::SyntaxHighlighter;

/// Render raw markdown source with line numbers
fn render_raw_markdown(content: &str, theme: &Theme) -> Text<'static> {
    let lines: Vec<Line<'static>> = content
        .lines()
        .enumerate()
        .map(|(idx, line)| {
            // Line number with subtle styling (using border color for subtlety)
            let line_num = Span::styled(
                format!("{:4} │ ", idx + 1),
                Style::default().fg(theme.border_unfocused),
            );
            // Replace tabs with spaces to avoid terminal rendering artifacts
            let line_content = line.replace('\t', "    ");
            // Raw content with plain text styling
            let content_span = Span::styled(line_content, Style::default().fg(theme.foreground));
            Line::from(vec![line_num, content_span])
        })
        .collect();

    Text::from(lines)
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn render_markdown_enhanced(
    content: &str,
    highlighter: &SyntaxHighlighter,
    theme: &Theme,
    selected_element_id: Option<crate::tui::interactive::ElementId>,
    interactive_state: Option<&crate::tui::interactive::InteractiveState>,
    available_width: Option<u16>,
    pictures: &Pictures,
    fences: CodeFences,
) -> Text<'static> {
    Text::from(
        render_markdown_with_blocks(
            content,
            highlighter,
            theme,
            selected_element_id,
            interactive_state,
            available_width,
            pictures,
            fences,
        )
        .lines,
    )
}

/// The bytes of `spans[index]` in the text the spans make up.
fn span_bytes(spans: &[Span], index: usize) -> std::ops::Range<usize> {
    let start: usize = spans[..index].iter().map(|span| span.content.len()).sum();
    start..start + spans[index].content.len()
}

/// Regions for links drawn on `line` by a path that does not report where:
/// a nested list item, a paragraph inside a `<details>`. Each is matched, in
/// order, to the next span in the link style that holds its text.
fn link_regions_by_style<'a>(
    index: usize,
    line: &Line,
    links: impl Iterator<Item = (ElementId, &'a str)>,
    theme: &Theme,
    regions: &mut Vec<Region>,
) {
    let style = theme.link_style();
    let mut next = 0;
    for (id, text) in links {
        let found = (next..line.spans.len())
            .find(|&at| line.spans[at].style == style && line.spans[at].content == text);
        if let Some(at) = found {
            regions.push(Region::bytes(id, index, span_bytes(&line.spans, at)));
            next = at + 1;
        }
    }
}

/// A section as lines, with the line each top-level block starts on, which
/// places interactive elements on screen, and where each element was drawn,
/// which is how a click finds one.
#[allow(clippy::too_many_arguments)]
fn render_markdown_with_blocks(
    content: &str,
    highlighter: &SyntaxHighlighter,
    theme: &Theme,
    selected_element_id: Option<crate::tui::interactive::ElementId>,
    interactive_state: Option<&crate::tui::interactive::InteractiveState>,
    available_width: Option<u16>,
    pictures: &Pictures,
    fences: CodeFences,
) -> Rendered {
    let mut lines = Vec::new();
    let mut regions: Vec<Region> = Vec::new();
    let mut headings = Vec::new();

    // Parse content into structured blocks
    let blocks = parse_content(content, 0);
    let mut block_lines = Vec::with_capacity(blocks.len());

    for (block_idx, block) in blocks.iter().enumerate() {
        block_lines.push(lines.len());
        // Check if any element in this block is selected (block-level or inline)
        let is_block_selected = selected_element_id
            .map(|id| id.block_idx == block_idx)
            .unwrap_or(false);

        // Get the selected inline element index within this block (if any)
        let selected_inline_idx = selected_element_id
            .filter(|id| id.block_idx == block_idx)
            .and_then(|id| id.sub_idx);

        match block {
            ContentBlock::Heading {
                level,
                content,
                inline,
                anchor,
            } => {
                headings.push((lines.len(), *level, anchor.clone()));
                // Render sub-heading with appropriate styling
                let mut formatted = if !inline.is_empty() {
                    render_inline_elements(inline, theme, selected_inline_idx)
                } else {
                    format_inline_markdown(content, theme)
                };

                // Apply heading style to all spans
                let heading_style = Style::default()
                    .fg(theme.heading_color(*level))
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED);

                for span in &mut formatted {
                    span.style = heading_style;
                }

                // Add selection indicator if selected (with background for visibility)
                if is_block_selected {
                    formatted.insert(0, Span::styled("→ ", theme.marker_style()));
                }

                lines.push(Line::from(formatted));
            }
            ContentBlock::Paragraph { content, inline } => {
                let (mut formatted, marks) = if !inline.is_empty() {
                    inline_spans(inline, theme, selected_inline_idx, pictures)
                } else {
                    (format_inline_markdown(content, theme), Vec::new())
                };

                // Add selection indicator (with background for visibility)
                if is_block_selected {
                    formatted.insert(0, Span::styled("→ ", theme.marker_style()));
                }
                // Each link, and each image named where it is not drawn.
                let shift = usize::from(is_block_selected);
                for (inline_idx, span) in marks {
                    regions.push(Region::bytes(
                        ElementId::new(block_idx, Some(inline_idx)),
                        lines.len(),
                        span_bytes(&formatted, span + shift),
                    ));
                }

                lines.push(Line::from(formatted));

                // If the paragraph has an image that is drawn, add blank lines
                // to reserve space for it. Images are rendered on top at this
                // position, so the text below has to be pushed down
                if pictures.shows_any(inline) {
                    // Reserve space for image rendering overlay
                    use crate::tui::interactive::PARAGRAPH_IMAGE_PLACEHOLDER_LINES;
                    let first = lines.len();
                    for _ in 0..PARAGRAPH_IMAGE_PLACEHOLDER_LINES {
                        lines.push(Line::from(vec![]));
                    }
                    for (inline_idx, elem) in inline.iter().enumerate() {
                        if matches!(elem, InlineElement::Image { src, .. } if pictures.shows(src)) {
                            regions.push(Region::lines(
                                ElementId::new(block_idx, Some(inline_idx)),
                                first..lines.len(),
                            ));
                        }
                    }
                }
            }
            ContentBlock::Code {
                language, content, ..
            } => {
                let first = lines.len();

                // A mermaid block that is drawn as a diagram: its header,
                // and the rows the diagram is drawn over. One that is not,
                // or could not be, is the code it is.
                if let Some(rows) = pictures.diagram_rows(language.as_deref(), content) {
                    let mut header_spans = vec![];
                    if is_block_selected {
                        header_spans.push(Span::styled("→ ", theme.marker_style()));
                    }
                    header_spans.push(Span::styled("▸ mermaid diagram", theme.code_fence_style()));
                    lines.push(Line::from(header_spans));
                    for _ in 0..rows {
                        lines.push(Line::from(vec![]));
                    }
                } else {
                    lines.extend(render_code_block(
                        language.as_deref(),
                        content,
                        highlighter,
                        theme,
                        is_block_selected,
                        fences,
                        available_width,
                    ));
                }
                regions.push(Region::lines(
                    ElementId::new(block_idx, None),
                    first..lines.len(),
                ));
            }
            ContentBlock::List {
                ordered,
                items,
                start,
            } => {
                for (idx, item) in items.iter().enumerate() {
                    // Check if this specific list item (checkbox) is selected
                    let is_item_selected = selected_element_id
                        .map(|id| id.block_idx == block_idx && id.sub_idx == Some(idx))
                        .unwrap_or(false);

                    // Check if a link within this list item is selected
                    use crate::tui::interactive::{LINK_ITEM_MULTIPLIER, LINK_OFFSET};
                    let selected_link_inline_idx = selected_element_id.and_then(|id| {
                        if id.block_idx == block_idx {
                            id.sub_idx.and_then(|sub| {
                                // Decode: check if this is a link sub_idx for this item
                                let item_link_base = idx * LINK_ITEM_MULTIPLIER + LINK_OFFSET;
                                let next_item_link_base =
                                    (idx + 1) * LINK_ITEM_MULTIPLIER + LINK_OFFSET;
                                if sub >= LINK_OFFSET
                                    && sub >= item_link_base
                                    && sub < next_item_link_base
                                {
                                    Some(sub - item_link_base)
                                } else {
                                    None
                                }
                            })
                        } else {
                            None
                        }
                    });

                    // Determine which line should have the pointer based on selected link's line_offset
                    let selected_line_offset: Option<usize> =
                        selected_link_inline_idx.and_then(|inline_idx| {
                            item.inline.get(inline_idx).and_then(|elem| {
                                if let InlineElement::Link { line_offset, .. } = elem {
                                    // Use line_offset if provided, otherwise default to 0
                                    Some(line_offset.unwrap_or(0))
                                } else {
                                    None
                                }
                            })
                        });

                    // For checkboxes, always select line 0; for links, use their line_offset
                    let pointer_line = if is_item_selected {
                        Some(0)
                    } else {
                        selected_line_offset
                    };
                    let item_first_row = lines.len();
                    // A task's box is a control: a click on it ticks the
                    // task. The rest of its row selects it, like any element.
                    let task_id = item.checked.map(|_| ElementId::new(block_idx, Some(idx)));
                    // The item's links placed exactly, by their index in
                    // `item.inline`. The others are found by their style below.
                    let mut placed_links: Vec<usize> = Vec::new();

                    // Check if content has nested items (contains newlines with indentation)
                    let has_nested = item.content.contains('\n');

                    if has_nested {
                        // Render multi-line item with nested items
                        let content_lines = item.content.lines();
                        for (line_idx, line) in content_lines.enumerate() {
                            // Check if this specific line should have the pointer
                            let show_pointer = pointer_line == Some(line_idx);

                            if line_idx == 0 {
                                // First line: use regular list marker
                                let mut spans = vec![];

                                // Pointer replaces leading spaces, not prepended
                                if show_pointer {
                                    spans.push(Span::styled("→ ", theme.marker_style()));
                                } else {
                                    spans.push(Span::raw("  "));
                                }

                                let prefix = if let Some(checked) = item.checked {
                                    let checkbox = if checked { "☑" } else { "☐" };
                                    format!("{} ", checkbox)
                                } else if *ordered {
                                    format!("{}. ", start.unwrap_or(1) + idx as u64)
                                } else {
                                    "• ".to_string()
                                };
                                let formatted = format_inline_markdown(line, theme);
                                spans.push(Span::styled(
                                    prefix,
                                    Style::default().fg(theme.list_bullet),
                                ));
                                spans.extend(formatted);
                                if let Some(id) = task_id {
                                    regions.push(
                                        Region::bytes(id, lines.len(), span_bytes(&spans, 1))
                                            .activating(),
                                    );
                                }
                                lines.push(Line::from(spans));
                            } else {
                                // Nested items: detect indentation and add bullet/checkbox
                                let trimmed = line.trim_start();
                                let indent_count = line.len() - trimmed.len();
                                if indent_count > 0 {
                                    // Check if this is a task list item by looking for checkbox in text
                                    let (is_task, checked, text_after_marker) =
                                        detect_checkbox_in_text(trimmed);

                                    let mut spans = vec![];

                                    // Calculate indent: reserve 2 chars for pointer at appropriate depth
                                    // Base indent (2) + nested indent, with pointer replacing last 2 chars
                                    let total_indent = indent_count + 2;
                                    if show_pointer {
                                        // Indent up to pointer position, then pointer
                                        let pre_pointer_indent =
                                            " ".repeat(total_indent.saturating_sub(2));
                                        spans.push(Span::raw(pre_pointer_indent));
                                        spans.push(Span::styled("→ ", theme.marker_style()));
                                    } else {
                                        spans.push(Span::raw(" ".repeat(total_indent)));
                                    }

                                    let marker = if is_task {
                                        // Task list item with checkbox
                                        if checked { "☑ " } else { "☐ " }
                                    } else {
                                        // Regular bullet
                                        "• "
                                    };

                                    let formatted =
                                        format_inline_markdown(text_after_marker, theme);
                                    spans.push(Span::styled(
                                        marker,
                                        Style::default().fg(theme.list_bullet),
                                    ));
                                    spans.extend(formatted);
                                    lines.push(Line::from(spans));
                                } else {
                                    // Empty line or continuation
                                    lines.push(Line::from(line.to_string()));
                                }
                            }
                        }
                    } else {
                        // Simple single-line item (or item with nested blocks).
                        // Only the item's own run: the rest of `inline` is its
                        // nested blocks, which are drawn below it.
                        let own = crate::parser::content::own_inline(item);
                        let (formatted, marks) = if !own.is_empty() {
                            inline_spans(own, theme, selected_link_inline_idx, pictures)
                        } else {
                            (format_inline_markdown(&item.content, theme), Vec::new())
                        };

                        let mut spans = vec![];

                        // Pointer replaces leading spaces, not prepended
                        if pointer_line == Some(0) {
                            spans.push(Span::styled("→ ", theme.marker_style()));
                        } else {
                            spans.push(Span::raw("  "));
                        }

                        let prefix = if let Some(checked) = item.checked {
                            let checkbox = if checked { "☑" } else { "☐" };
                            format!("{} ", checkbox)
                        } else if *ordered {
                            format!("{}. ", start.unwrap_or(1) + idx as u64)
                        } else {
                            "• ".to_string()
                        };

                        spans.push(Span::styled(prefix, Style::default().fg(theme.list_bullet)));
                        // The pointer and the marker come before the text.
                        let before = spans.len();
                        spans.extend(formatted);
                        if let Some(id) = task_id {
                            regions.push(
                                Region::bytes(id, lines.len(), span_bytes(&spans, 1)).activating(),
                            );
                        }
                        for (inline_idx, span) in marks {
                            // A link, or an image named where it is not
                            // drawn: each is found by its own number.
                            let sub_idx = if matches!(own[inline_idx], InlineElement::Link { .. }) {
                                placed_links.push(inline_idx);
                                idx * LINK_ITEM_MULTIPLIER + inline_idx + LINK_OFFSET
                            } else {
                                idx * crate::tui::interactive::ITEM_MULTIPLIER
                                    + inline_idx * crate::tui::interactive::NESTED_MULTIPLIER
                                    + crate::tui::interactive::INLINE_IMAGE_OFFSET
                            };
                            regions.push(Region::bytes(
                                ElementId::new(block_idx, Some(sub_idx)),
                                lines.len(),
                                span_bytes(&spans, span + before),
                            ));
                        }
                        lines.push(Line::from(spans));
                    }
                    if let Some(id) = task_id {
                        regions.push(Region::lines(id, item_first_row..item_first_row + 1));
                    }

                    // An image in a list item is drawn over these rows by
                    // `render_inline_images`, the same way a paragraph's is.
                    // Without them the image has nowhere to go and is simply
                    // never painted, which is what used to happen.
                    use crate::tui::interactive::{
                        CODE_BLOCK_OFFSET, IMAGE_OFFSET, INLINE_IMAGE_OFFSET, ITEM_MULTIPLIER,
                        NESTED_MULTIPLIER, TABLE_OFFSET,
                    };
                    if pictures.shows_any(&item.inline) {
                        use crate::tui::interactive::PARAGRAPH_IMAGE_PLACEHOLDER_LINES;
                        let first = lines.len();
                        for _ in 0..PARAGRAPH_IMAGE_PLACEHOLDER_LINES {
                            lines.push(Line::from(vec![]));
                        }
                        for (inline_idx, elem) in item.inline.iter().enumerate() {
                            if matches!(elem, InlineElement::Image { src, .. } if pictures.shows(src))
                            {
                                regions.push(Region::lines(
                                    ElementId::new(
                                        block_idx,
                                        Some(
                                            idx * ITEM_MULTIPLIER
                                                + inline_idx * NESTED_MULTIPLIER
                                                + INLINE_IMAGE_OFFSET,
                                        ),
                                    ),
                                    first..lines.len(),
                                ));
                            }
                        }
                    }

                    // Render nested blocks within this list item (e.g., code blocks)
                    for (nested_idx, nested_block) in item.blocks.iter().enumerate() {
                        // Check if this nested block is selected
                        let is_nested_selected = selected_element_id
                            .map(|id| {
                                if id.block_idx != block_idx {
                                    return false;
                                }
                                if let Some(sub) = id.sub_idx {
                                    // Decode the sub_idx to check if it matches this nested block
                                    let base =
                                        idx * ITEM_MULTIPLIER + nested_idx * NESTED_MULTIPLIER;
                                    sub == base + CODE_BLOCK_OFFSET
                                        || sub == base + TABLE_OFFSET
                                        || sub == base + IMAGE_OFFSET
                                } else {
                                    false
                                }
                            })
                            .unwrap_or(false);

                        // Reduce width by indent (5 spaces)
                        let nested_width = available_width.map(|w| w.saturating_sub(5));
                        let nested_lines = render_block_to_lines(
                            nested_block,
                            highlighter,
                            theme,
                            nested_width,
                            fences,
                        );
                        let base = idx * ITEM_MULTIPLIER + nested_idx * NESTED_MULTIPLIER;
                        let offset = match nested_block {
                            ContentBlock::Code { .. } => Some(CODE_BLOCK_OFFSET),
                            ContentBlock::Table { .. } => Some(TABLE_OFFSET),
                            _ => None,
                        };
                        if let Some(offset) = offset {
                            regions.push(Region::lines(
                                ElementId::new(block_idx, Some(base + offset)),
                                lines.len()..lines.len() + nested_lines.len(),
                            ));
                        }
                        for (line_idx, nested_line) in nested_lines.into_iter().enumerate() {
                            let mut indented_spans = vec![];

                            // Add selection indicator on first line of nested block
                            if is_nested_selected && line_idx == 0 {
                                indented_spans.push(Span::styled("→ ", theme.marker_style()));
                                indented_spans.push(Span::raw("   ")); // 3 spaces (5 - 2 for arrow)
                            } else {
                                indented_spans.push(Span::raw("     ")); // 5 spaces indent
                            }

                            indented_spans.extend(nested_line.spans);
                            lines.push(Line::from(indented_spans));
                        }
                    }

                    // A selected link in a nested item sits `line_offset` rows
                    // below the item's own, drawn by the nested list above, so
                    // the pointer goes over that row's indent.
                    if let Some(row) = pointer_line
                        .filter(|&offset| !has_nested && offset > 0)
                        .map(|offset| item_first_row + offset)
                        && let Some(line) = lines.get_mut(row)
                        && line.spans.first().is_some_and(|s| s.content == "     ")
                    {
                        line.spans[0] = Span::raw("   ");
                        line.spans
                            .insert(0, Span::styled("→ ", theme.marker_style()));
                    }

                    // The item's other links: in a nested item, or a line of
                    // its own text drawn without its inline run.
                    let mut by_line: std::collections::BTreeMap<usize, Vec<(ElementId, &str)>> =
                        std::collections::BTreeMap::new();
                    for (inline_idx, elem) in item.inline.iter().enumerate() {
                        if let InlineElement::Link {
                            text, line_offset, ..
                        } = elem
                            && !placed_links.contains(&inline_idx)
                        {
                            by_line
                                .entry(item_first_row + line_offset.unwrap_or(0))
                                .or_default()
                                .push((
                                    ElementId::new(
                                        block_idx,
                                        Some(idx * LINK_ITEM_MULTIPLIER + inline_idx + LINK_OFFSET),
                                    ),
                                    text.as_str(),
                                ));
                        }
                    }
                    for (row, links) in by_line {
                        if let Some(line) = lines.get(row) {
                            link_regions_by_style(
                                row,
                                line,
                                links.into_iter(),
                                theme,
                                &mut regions,
                            );
                        }
                    }
                }
            }
            ContentBlock::Blockquote {
                content,
                blocks: nested,
            } => {
                // GFM alerts / Obsidian callouts: > [!NOTE], > [!warning] …
                if let Some(callout_lines) = render_callout_lines(content, theme) {
                    lines.extend(callout_lines);
                } else
                // If we have nested blocks, render them recursively
                if !nested.is_empty() {
                    for nested_block in nested {
                        // Reduce width by blockquote prefix (2 chars)
                        let nested_width = available_width.map(|w| w.saturating_sub(2));
                        let nested_lines = render_block_to_lines(
                            nested_block,
                            highlighter,
                            theme,
                            nested_width,
                            fences,
                        );
                        for nested_line in nested_lines {
                            let mut spans = vec![Span::styled(
                                "│ ",
                                Style::default().fg(theme.blockquote_border),
                            )];
                            spans.extend(nested_line.spans.into_iter().map(|span| {
                                Span::styled(
                                    span.content,
                                    span.style
                                        .fg(theme.blockquote_fg)
                                        .add_modifier(Modifier::ITALIC),
                                )
                            }));
                            lines.push(Line::from(spans));
                        }
                    }
                } else {
                    // Fallback to raw content
                    for line in content.lines() {
                        let formatted = format_inline_markdown(line, theme);
                        let mut spans = vec![Span::styled(
                            "│ ",
                            Style::default().fg(theme.blockquote_border),
                        )];
                        spans.extend(formatted.into_iter().map(|span| {
                            Span::styled(
                                span.content,
                                span.style
                                    .fg(theme.blockquote_fg)
                                    .add_modifier(Modifier::ITALIC),
                            )
                        }));
                        lines.push(Line::from(spans));
                    }
                }
            }
            ContentBlock::Table {
                headers,
                alignments,
                rows,
            } => {
                let (table_lines, grid) = document_table(
                    headers,
                    alignments,
                    rows,
                    theme,
                    available_width,
                    is_block_selected,
                );
                regions.push(Region::table(
                    ElementId::new(block_idx, None),
                    lines.len()..lines.len() + table_lines.len(),
                    grid,
                ));
                lines.extend(table_lines);
            }
            ContentBlock::Image { alt, src, .. } => {
                // Create placeholder space for image
                // The actual image will be rendered as a StatefulImage widget
                let mut img_line = vec![];
                if is_block_selected {
                    img_line.push(Span::styled("→ ", theme.marker_style()));
                }
                img_line.push(Span::styled("🖼 ", Style::default().fg(theme.list_bullet)));
                img_line.push(Span::styled(
                    alt.clone(),
                    Style::default()
                        .fg(theme.link_fg)
                        .add_modifier(Modifier::ITALIC),
                ));
                img_line.push(Span::raw(" "));
                img_line.push(Span::styled(
                    format!("({})", src),
                    Style::default().fg(theme.blockquote_fg),
                ));
                let first = lines.len();
                lines.push(Line::from(img_line));

                // Empty lines for the image to be drawn over, when it is
                if pictures.shows(src) {
                    use crate::tui::interactive::IMAGE_PLACEHOLDER_LINES;
                    for _ in 0..IMAGE_PLACEHOLDER_LINES {
                        lines.push(Line::from(""));
                    }
                }
                regions.push(Region::lines(
                    ElementId::new(block_idx, None),
                    first..lines.len(),
                ));
            }
            ContentBlock::Details {
                summary,
                blocks: nested,
                ..
            } => {
                // Check if this details block is expanded
                let element_id = crate::tui::interactive::ElementId {
                    block_idx,
                    sub_idx: None,
                };
                let is_expanded = interactive_state
                    .map(|state| state.is_details_expanded(element_id))
                    .unwrap_or(false);

                // Render details block with expand/collapse indicator
                let mut summary_spans = vec![];

                // Add selection indicator (with background for visibility)
                if is_block_selected {
                    summary_spans.push(Span::styled("→ ", theme.marker_style()));
                }

                // Show ▼ when expanded, ▶ when collapsed
                let indicator = if is_expanded { "▼ " } else { "▶ " };
                summary_spans.push(Span::styled(
                    indicator,
                    Style::default().fg(theme.list_bullet),
                ));

                // Parse and render inline HTML in summary (e.g., <strong>Navigation</strong>)
                let summary_elements = parse_inline_html(summary);
                let rendered_summary = render_inline_elements(&summary_elements, theme, None);
                summary_spans.extend(rendered_summary);

                // The summary is the control that opens and closes the block.
                regions.push(Region::lines(element_id, lines.len()..lines.len() + 1).activating());
                lines.push(Line::from(summary_spans));

                // Only render nested content if expanded
                if is_expanded {
                    for (nested_idx, nested_block) in nested.iter().enumerate() {
                        // Check if this nested block is selected
                        let nested_sub_idx = crate::tui::interactive::DETAILS_NESTED_BASE
                            + nested_idx * crate::tui::interactive::DETAILS_NESTED_MULTIPLIER;

                        // Check various offsets for different block types
                        let table_id = nested_sub_idx + crate::tui::interactive::TABLE_OFFSET;
                        let code_id = nested_sub_idx + crate::tui::interactive::CODE_BLOCK_OFFSET;
                        let image_id = nested_sub_idx + crate::tui::interactive::IMAGE_OFFSET;

                        let is_nested_selected = selected_element_id
                            .map(|sel_id| {
                                sel_id.block_idx == block_idx
                                    && sel_id.sub_idx.is_some_and(|sub| {
                                        sub == table_id
                                            || sub == code_id
                                            || sub == image_id
                                            || (sub
                                                >= nested_sub_idx
                                                    + crate::tui::interactive::LINK_OFFSET
                                                && sub
                                                    < nested_sub_idx
                                                        + crate::tui::interactive::LINK_OFFSET
                                                        + 100)
                                    })
                            })
                            .unwrap_or(false);

                        // Handle tables specially to preserve interactive rendering
                        if let ContentBlock::Table {
                            headers: nested_headers,
                            alignments: nested_alignments,
                            rows: nested_rows,
                        } = nested_block
                        {
                            // Check if this specific table is selected and in table mode
                            let is_this_table_selected = selected_element_id
                                .map(|sel_id| {
                                    sel_id.block_idx == block_idx
                                        && sel_id.sub_idx == Some(table_id)
                                })
                                .unwrap_or(false);

                            // Reduce available width by indent (2 spaces)
                            let nested_width = available_width.map(|w| w.saturating_sub(2));
                            let (table_lines, mut grid) = document_table(
                                nested_headers,
                                nested_alignments,
                                nested_rows,
                                theme,
                                nested_width,
                                is_this_table_selected,
                            );
                            for cols in &mut grid.cols {
                                *cols = cols.start + 2..cols.end + 2;
                            }
                            regions.push(Region::table(
                                ElementId::new(block_idx, Some(table_id)),
                                lines.len()..lines.len() + table_lines.len(),
                                grid,
                            ));

                            for nested_line in table_lines {
                                let mut spans = vec![Span::raw("  ")]; // Indent
                                spans.extend(nested_line.spans);
                                lines.push(Line::from(spans));
                            }
                        } else {
                            // Other block types use the standard renderer
                            // Reduce width by indent (2 spaces)
                            let block_width = available_width.map(|w| w.saturating_sub(2));
                            let nested_lines = render_block_to_lines(
                                nested_block,
                                highlighter,
                                theme,
                                block_width,
                                fences,
                            );
                            let first = lines.len();
                            let nested_id = match nested_block {
                                ContentBlock::Code { .. } => Some(code_id),
                                ContentBlock::Image { .. } => Some(image_id),
                                _ => None,
                            };
                            if let Some(sub_idx) = nested_id {
                                regions.push(Region::lines(
                                    ElementId::new(block_idx, Some(sub_idx)),
                                    first..first + nested_lines.len(),
                                ));
                            }
                            for (line_idx, nested_line) in nested_lines.into_iter().enumerate() {
                                let mut spans = vec![];

                                // Add selection indicator for first line of selected nested block
                                if is_nested_selected && line_idx == 0 {
                                    spans.push(Span::styled("→ ", theme.marker_style()));
                                } else {
                                    spans.push(Span::raw("  ")); // Indent
                                }

                                spans.extend(nested_line.spans);
                                lines.push(Line::from(spans));
                            }
                            // A nested paragraph is one line, its links on it.
                            if let ContentBlock::Paragraph { inline, .. } = nested_block
                                && let Some(line) = lines.get(first)
                            {
                                let links = inline.iter().enumerate().filter_map(|(i, elem)| {
                                    let InlineElement::Link { text, .. } = elem else {
                                        return None;
                                    };
                                    let sub_idx =
                                        nested_sub_idx + crate::tui::interactive::LINK_OFFSET + i;
                                    Some((ElementId::new(block_idx, Some(sub_idx)), text.as_str()))
                                });
                                link_regions_by_style(first, line, links, theme, &mut regions);
                            }
                        }
                    }
                }
            }
            ContentBlock::HorizontalRule => {
                let width = available_width.map(|w| w as usize).unwrap_or(60).max(1);
                lines.push(Line::from(vec![Span::styled(
                    "─".repeat(width),
                    Style::default().fg(theme.border_unfocused),
                )]));
            }
            _ => lines.extend(render_block_to_lines(
                block,
                highlighter,
                theme,
                available_width,
                fences,
            )),
        }

        // Add blank line after most blocks for spacing
        lines.push(Line::from(""));
    }

    Rendered {
        lines,
        block_lines,
        regions,
        headings,
        marker_style: Some(theme.marker_style()),
    }
}

/// Apply search highlighting to rendered text while preserving original span styles.
/// This function overlays search highlight styles on top of existing styling (links, bold, etc.)
fn apply_search_highlighting(
    text: Text<'static>,
    query: &str,
    current_match_idx: Option<usize>,
    total_matches: usize,
    theme: &Theme,
) -> Text<'static> {
    if query.is_empty() {
        return text;
    }

    let mut new_lines = Vec::new();
    let mut match_counter = 0usize;

    for line in text.lines.into_iter() {
        // Build span index: (byte_start, byte_end, span_index)
        let mut span_ranges: Vec<(usize, usize, usize)> = Vec::new();
        let mut byte_pos = 0;
        for (idx, span) in line.spans.iter().enumerate() {
            let span_len = span.content.len();
            span_ranges.push((byte_pos, byte_pos + span_len, idx));
            byte_pos += span_len;
        }

        // Join all spans to get the full line text for searching
        let full_text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();

        // Find all occurrences of the query in this line (non-overlapping)
        let matches_in_line = util::find_ignore_case(&full_text, query);

        if matches_in_line.is_empty() {
            // No matches in this line - keep original
            new_lines.push(line);
        } else {
            // Rebuild line with highlighted matches while preserving original styles
            let mut new_spans: Vec<Span<'static>> = Vec::new();

            // Process each original span and split it at match boundaries
            for (span_start, span_end, span_idx) in &span_ranges {
                let original_span = &line.spans[*span_idx];
                let original_style = original_span.style;
                let span_text = original_span.content.as_ref();

                // Find which matches overlap with this span
                let mut current_pos = 0; // position within the span

                for (match_start, match_end) in &matches_in_line {
                    // Skip matches that are entirely before this span
                    if *match_end <= *span_start {
                        continue;
                    }
                    // Stop if match is entirely after this span
                    if *match_start >= *span_end {
                        break;
                    }

                    let is_current = total_matches > 0 && current_match_idx == Some(match_counter);

                    // Calculate positions relative to span
                    let rel_match_start = match_start.saturating_sub(*span_start);
                    let rel_match_end = (*match_end).min(*span_end) - *span_start;

                    // Add text before the match (with original style)
                    if current_pos < rel_match_start
                        && let Some(before_text) =
                            safe_slice(span_text, current_pos, rel_match_start)
                        && !before_text.is_empty()
                    {
                        new_spans.push(Span::styled(before_text.to_string(), original_style));
                    }

                    // Add the matched portion (with search highlight style)
                    let highlight_style = if is_current {
                        theme.search_current_style()
                    } else {
                        theme.search_match_style()
                    };

                    let actual_start = rel_match_start.max(current_pos);
                    if let Some(match_text) = safe_slice(span_text, actual_start, rel_match_end)
                        && !match_text.is_empty()
                    {
                        new_spans.push(Span::styled(match_text.to_string(), highlight_style));
                    }

                    current_pos = rel_match_end;

                    // Only increment counter when we finish the match (match_end <= span_end)
                    if *match_end <= *span_end {
                        match_counter += 1;
                    }
                }

                // Add remaining text after all matches in this span (with original style)
                if current_pos < span_text.len()
                    && let Some(after_text) = safe_slice(span_text, current_pos, span_text.len())
                    && !after_text.is_empty()
                {
                    new_spans.push(Span::styled(after_text.to_string(), original_style));
                }
            }

            new_lines.push(Line::from(new_spans));
        }
    }

    Text::from(new_lines)
}

/// Safely slice a string at byte boundaries, returning None if boundaries are invalid
fn safe_slice(s: &str, start: usize, end: usize) -> Option<&str> {
    if start > end || end > s.len() {
        return None;
    }
    if !s.is_char_boundary(start) || !s.is_char_boundary(end) {
        return None;
    }
    Some(&s[start..end])
}

/// A recognized GFM alert / Obsidian callout marker like `[!NOTE]` or
/// `[!warning] Custom title` at the start of a blockquote.
struct CalloutMarker {
    kind: String,
    title: String,
}

/// Parse the first line of a blockquote for a callout marker.
fn parse_callout_marker(first_line: &str) -> Option<CalloutMarker> {
    let trimmed = first_line.trim();
    let rest = trimmed.strip_prefix("[!")?;
    let end = rest.find(']')?;
    let kind_raw = &rest[..end];
    if kind_raw.is_empty()
        || !kind_raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }

    // Obsidian fold markers (`[!note]+` / `[!note]-`) and optional title
    let mut after = rest[end + 1..].trim_start();
    if let Some(stripped) = after.strip_prefix(['+', '-']) {
        after = stripped.trim_start();
    }

    let title = if after.is_empty() {
        // Title-case the kind: NOTE -> Note
        let lower = kind_raw.to_ascii_lowercase();
        let mut chars = lower.chars();
        let c = chars.next()?;
        c.to_uppercase().collect::<String>() + chars.as_str()
    } else {
        after.to_string()
    };

    Some(CalloutMarker {
        kind: kind_raw.to_ascii_uppercase(),
        title,
    })
}

/// Icon and accent color for a callout kind (GFM alerts + common Obsidian
/// callout kinds; unknown kinds get a neutral default).
fn callout_decoration(kind: &str, theme: &Theme) -> (&'static str, Color) {
    match kind {
        "NOTE" | "INFO" => ("ℹ", theme.link_fg),
        "TIP" | "HINT" | "SUCCESS" | "CHECK" | "DONE" => ("💡", theme.heading_3),
        "IMPORTANT" => ("❗", theme.heading_1),
        "WARNING" | "ATTENTION" => ("⚠", theme.warning_fg),
        "CAUTION" | "DANGER" | "ERROR" | "BUG" | "FAILURE" | "FAIL" => ("🛑", theme.warning_fg),
        "QUESTION" | "FAQ" | "HELP" => ("❓", theme.heading_4),
        "EXAMPLE" => ("✏", theme.heading_5),
        "QUOTE" | "CITE" => ("❝", theme.blockquote_fg),
        "TODO" => ("☐", theme.heading_2),
        "ABSTRACT" | "SUMMARY" | "TLDR" => ("📋", theme.heading_2),
        _ => ("❯", theme.link_fg),
    }
}

/// How many rows `render_callout_lines` draws for `content`, or `None` when
/// `content` is not a callout.
///
/// A callout is rendered from the blockquote's raw `content`, one row per
/// line, and its nested blocks are never rendered separately. Anything that
/// needs to predict the height of a blockquote has to ask here rather than
/// counting nested blocks, or it will disagree with what is drawn and the
/// viewport will scroll to the wrong offset.
pub(crate) fn rendered_callout_line_count(content: &str) -> Option<usize> {
    parse_callout_marker(content.lines().next()?)?;
    Some(content.lines().count())
}

/// Render a blockquote as a styled callout if its first line carries a
/// callout marker. Returns None when the blockquote is not a callout.
fn render_callout_lines(content: &str, theme: &Theme) -> Option<Vec<Line<'static>>> {
    let mut content_lines = content.lines();
    let marker = parse_callout_marker(content_lines.next()?)?;
    let (icon, accent) = callout_decoration(&marker.kind, theme);

    let bar = || Span::styled("▌ ", Style::default().fg(accent));
    let mut lines = vec![Line::from(vec![
        bar(),
        Span::styled(
            format!("{} {}", icon, marker.title),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ),
    ])];

    // A fenced block reaches us as raw text, so its rows must not go through
    // the inline formatter: that reads the three backticks as inline-code
    // delimiters, swallowing the fence and leaving a bare styled word where
    // the opening row was. Inside a fence the text is code, so it is emitted
    // verbatim.
    let mut in_fence = false;
    for line in content_lines {
        let mut spans = vec![bar()];
        let is_fence = line.trim_start().starts_with("```");
        if is_fence || in_fence {
            spans.push(Span::styled(line.to_string(), theme.inline_code_style()));
        } else {
            spans.extend(format_inline_markdown(line, theme));
        }
        if is_fence {
            in_fence = !in_fence;
        }
        lines.push(Line::from(spans));
    }

    Some(lines)
}

/// Paint `bg` across every line, padding each out to `width` so the block
/// reads as one rectangle rather than a ragged right edge.
///
/// Spans that already carry a background are left alone: that is how the
/// selection indicator keeps its own highlight.
fn fill_block_background(lines: &mut [Line<'static>], bg: Color, width: usize) {
    use unicode_width::UnicodeWidthStr;

    for line in lines.iter_mut() {
        let mut used = 0usize;
        for span in &mut line.spans {
            if span.style.bg.is_none() {
                span.style = span.style.bg(bg);
            }
            used += UnicodeWidthStr::width(span.content.as_ref());
        }
        if used < width {
            line.spans.push(Span::styled(
                " ".repeat(width - used),
                // Hidden, so the content view can tell this paint from the
                // code's own trailing spaces and leave it out of a copy.
                Style::default().bg(bg).add_modifier(Modifier::HIDDEN),
            ));
        }
    }
}

/// Render a fenced code block: optional opening fence, highlighted body,
/// optional closing fence.
///
/// Shared by the top-level renderer and the nested-block renderer so a code
/// block inside a callout or `<details>` is styled the same as one at the top
/// level. `selected` draws the block-selection indicator on the first row; the
/// nested renderer has no notion of selection and passes `false`.
fn render_code_block(
    language: Option<&str>,
    content: &str,
    highlighter: &SyntaxHighlighter,
    theme: &Theme,
    selected: bool,
    fences: CodeFences,
    available_width: Option<u16>,
) -> Vec<Line<'static>> {
    if language == Some("math") {
        let width = available_width.map(usize::from).unwrap_or_default();
        let (rows, axis) = crate::tui::math::display(
            content,
            available_width.map_or(usize::MAX, |w| usize::from(w.saturating_sub(2))),
        );
        let widest = rows
            .iter()
            .map(|s| Line::from(s.as_str()).width())
            .max()
            .unwrap_or(0);
        let indent = (width.saturating_sub(widest) / 2).max(2.min(width.saturating_sub(widest)));
        return rows
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                let mut line = Line::default();
                if selected && i == axis && width >= 2 {
                    line.push_span(Span::styled("→ ", theme.marker_style()));
                }
                line.push_span(" ".repeat(indent.saturating_sub(line.width())));
                line.push_span(Span::styled(
                    row,
                    theme.content_style().fg(theme.inline_code_fg),
                ));
                line
            })
            .collect();
    }
    let lang_str = language.unwrap_or("");
    let mut lines = Vec::new();

    // Opening row. `Full` reproduces the source fence; `Label` keeps only a dim
    // language name; `None` drops it. The label sits on its own row either way,
    // so a mouse selection of the code does not drag the language in with it.
    match fences {
        CodeFences::Full => {
            // `mut` is only needed when the mermaid hint below is compiled in.
            #[allow(unused_mut)]
            let mut fence_spans = vec![Span::styled(
                format!("```{}", lang_str),
                theme.code_fence_style(),
            )];

            #[cfg(not(all(feature = "mermaid", unix)))]
            if lang_str == "mermaid" {
                fence_spans.push(Span::styled(
                    " (enable 'mermaid' feature to render)",
                    Style::default().fg(theme.help_desc_fg),
                ));
            }

            lines.push(Line::from(fence_spans));
        }
        CodeFences::Label if !lang_str.is_empty() => {
            // `mut` is only needed when the mermaid hint below is compiled in.
            #[allow(unused_mut)]
            let mut label_spans = vec![Span::styled(
                lang_str.to_string(),
                theme.code_fence_style().add_modifier(Modifier::DIM),
            )];

            #[cfg(not(all(feature = "mermaid", unix)))]
            if lang_str == "mermaid" {
                label_spans.push(Span::styled(
                    " (enable 'mermaid' feature to render)",
                    Style::default().fg(theme.help_desc_fg),
                ));
            }

            lines.push(Line::from(label_spans));
        }
        CodeFences::Label | CodeFences::None => {}
    }

    lines.extend(highlighter.highlight_code(content, lang_str));

    // Closing row only exists for `Full`. `Label` deliberately leaves the block
    // open at the bottom so short blocks are not boxed in on every side.
    if matches!(fences, CodeFences::Full) {
        lines.push(Line::from(vec![Span::styled(
            "```".to_string(),
            theme.code_fence_style(),
        )]));
    }

    // Added before the fill so its width counts toward the first row's total.
    // Appending it afterwards pushed that row past the block width, and with
    // wrapping on that overflow became a stray sliver row under the fence.
    // `fill_block_background` leaves spans that already carry a background
    // alone, so the indicator keeps its own colors either way.
    if selected && let Some(first) = lines.first_mut() {
        first
            .spans
            .insert(0, Span::styled("→ ", theme.marker_style()));
    }

    if let Some(bg) = highlighter.code_block_bg() {
        let width = available_width.map(usize::from).unwrap_or(0);
        fill_block_background(&mut lines, bg, width);
    }

    lines
}

fn render_block_to_lines(
    block: &ContentBlock,
    highlighter: &SyntaxHighlighter,
    theme: &Theme,
    available_width: Option<u16>,
    fences: CodeFences,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    match block {
        ContentBlock::Heading {
            level,
            content,
            inline,
            ..
        } => {
            // Render heading with appropriate styling
            let mut formatted = if !inline.is_empty() {
                render_inline_elements(inline, theme, None)
            } else {
                format_inline_markdown(content, theme)
            };

            // Apply heading style to all spans
            let heading_style = Style::default()
                .fg(theme.heading_color(*level))
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED);

            for span in &mut formatted {
                span.style = heading_style;
            }

            lines.push(Line::from(formatted));
        }
        ContentBlock::Paragraph { content, inline } => {
            let formatted = if !inline.is_empty() {
                render_inline_elements(inline, theme, None)
            } else {
                format_inline_markdown(content, theme)
            };
            lines.push(Line::from(formatted));
        }
        ContentBlock::Code {
            language, content, ..
        } => {
            lines.extend(render_code_block(
                language.as_deref(),
                content,
                highlighter,
                theme,
                false,
                fences,
                available_width,
            ));
        }
        ContentBlock::Details {
            summary,
            blocks: nested,
            ..
        } => {
            // Render details with collapsed indicator
            let mut summary_spans =
                vec![Span::styled("▶ ", Style::default().fg(theme.list_bullet))];

            // Parse and render inline HTML in summary (e.g., <strong>Navigation</strong>)
            let summary_elements = parse_inline_html(summary);
            let rendered_summary = render_inline_elements(&summary_elements, theme, None);
            summary_spans.extend(rendered_summary);

            lines.push(Line::from(summary_spans));

            // Render nested content (indented)
            for nested_block in nested {
                // Reduce width by indent (2 spaces)
                let nested_width = available_width.map(|w| w.saturating_sub(2));
                let nested_lines =
                    render_block_to_lines(nested_block, highlighter, theme, nested_width, fences);
                for nested_line in nested_lines {
                    let mut spans = vec![Span::raw("  ")];
                    spans.extend(nested_line.spans);
                    lines.push(Line::from(spans));
                }
            }
        }
        ContentBlock::Table {
            headers,
            alignments,
            rows,
        } => {
            let (table_lines, _) =
                document_table(headers, alignments, rows, theme, available_width, false);
            lines.extend(table_lines);
        }
        ContentBlock::List {
            ordered,
            items,
            start,
        } => {
            for (i, item) in items.iter().enumerate() {
                let marker = match item.checked {
                    Some(true) => "☑ ".to_string(),
                    Some(false) => "☐ ".to_string(),
                    None if *ordered => format!("{}. ", start.unwrap_or(1) + i as u64),
                    None => "• ".to_string(),
                };

                // Render the item's own content; its nested blocks follow.
                let own = crate::parser::content::own_inline(item);
                let item_spans = if !own.is_empty() {
                    render_inline_elements(own, theme, None)
                } else {
                    format_inline_markdown(&item.content, theme)
                };

                let mut line_spans =
                    vec![Span::styled(marker, Style::default().fg(theme.list_bullet))];
                line_spans.extend(item_spans);
                lines.push(Line::from(line_spans));

                // Render nested blocks (indented)
                for nested in &item.blocks {
                    // Reduce width by indent (2 spaces)
                    let nested_width = available_width.map(|w| w.saturating_sub(2));
                    let nested_lines =
                        render_block_to_lines(nested, highlighter, theme, nested_width, fences);
                    for nested_line in nested_lines {
                        let mut spans = vec![Span::raw("  ")];
                        spans.extend(nested_line.spans);
                        lines.push(Line::from(spans));
                    }
                }
            }
        }
        ContentBlock::Blockquote { content, blocks } => {
            // GFM alerts / Obsidian callouts: > [!NOTE], > [!warning] …
            if let Some(callout_lines) = render_callout_lines(content, theme) {
                lines.extend(callout_lines);
                return lines;
            }
            // The quote's text is its blocks, so it is drawn from them, or
            // from its raw content when the parser gave none. Both were
            // drawn, so a quote in a list item or a `<details>` block
            // showed its text twice, and what followed sat a row low.
            if blocks.is_empty() {
                for line in content.lines() {
                    let mut quote_spans = vec![Span::styled(
                        "│ ",
                        Style::default().fg(theme.blockquote_border),
                    )];
                    quote_spans.extend(format_inline_markdown(line, theme));
                    lines.push(Line::from(quote_spans));
                }
            }

            // Render nested blocks
            for nested in blocks {
                // Reduce width by blockquote prefix (2 chars)
                let nested_width = available_width.map(|w| w.saturating_sub(2));
                let nested_lines =
                    render_block_to_lines(nested, highlighter, theme, nested_width, fences);
                for nested_line in nested_lines {
                    let mut spans = vec![Span::styled(
                        "│ ",
                        Style::default().fg(theme.blockquote_border),
                    )];
                    spans.extend(nested_line.spans);
                    lines.push(Line::from(spans));
                }
            }
        }
        ContentBlock::Image { alt, src, .. } => {
            let image_spans = vec![
                Span::styled("🖼 ", Style::default().fg(theme.link_fg)),
                Span::styled(
                    format!("{} ({})", alt, src),
                    Style::default()
                        .fg(theme.link_fg)
                        .add_modifier(Modifier::ITALIC),
                ),
            ];
            lines.push(Line::from(image_spans));
        }
        ContentBlock::HorizontalRule => {
            let width = available_width.map(|w| w as usize).unwrap_or(40).max(1);
            lines.push(Line::from(vec![Span::styled(
                "─".repeat(width),
                Style::default().fg(theme.border_unfocused),
            )]));
        }
        ContentBlock::FootnoteDefinition { label, blocks } => {
            lines.push(Line::from(Span::styled(
                format!("[^{label}]:"),
                theme.bold_style(),
            )));
            for nested in blocks {
                lines.extend(render_block_to_lines(
                    nested,
                    highlighter,
                    theme,
                    available_width,
                    fences,
                ));
            }
        }
        _ => lines.extend(
            block
                .to_plain_text()
                .lines()
                .map(|line| Line::from(line.to_owned())),
        ),
    }

    lines
}

/// The spans of text inside another block, where no image is given rows to
/// be drawn in: each is named by its alt text.
fn render_inline_elements(
    elements: &[InlineElement],
    theme: &Theme,
    selected_inline_idx: Option<usize>,
) -> Vec<Span<'static>> {
    inline_spans(elements, theme, selected_inline_idx, &Pictures::default()).0
}

/// The spans `elements` are drawn as, and for each link, and each image
/// that is named because it is not drawn, its index in `elements` and the
/// span holding its text.
fn inline_spans(
    elements: &[InlineElement],
    theme: &Theme,
    selected_inline_idx: Option<usize>,
    pictures: &Pictures,
) -> (Vec<Span<'static>>, Vec<(usize, usize)>) {
    let mut spans = Vec::new();
    let mut links = Vec::new();

    for (idx, element) in elements.iter().enumerate() {
        let is_selected = selected_inline_idx == Some(idx);

        match element {
            InlineElement::Text { value } => {
                spans.push(Span::styled(value.clone(), theme.text_style()));
            }
            InlineElement::Strong { value } => {
                spans.push(Span::styled(value.clone(), theme.bold_style()));
            }
            InlineElement::Emphasis { value } => {
                spans.push(Span::styled(value.clone(), theme.italic_style()));
            }
            InlineElement::Code { value } => {
                spans.push(Span::styled(value.clone(), theme.inline_code_style()));
            }
            InlineElement::Link { text, .. } => {
                if is_selected {
                    // Add selection indicator before selected link (with background for visibility)
                    spans.push(Span::styled("▸ ", theme.marker_style()));
                }
                let style = if is_selected {
                    // Highlighted selected link - matches table cell selection style
                    theme
                        .selected_link_style()
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                } else {
                    theme.link_style()
                };
                links.push((idx, spans.len()));
                spans.push(Span::styled(text.clone(), style));
            }
            InlineElement::Strikethrough { value } => {
                spans.push(Span::styled(
                    value.clone(),
                    Style::default()
                        .fg(theme.blockquote_fg)
                        .add_modifier(Modifier::CROSSED_OUT),
                ));
            }
            InlineElement::FootnoteReference { label } => {
                spans.push(Span::styled(format!("[^{label}]"), theme.bold_style()));
            }
            InlineElement::InlineFootnote { content, .. } => {
                spans.push(Span::styled(format!("^[{content}]"), theme.text_style()));
            }
            // An image that is drawn is drawn in rows of its own, under
            // the text, and leaves nothing in it.
            InlineElement::Image { src, .. } if pictures.shows(src) => {}
            // One that is not is named, as an image block is. It was left
            // out all the same, so a paragraph that was only a badge was
            // an empty line.
            InlineElement::Image { alt, .. } => {
                // turbovault emits a linked image and its enclosing link as
                // siblings. Keep the icon as the image target and let the
                // link draw the shared label with its own style and target.
                let name = if alt.is_empty() {
                    "image"
                } else if matches!(
                    elements.get(idx + 1),
                    Some(InlineElement::Link { text, .. }) if text == alt
                ) {
                    ""
                } else {
                    alt
                };
                links.push((idx, spans.len()));
                spans.push(Span::styled(
                    format!("🖼 {name}"),
                    Style::default()
                        .fg(theme.link_fg)
                        .add_modifier(Modifier::ITALIC),
                ));
            }
            _ => spans.push(Span::styled(
                element.to_plain_text().to_owned(),
                theme.text_style(),
            )),
        }
    }

    if spans.is_empty() {
        spans.push(Span::raw(""));
    }

    (spans, links)
}

pub(crate) fn format_inline_markdown<'a>(text: &str, theme: &Theme) -> Vec<Span<'a>> {
    let mut spans = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // Check for markdown link [text](url)
        if chars[i] == '[' {
            // Look for the closing ] and opening (
            let mut j = i + 1;
            let mut link_text = String::new();
            while j < chars.len() && chars[j] != ']' {
                link_text.push(chars[j]);
                j += 1;
            }
            // Check if followed by (url)
            if j + 1 < chars.len() && chars[j] == ']' && chars[j + 1] == '(' {
                let mut k = j + 2;
                let mut url = String::new();
                while k < chars.len() && chars[k] != ')' {
                    url.push(chars[k]);
                    k += 1;
                }
                if k < chars.len() && chars[k] == ')' {
                    // Valid link found
                    if !current.is_empty() {
                        spans.push(Span::raw(current.clone()));
                        current.clear();
                    }
                    // Render link text with link styling
                    spans.push(Span::styled(link_text, theme.link_style()));
                    i = k + 1; // Move past the closing )
                    continue;
                }
            }
            // Not a valid link, treat [ as regular character
            current.push(chars[i]);
            i += 1;
        }
        // Check for inline code `code`
        else if chars[i] == '`' {
            if !current.is_empty() {
                spans.push(Span::raw(current.clone()));
                current.clear();
            }
            i += 1;
            let mut code = String::new();
            while i < chars.len() && chars[i] != '`' {
                code.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1; // Skip closing `
            }
            spans.push(Span::styled(code, theme.inline_code_style()));
        }
        // Check for bold **text**
        else if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if !current.is_empty() {
                spans.push(Span::raw(current.clone()));
                current.clear();
            }
            i += 2;
            let mut bold_text = String::new();
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '*') {
                bold_text.push(chars[i]);
                i += 1;
            }
            if i + 1 < chars.len() {
                i += 2; // Skip closing **
            }
            spans.push(Span::styled(bold_text, theme.bold_style()));
        }
        // Check for italic *text*
        else if chars[i] == '*' {
            if !current.is_empty() {
                spans.push(Span::raw(current.clone()));
                current.clear();
            }
            i += 1;
            let mut italic_text = String::new();
            while i < chars.len() && chars[i] != '*' {
                italic_text.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1; // Skip closing *
            }
            spans.push(Span::styled(italic_text, theme.italic_style()));
        } else {
            current.push(chars[i]);
            i += 1;
        }
    }

    if !current.is_empty() {
        spans.push(Span::styled(current, theme.text_style()));
    }

    if spans.is_empty() {
        spans.push(Span::styled(text.to_string(), theme.text_style()));
    }

    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- code block fences and background ----------

    use crate::tui::syntax::CodeBlockBackground;
    use crate::tui::terminal_compat::ColorMode;

    fn code_lines(fences: CodeFences, bg: CodeBlockBackground, lang: Option<&str>) -> Vec<String> {
        let hl = SyntaxHighlighter::new("base16-ocean.dark", None, bg, ColorMode::Rgb);
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        render_code_block(lang, "let x = 1;\n", &hl, &theme, false, fences, Some(30))
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn code_fences_full_keeps_both_rows() {
        let lines = code_lines(CodeFences::Full, CodeBlockBackground::Off, Some("rust"));
        assert_eq!(lines, vec!["```rust", "let x = 1;", "```"]);
    }

    #[test]
    fn code_fences_label_replaces_opening_row_and_drops_closing() {
        // The language stays visible on its own row, but the block is not
        // closed off underneath.
        let lines = code_lines(CodeFences::Label, CodeBlockBackground::Off, Some("rust"));
        assert_eq!(lines, vec!["rust", "let x = 1;"]);
    }

    #[test]
    fn code_fences_label_omits_the_row_entirely_without_a_language() {
        // No language means no label worth showing, so no blank row either.
        let lines = code_lines(CodeFences::Label, CodeBlockBackground::Off, None);
        assert_eq!(lines, vec!["let x = 1;"]);
    }

    #[test]
    fn code_fences_none_drops_both_rows() {
        let lines = code_lines(CodeFences::None, CodeBlockBackground::Off, Some("rust"));
        assert_eq!(lines, vec!["let x = 1;"]);
    }

    #[test]
    fn code_block_background_pads_every_row_to_a_rectangle() {
        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::FromTheme,
            ColorMode::Rgb,
        );
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let lines = render_code_block(
            Some("rust"),
            "let x = 1;\nlet yy = 22;\n",
            &hl,
            &theme,
            false,
            CodeFences::Full,
            Some(30),
        );

        for line in &lines {
            let width: usize = line
                .spans
                .iter()
                .map(|s| unicode_width::UnicodeWidthStr::width(s.content.as_ref()))
                .sum();
            assert_eq!(width, 30, "row not padded to the block width: {line:?}");
            for span in &line.spans {
                assert!(span.style.bg.is_some(), "unpainted span: {span:?}");
            }
        }
    }

    #[test]
    fn code_block_background_off_leaves_rows_unpainted_and_unpadded() {
        let lines = {
            let hl = SyntaxHighlighter::new(
                "base16-ocean.dark",
                None,
                CodeBlockBackground::Off,
                ColorMode::Rgb,
            );
            let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
            render_code_block(
                Some("rust"),
                "let x = 1;\n",
                &hl,
                &theme,
                false,
                CodeFences::Full,
                Some(30),
            )
        };
        for line in &lines {
            for span in &line.spans {
                assert!(span.style.bg.is_none(), "unexpected background: {span:?}");
            }
        }
    }

    #[test]
    fn code_block_background_explicit_color_overrides_the_theme() {
        let want = Color::Rgb(40, 40, 50);
        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::Color(want),
            ColorMode::Rgb,
        );
        assert_eq!(hl.code_block_bg(), Some(want));
    }

    #[test]
    fn code_block_background_defaults_to_the_code_theme() {
        // base16-ocean.dark defines a background; it should be used rather than
        // left unpainted.
        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::FromTheme,
            ColorMode::Rgb,
        );
        assert!(hl.code_block_bg().is_some());
    }

    #[test]
    fn selection_indicator_keeps_its_own_colors_over_the_block_background() {
        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::FromTheme,
            ColorMode::Rgb,
        );
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let lines = render_code_block(
            Some("rust"),
            "let x = 1;\n",
            &hl,
            &theme,
            true,
            CodeFences::Full,
            Some(30),
        );
        let first = &lines[0].spans[0];
        assert_eq!(first.content.as_ref(), "→ ");
        assert_eq!(first.style.bg, Some(theme.selection_indicator_bg));
    }

    #[test]
    fn selected_code_block_rows_stay_within_the_block_width() {
        // The indicator has to fit inside the block width, not extend past it.
        // With wrapping on, a row 2 cells too wide sheds its trailing padding
        // onto a stray sliver row underneath.
        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::FromTheme,
            ColorMode::Rgb,
        );
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let width: u16 = 30;

        for selected in [false, true] {
            let lines = render_code_block(
                Some("rust"),
                "let x = 1;\n",
                &hl,
                &theme,
                selected,
                CodeFences::Full,
                Some(width),
            );
            let logical = lines.len();
            for line in &lines {
                let row: usize = line
                    .spans
                    .iter()
                    .map(|s| unicode_width::UnicodeWidthStr::width(s.content.as_ref()))
                    .sum();
                assert_eq!(row, usize::from(width), "selected={selected}: {line:?}");
            }
            // The rows the content pane wraps these lines into.
            let rendered = ContentView::new(lines, width).rows.len();
            assert_eq!(rendered, logical, "selected={selected}: block wrapped");
        }
    }

    #[test]
    fn indexed256_quantizes_the_background_and_every_token_color() {
        // Syntect themes are always 24-bit. On a 256-color terminal both the
        // block background and the token foregrounds have to be quantized, or
        // code is the only part of the UI still emitting truecolor.
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);

        let rgb = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::FromTheme,
            ColorMode::Rgb,
        );
        assert!(matches!(rgb.code_block_bg(), Some(Color::Rgb(..))));

        let indexed = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::FromTheme,
            ColorMode::Indexed256,
        );
        assert!(
            matches!(indexed.code_block_bg(), Some(Color::Indexed(_))),
            "background not quantized: {:?}",
            indexed.code_block_bg()
        );

        for line in render_code_block(
            Some("rust"),
            "let x = 1;\n",
            &indexed,
            &theme,
            false,
            CodeFences::None,
            Some(30),
        ) {
            for span in &line.spans {
                for color in [span.style.fg, span.style.bg].into_iter().flatten() {
                    assert!(
                        !matches!(color, Color::Rgb(..)),
                        "truecolor leaked in Indexed256: {color:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn highlighted_lines_carry_no_line_endings() {
        // unicode-width counts '\n' as one cell, so a newline left inside a
        // span makes a code row measure one wider than it draws. The padding
        // that squares the background off is then one short, and every code
        // row renders a cell narrower than the fence rows around it.
        use unicode_width::UnicodeWidthStr;

        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::Color(Color::Rgb(40, 40, 50)),
            ColorMode::Rgb,
        );
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let width: u16 = 30;

        for line in render_code_block(
            Some("rust"),
            "let x = 1;\nlet yy = 22;\n",
            &hl,
            &theme,
            false,
            CodeFences::Full,
            Some(width),
        ) {
            for span in &line.spans {
                assert!(
                    !span.content.contains(['\n', '\r']),
                    "line ending inside a span: {span:?}"
                );
            }
            let drawn: usize = line
                .spans
                .iter()
                .map(|s| UnicodeWidthStr::width(s.content.as_ref()))
                .sum();
            assert_eq!(drawn, usize::from(width), "ragged row: {line:?}");
        }
    }

    #[test]
    fn callout_marker_basic_kinds() {
        let m = parse_callout_marker("[!NOTE]").unwrap();
        assert_eq!(m.kind, "NOTE");
        assert_eq!(m.title, "Note");

        let m = parse_callout_marker("[!warning]").unwrap();
        assert_eq!(m.kind, "WARNING");
        assert_eq!(m.title, "Warning");
    }

    #[test]
    fn callout_marker_custom_title_and_fold() {
        let m = parse_callout_marker("[!tip] Read this first").unwrap();
        assert_eq!(m.kind, "TIP");
        assert_eq!(m.title, "Read this first");

        let m = parse_callout_marker("[!note]- Folded title").unwrap();
        assert_eq!(m.kind, "NOTE");
        assert_eq!(m.title, "Folded title");
    }

    #[test]
    fn callout_marker_rejects_non_markers() {
        assert!(parse_callout_marker("plain quote").is_none());
        assert!(parse_callout_marker("[!]").is_none());
        assert!(parse_callout_marker("[! has space]").is_none());
        assert!(parse_callout_marker("[note]").is_none());
    }

    #[test]
    fn callout_render_produces_header_and_body() {
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let lines = render_callout_lines("[!NOTE]\nbody text", &theme).unwrap();
        assert_eq!(lines.len(), 2);
        let header: String = lines[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(header.contains("Note"));
        let body: String = lines[1].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(body.contains("body text"));
    }

    #[test]
    fn non_callout_blockquote_is_untouched() {
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        assert!(render_callout_lines("just a quote", &theme).is_none());
    }

    /// Feeds real parser output rather than a hand-written string. The
    /// hand-written tests above passed throughout the period when every
    /// multi-line callout rendered its whole body inside the title, because
    /// the parser was joining the lines before we ever saw them.
    #[test]
    fn a_parsed_multi_line_callout_keeps_its_body_out_of_the_title() {
        use crate::parser::content::parse_content;
        use crate::parser::output::Block;

        let blocks = parse_content("> [!NOTE] Heads up\n> Some text.\n> More text.\n", 1);
        let Some(Block::Blockquote { content, .. }) = blocks.first() else {
            panic!("expected a blockquote, got {:?}", blocks);
        };

        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let lines = render_callout_lines(content, &theme).unwrap();
        let row =
            |i: usize| -> String { lines[i].spans.iter().map(|s| s.content.as_ref()).collect() };

        assert_eq!(lines.len(), 3, "header plus one row per body line");
        assert!(row(0).contains("Heads up"));
        assert!(
            !row(0).contains("Some text."),
            "body leaked into the title: {:?}",
            row(0)
        );
        assert!(row(1).contains("Some text."));
        assert!(row(2).contains("More text."));
    }

    /// `rendered_callout_line_count` is what the interactive line counter
    /// trusts to predict a callout's height. If it ever drifts from what the
    /// renderer emits, the viewport scrolls to the wrong offset, so pin the
    /// two together rather than trusting them to stay in step.
    #[test]
    fn rendered_callout_line_count_matches_the_rows_drawn() {
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        for content in [
            "[!NOTE] Hi",
            "[!NOTE] Hi\nText.",
            "[!NOTE] Hi\nText.\n\n```rust\nfn main() {}\n```",
            "[!warning]- Folded\nbody\nmore body",
        ] {
            let drawn = render_callout_lines(content, &theme).unwrap().len();
            assert_eq!(
                rendered_callout_line_count(content),
                Some(drawn),
                "predicted height disagrees with the render of {:?}",
                content
            );
        }
    }

    #[test]
    fn rendered_callout_line_count_declines_a_plain_quote() {
        assert_eq!(rendered_callout_line_count("just a quote"), None);
        assert_eq!(rendered_callout_line_count(""), None);
    }

    /// The inline formatter reads three backticks as an inline-code
    /// delimiter, so running a fence row through it swallows the fence and
    /// leaves a bare styled `rust` where ```` ```rust ```` was written.
    #[test]
    fn a_fence_inside_a_callout_survives_the_inline_formatter() {
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let lines = render_callout_lines("[!NOTE] Hi\nText.\n\n```rust\nfn main() {}\n```", &theme)
            .unwrap();
        let row =
            |i: usize| -> String { lines[i].spans.iter().map(|s| s.content.as_ref()).collect() };

        assert_eq!(lines.len(), 6);
        assert!(
            row(3).contains("```rust"),
            "opening fence lost: {:?}",
            row(3)
        );
        assert!(row(4).contains("fn main() {}"));
        assert!(row(5).contains("```"), "closing fence lost: {:?}", row(5));
    }

    /// Text after a closing fence is prose again, not code.
    #[test]
    fn a_callout_leaves_the_fence_when_it_closes() {
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let lines =
            render_callout_lines("[!NOTE] Hi\n```\ncode\n```\nafter `x` here", &theme).unwrap();
        assert_eq!(lines.len(), 5, "header, two fences, code, trailing prose");
        let after = &lines[4];
        assert!(
            after.spans.iter().any(|s| s.content.contains("after ")),
            "trailing prose was treated as code: {:?}",
            after
        );
        assert!(
            after.spans.iter().all(|s| !s.content.contains('`')),
            "inline code was not formatted after the fence closed: {:?}",
            after
        );
    }

    /// A fenced block inside a callout used to be emitted as a top-level
    /// sibling ahead of the quote, so it rendered above the callout header.
    #[test]
    fn a_fenced_block_inside_a_callout_stays_inside_it() {
        use crate::parser::content::parse_content;
        use crate::parser::output::Block;

        let blocks = parse_content(
            "> [!NOTE] Hi\n> Text.\n>\n> ```rust\n> fn main() {}\n> ```\n",
            1,
        );

        assert_eq!(blocks.len(), 1, "code escaped the quote: {:?}", blocks);
        let Some(Block::Blockquote { blocks: inner, .. }) = blocks.first() else {
            panic!("expected a blockquote, got {:?}", blocks);
        };
        assert!(
            inner.iter().any(|b| matches!(b, Block::Code { .. })),
            "code block is not inside the quote: {:?}",
            inner
        );
    }

    // ---------- the line counter against the renderer ----------

    /// Every construct, measured both ways.
    ///
    /// `index_elements` builds each element's line range from
    /// `count_block_lines`, and the viewport scrolls to those ranges. So the
    /// count has to equal the number of rows `render_markdown_enhanced`
    /// actually emits for the same document. Where it does not, selecting an
    /// element scrolls to the wrong place, and because the counter runs over
    /// the blocks in order, an error in one block displaces everything below
    /// it rather than just itself.
    ///
    /// Two bugs of exactly this kind have shipped: a callout holding a fenced
    /// block, and a list holding one. Both were invisible because nothing
    /// compared the two numbers.
    #[test]
    fn the_line_counter_agrees_with_the_renderer() {
        use crate::parser::content::parse_content;

        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::Off,
            ColorMode::Rgb,
        );
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);

        let cases = [
            "a paragraph\n",
            "See note[^a].\n\n[^a]: text\n",
            "# heading\n",
            "---\n",
            "```rust\nfn x() {}\n```\n",
            "| a | b |\n|---|---|\n| 1 | 2 |\n",
            "- a\n- b\n",
            "- outer\n  - inner\n",
            "1. one\n2. two\n",
            "- [ ] todo\n- [x] done\n",
            "> a plain quote\n",
            "> line one\n> line two\n",
            "> [!NOTE] callout\n",
            "> [!NOTE] callout\n> body\n",
            "> [!NOTE] callout\n> body\n>\n> ```rust\n> fn q() {}\n> ```\n",
            "- item\n\n  ```rust\n  code\n  ```\n",
            "1. step\n\n   ```bash\n   cmd\n   ```\n",
            "- item\n\n  | a |\n  |---|\n  | 1 |\n",
            "> - step\n>\n>   text\n",
            "> - step\n>\n> ```bash\n> cmd\n> ```\n",
            "- [ ] outer\n  - [x] inner\n    - [ ] deep\n- [x] second\n",
            "1. one\n   1. sub a\n   2. sub b\n2. two\n",
            "- a\n  - b\n\n  para under a\n",
            "> - q\n>   - qi\n",
            "- [Features](#f)\n  - [TUI](#t)\n  - [CLI](#c)\n",
            // No `<details>` here. Its height depends on whether it is
            // expanded, and the counter takes no state, so the two can only be
            // compared with an InteractiveState to agree on. `index_elements`
            // guards its own nested walk with `is_expanded`, so the live path
            // stays consistent.
            "![standalone](i.png)\n",
            "text with ![inline](i.png) image\n",
            "- item ![a](a.png)\n",
            "- one ![a](a.png)\n- two ![b](b.png)\n",
            "- plain\n- item ![a](a.png)\n",
            "- item\n\n  ![a](a.png)\n",
            "- item ![a](a.png)\n\n  ```rust\n  code\n  ```\n",
            "> - quoted ![a](a.png)\n",
            "> ![in a quote](a.png)\n",
            "```mermaid\ngraph TD\n  A --> B\n```\n",
            "- item\n\n  ```mermaid\n  graph TD\n    A --> B\n  ```\n",
            "# h\n\npara\n\n- list\n\n```rust\nfn x() {}\n```\n\n> quote\n",
        ];

        let mut wrong = Vec::new();
        for md in cases {
            // Measured through `index_elements`, because that is what builds
            // the line ranges the viewport scrolls to. `count_block_lines` is
            // only a part of it: a top-level list, paragraph or image is
            // measured by the indexer's own arms, so comparing against that
            // function instead would be checking one the live path never calls
            // for those blocks.
            //
            // Both with every picture drawn, which is given rows, and with
            // none, where an image is named on the line it is written in.
            let blocks = parse_content(md, 0);
            for pictures in [Pictures::all_of(&blocks), Pictures::default()] {
                let mut state = crate::tui::interactive::InteractiveState::new();
                state.index_elements(&blocks, &pictures);
                let counted = state.total_lines;
                let drawn = render_markdown_enhanced(
                    md,
                    &hl,
                    &theme,
                    None,
                    None,
                    Some(80),
                    &pictures,
                    CodeFences::Full,
                )
                .lines
                .len();
                if counted != drawn {
                    let pictures = if pictures.diagrams { "drawn" } else { "named" };
                    wrong.push(format!(
                        "  counted={counted:<3} drawn={drawn:<3} pictures {pictures}: {md:?}"
                    ));
                }
            }
        }

        assert!(
            wrong.is_empty(),
            "the counter and the renderer disagree, so scrolling mispositions:\n{}",
            wrong.join("\n")
        );
    }

    // ---------- nested lists ----------

    fn drawn_rows(md: &str, selected: Option<crate::tui::interactive::ElementId>) -> Vec<String> {
        let hl = SyntaxHighlighter::new(
            "base16-ocean.dark",
            None,
            CodeBlockBackground::Off,
            ColorMode::Rgb,
        );
        render_markdown_enhanced(
            md,
            &hl,
            &Theme::from_name(crate::tui::theme::ThemeName::OceanDark),
            selected,
            None,
            Some(80),
            &Pictures::default(),
            CodeFences::Full,
        )
        .lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect()
    }

    #[test]
    fn github_math_reaches_the_screen() {
        let md = r"Split <span>$</span>100 using $100/2$ or $`\sqrt{\$4}`$ and `$x^2$`.

**Energy**\
$$E=mc^2$$

```math
\begin{bmatrix}1&2\\3&4\end{bmatrix}
```

[Next](next.md)";
        let prepared = util::filter_content(md, false, false, false);
        let rows = drawn_rows(&prepared, Some(ElementId::new(2, None)));
        let visible: Vec<_> = rows.iter().filter(|r| !r.is_empty()).collect();
        assert_eq!(visible[0], "Split $100 using 100/2 or √$4 and $x^2$.");
        assert_eq!(visible[1], "Energy");
        assert!(visible[2].starts_with("→ ") && visible[2].ends_with("E=mc²"));
        assert!(visible[3].contains('⎡') && visible[4].contains('⎦'));
        assert!(visible[5].contains("Next"));
        let blocks = parse_content(&prepared, 0);
        assert!(matches!(&blocks[2], ContentBlock::Code {content,..} if content.trim()=="E=mc^2"));
        assert_eq!(
            crate::tui::interactive::count_single_block_lines(&blocks[3], &Pictures::default()),
            2
        );
    }

    #[test]
    fn footnote_labels_and_text_stay_visible() {
        assert_eq!(
            drawn_rows("See note[^a].\n\n[^a]: text\n", None),
            ["See note[^a].", "", "[^a]:", "text", ""]
        );
    }

    #[test]
    fn linked_badges_show_each_label_once() {
        let rows = drawn_rows(
            "[![Crates.io](crate.svg)](https://crates.io)\n\
             [![Rust CI](ci.svg)](https://example.org)\n\
             ![diagram](a.png)[details](b)",
            None,
        );
        let text = rows.join("\n");
        for label in ["Crates.io", "Rust CI", "diagram", "details"] {
            assert_eq!(text.matches(label).count(), 1, "{text}");
        }
        assert_eq!(text.matches('🖼').count(), 3);
    }

    /// Since turbovault-parser 2.2.0 a nested list is its own block in the
    /// item, and the item's inline run also carries everything nested in it.
    /// Drawing that whole run on the item's row printed `☐ outerinnerdeep`, so
    /// each row has to carry only its own text, and a nested task keeps its
    /// checkbox rather than becoming a bullet.
    /// A quote inside a list item was drawn from its raw content and then
    /// again from its blocks, so its text showed twice.
    #[test]
    fn a_quote_in_a_list_item_is_drawn_once() {
        let rows = drawn_rows("- item\n\n  > quoted words\n\nafter\n", None);
        let quoted = rows
            .iter()
            .filter(|row| row.contains("quoted words"))
            .count();
        assert_eq!(quoted, 1, "{rows:#?}");
    }

    #[test]
    fn a_nested_list_draws_each_item_on_its_own_row() {
        assert_eq!(
            drawn_rows(
                "- [ ] outer\n  - [x] inner\n    - [ ] deep\n- [x] second\n",
                None
            ),
            [
                "  ☐ outer",
                "     ☑ inner",
                "       ☐ deep",
                "  ☑ second",
                ""
            ]
        );
        assert_eq!(
            drawn_rows("1. one\n   1. sub a\n   2. sub b\n2. two\n", None),
            ["  1. one", "     1. sub a", "     2. sub b", "  2. two", ""]
        );
        assert_eq!(
            drawn_rows("3. three\n\n   7. sub a\n   8. sub b\n4. four\n", None),
            [
                "  3. three",
                "     7. sub a",
                "     8. sub b",
                "  4. four",
                ""
            ]
        );
        assert_eq!(
            drawn_rows("- a\n  - b\n\n  para under a\n", None),
            ["  • a", "     • b", "     para under a", ""]
        );
        assert_eq!(
            drawn_rows("> - q\n>   - qi\n", None),
            ["│ • q", "│   • qi", ""]
        );
    }

    /// A table of contents is the common nested list, and following one of
    /// its links is the point of interactive mode. The selected link's pointer
    /// belongs on the row the link is drawn on, not on the top-level item.
    #[test]
    fn a_selected_nested_link_points_at_its_own_row() {
        use crate::tui::interactive::{ElementId, LINK_OFFSET};

        let md = "- [Features](#features)\n  - [Interactive TUI](#interactive-tui)\n  - [CLI Mode](#cli-mode)\n";
        let blocks = crate::parser::content::parse_content(md, 0);
        let Some(ContentBlock::List { items, .. }) = blocks.first() else {
            panic!("expected a list, got {blocks:?}");
        };
        let link_idx = |label: &str| {
            items[0]
                .inline
                .iter()
                .position(|e| matches!(e, InlineElement::Link { text, .. } if text == label))
                .unwrap_or_else(|| panic!("no link {label:?}"))
        };
        let select = |label: &str| {
            Some(ElementId {
                block_idx: 0,
                sub_idx: Some(link_idx(label) + LINK_OFFSET),
            })
        };
        let pointed = |rows: Vec<String>| -> Vec<usize> {
            rows.iter()
                .enumerate()
                .filter(|(_, r)| r.contains('→'))
                .map(|(i, _)| i)
                .collect()
        };

        assert_eq!(pointed(drawn_rows(md, select("Features"))), [0]);
        assert_eq!(pointed(drawn_rows(md, select("Interactive TUI"))), [1]);
        assert_eq!(pointed(drawn_rows(md, select("CLI Mode"))), [2]);
    }
}

/// The content pane drawn the way a user sees it, through a test terminal,
/// for the behaviors that only exist once a section is laid out on screen.
#[cfg(test)]
mod screen_tests {
    use super::*;
    use crate::tui::terminal_compat::ColorMode;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn app_with(md: &str) -> App {
        App::new(
            crate::parser::parse_markdown(md),
            "t.md".into(),
            std::path::PathBuf::from("<stdin>"),
            crate::Config::default(),
            ColorMode::Rgb,
            false,
        )
    }

    /// Draw a frame and return the screen, one string per row.
    fn draw(app: &mut App, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn equations_reflow_as_a_unit_on_resize() {
        let mut app = app_with("# A\n\n$$abcdefghijklmnop = \\frac{1}{2}$$\n\n[Next](next.md)");
        for width in [100, 26, 100] {
            let screen = draw(&mut app, width, 18).join("\n");
            let expected = if width == 26 {
                "1/2"
            } else {
                "abcdefghijklmnop = ───"
            };
            assert!(
                screen.contains(expected) && screen.contains("Next"),
                "{screen}"
            );
        }
    }

    #[test]
    fn equations_switch_between_rendered_and_source_views() {
        let mut app = app_with(
            r"# Examples

Split <span>$</span>100 using $100/2$. The cost is $\$50$.

$`\sqrt{x_1 * x_2}`$

$$
\frac{1}{2} \leq \pi
$$

```math
E=mc^2
```

```text
$x^2$
```",
        );
        let screen = draw(&mut app, 110, 32).join("\n");
        for expected in [
            "Split $100 using 100/2. The cost is $50.",
            "√(x₁ * x₂)",
            "─── ≤ π",
            "E=mc²",
            "$x^2$",
        ] {
            assert!(screen.contains(expected), "missing {expected} in {screen}");
        }
        app.execute_action(Action::ToggleRawSource);
        let raw = draw(&mut app, 110, 32).join("\n");
        assert!(
            raw.contains(r"\frac{1}{2} \leq \pi") && raw.contains("```math"),
            "{raw}"
        );
        app.execute_action(Action::ToggleRawSource);
        assert!(draw(&mut app, 110, 32).join("\n").contains("E=mc²"));
    }

    #[test]
    fn inspectors_render_at_small_sizes_and_filter_to_empty() {
        let mut app = app_with(
            "# Start\n\n[link](#start)\n\n![cat](cat.png)\n\n- [ ] Task\n\n| Key | Cost |\n|---|---|\n| 你好 | 42 |\n\n```rust\nfn main() {}\n```",
        );
        for (cmd, label) in [
            ("code", "Code inspector"),
            ("table", "Table explorer"),
            ("gallery", "Image gallery"),
            ("tasks", "Task dashboard"),
            ("inspect", "Link inspector"),
            ("diff", "Diff viewer"),
            ("history", "Reading history"),
        ] {
            app.open_command_palette();
            app.apply_text_input_paste(cmd);
            app.execute_selected_command();
            let screen = draw(&mut app, 100, 28).join("\n");
            assert!(screen.contains(label), "{screen}");
            if cmd != "diff" {
                assert!(!app.command_palette.filtered.is_empty(), "{screen}");
            }
            for (w, h) in [(1, 1), (9, 6), (35, 12), (72, 18)] {
                draw(&mut app, w, h);
            }
            if cmd == "table" {
                app.execute_action(Action::EnterSearchMode);
            }
            app.apply_text_input_paste("nomatches");
            assert!(draw(&mut app, 90, 22).join("\n").contains("No matches"));
            app.close_command_palette();
        }
    }

    #[test]
    fn command_hint_tracks_the_selected_command_and_fits_a_short_terminal() {
        let mut app = app_with("# T");
        app.open_command_palette();
        for c in "open".chars() {
            app.apply_text_input_edit(crate::tui::app::TextInputEdit::Insert(c));
        }
        let wide = draw(&mut app, 108, 30).join("\n");
        assert!(wide.contains(":open   Normal  o"), "{wide}");
        let compact = draw(&mut app, 80, 20).join("\n");
        assert!(compact.contains("Browse and open"), "{compact}");
    }

    #[test]
    fn file_preview_is_only_requested_when_there_is_room() {
        let mut app = app_with("# T");
        app.mode = AppMode::FilePicker;
        app.file_picker.files.push("notes.md".into());
        app.file_picker.filtered_file_indices.push(0);
        app.file_picker.selected = Some(0);
        let wide = draw(&mut app, 100, 25).join("\n");
        assert!(wide.contains("Reading preview"), "{wide}");
        let narrow = draw(&mut app, 80, 24).join("\n");
        assert!(narrow.contains("notes.md") && !narrow.contains("Reading preview"));
        assert!(!app.file_picker.preview_visible);
    }

    #[test]
    fn search_marks_follow_matches_inside_one_wrapped_line() {
        let mut app = app_with(&format!("# T\n\nneedle {} needle", long_paragraph(600)));
        draw(&mut app, 80, 20);
        app.enter_doc_search();
        for c in "needle".chars() {
            app.apply_text_input_edit(crate::tui::app::TextInputEdit::Insert(c));
        }
        let first = draw(&mut app, 80, 20).join("\n");
        assert!(
            first.find('◆').unwrap() < first.find('•').unwrap(),
            "{first}"
        );
        app.next_doc_match();
        let last = draw(&mut app, 96, 24).join("\n");
        assert!(last.find('◆').unwrap() > last.find('•').unwrap(), "{last}");
    }

    fn wait_for_preview(app: &mut App) {
        let start = std::time::Instant::now();
        while app.tools.preview.is_none() {
            app.poll_tools();
            assert!(start.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }

    #[test]
    fn map_filters_and_reveals_the_right_duplicate_inside_a_fold() {
        let mut app = app_with("# Parent\n## Repeat\nfirst\n## Repeat\nsecond\n");
        app.collapse_all();
        app.open_command_palette();
        app.apply_text_input_paste("map");
        app.execute_selected_command();
        wait_for_preview(&mut app);
        app.apply_text_input_paste("repeat");
        app.command_palette_next();
        let screen = draw(&mut app, 80, 20).join("\n");
        assert!(screen.contains("2 / 3 headings"), "{screen}");
        app.execute_selected_command();
        assert_eq!(app.selected_heading_index(), Some(2));
        assert_eq!(app.mode, AppMode::Normal);
        assert!(draw(&mut app, 80, 20).join("\n").contains("second"));
    }

    #[test]
    fn live_query_recovers_from_a_parse_error_and_tracks_reloads() {
        let mut app = app_with("# One\n## Two\n");
        app.open_command_palette();
        app.apply_text_input_paste("query .h2 |");
        wait_for_preview(&mut app);
        assert!(draw(&mut app, 80, 20).join("\n").contains("error:"));
        app.apply_text_input_paste(" text");
        wait_for_preview(&mut app);
        let screen = draw(&mut app, 80, 20).join("\n");
        assert!(screen.contains("▸ Two"), "{screen}");
        app.document = crate::parser::parse_markdown("# One\n## New\n");
        app.document_revision += 1;
        app.poll_tools();
        assert!(app.tools.preview.is_none());
        wait_for_preview(&mut app);
        let screen = draw(&mut app, 80, 20).join("\n");
        assert!(screen.contains("▸ New"), "{screen}");
        app.close_command_palette();
        app.open_command_palette();
        app.apply_text_input_paste("q");
        assert_eq!(
            crate::tui::app::PALETTE_COMMANDS[app.command_palette.filtered[0]].name,
            "Quit"
        );
    }

    #[test]
    fn a_superseded_map_cannot_replace_query_results() {
        let mut app = app_with("# A\n# B\n");
        app.open_command_palette();
        app.apply_text_input_paste("map ");
        app.poll_tools();
        app.close_command_palette();
        app.open_command_palette();
        app.apply_text_input_paste("query .h | count");
        wait_for_preview(&mut app);
        let screen = draw(&mut app, 54, 14).join("\n");
        assert!(screen.contains("▸ 2"), "{screen}");
    }

    fn popup_app_with(md: &str) -> App {
        let mut config = crate::Config::default();
        config.ui.outline_popup = true;
        App::new(
            crate::parser::parse_markdown(md),
            "t.md".into(),
            std::path::PathBuf::from("<stdin>"),
            config,
            ColorMode::Rgb,
            false,
        )
    }

    /// Moving in the outline popup scrolls the whole document to the heading,
    /// with some of what comes before it above and its section highlighted;
    /// Enter keeps it there, highlighted for a moment longer.
    #[test]
    fn the_outline_popup_scrolls_to_a_heading_with_context_and_highlights_it() {
        let mut md = String::new();
        for section in ["Alpha", "Beta", "Gamma", "Delta", "Epsilon"] {
            md.push_str(&format!("# {section}\n\n"));
            for line in 0..20 {
                md.push_str(&format!("{section} line {line}\n\n"));
            }
        }
        let mut app = popup_app_with(&md);
        draw(&mut app, 80, 30);

        app.execute_action(Action::ToggleOutline);
        draw(&mut app, 80, 30);
        // The popup opens on the heading at the top of the screen
        assert_eq!(app.selected_heading_text(), Some("Alpha"));
        app.execute_action(Action::Next);
        app.execute_action(Action::Next);
        assert_eq!(app.selected_heading_text(), Some("Gamma"));
        draw(&mut app, 80, 30);
        // While choosing, the section behind the popup is highlighted, untimed
        let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
        terminal.draw(|frame| render(frame, &mut app)).unwrap();
        let preview: Vec<String> = (0..30)
            .map(|y| {
                (0..80)
                    .map(|x| terminal.backend().buffer()[(x, y)].symbol().to_string())
                    .collect()
            })
            .collect();
        let gamma = preview
            .iter()
            .position(|row| row.trim_start_matches('│').trim().starts_with("Gamma"))
            .expect("Gamma behind the popup");
        assert_eq!(
            terminal.backend().buffer()[(2, gamma as u16)].bg,
            app.theme.search_match_bg
        );
        assert_eq!(app.section_highlight_expires_in(), None);
        // The whole document, scrolled so Gamma sits a little below the top
        let row_of = |screen: &[String], text: &str| {
            screen
                .iter()
                .position(|row| row.trim_start_matches('│').trim().starts_with(text))
        };
        app.execute_action(Action::ToggleExpand);
        let screen = draw(&mut app, 80, 30);
        let gamma = row_of(&screen, "Gamma").expect("Gamma on screen");
        assert!(gamma > 3, "context above Gamma:\n{}", screen.join("\n"));
        assert!(
            screen[..gamma].iter().any(|row| row.contains("Beta line")),
            "Beta's text above Gamma:\n{}",
            screen.join("\n")
        );

        // Highlighted, in translucent yellow, for a moment
        assert!(app.section_highlight_expires_in().is_some());
        let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
        terminal.draw(|frame| render(frame, &mut app)).unwrap();
        let buffer = terminal.backend().buffer();
        let x = screen[gamma]
            .find("Gamma")
            .map(|b| screen[gamma][..b].chars().count())
            .unwrap();
        assert_eq!(
            buffer[(x as u16, gamma as u16)].bg,
            app.theme.search_match_bg
        );
    }

    /// The whole section is highlighted: its text and subsections, not what
    /// comes before it or the next heading at its level.
    #[test]
    fn the_outline_popup_highlights_the_whole_section() {
        let mut app =
            popup_app_with("# A\n\nbefore\n\n# B\n\nbody\n\n## B1\n\nsub\n\n# C\n\nafter\n");
        draw(&mut app, 80, 30);
        app.execute_action(Action::ToggleOutline);
        assert_eq!(app.selected_heading_text(), Some("A"));
        app.execute_action(Action::Next);
        assert_eq!(app.selected_heading_text(), Some("B"));
        draw(&mut app, 80, 30);
        app.execute_action(Action::ToggleExpand);
        let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
        terminal.draw(|frame| render(frame, &mut app)).unwrap();
        let buffer = terminal.backend().buffer();
        let tinted = |text: &str| {
            let y = (0..30u16)
                .find(|&y| {
                    let row: String = (0..80)
                        .map(|x| buffer[(x, y)].symbol().to_string())
                        .collect();
                    row.trim_start_matches('│').trim().starts_with(text)
                })
                .unwrap_or_else(|| panic!("{text} on screen"));
            buffer[(2, y)].bg == app.theme.search_match_bg
        };
        assert!(tinted("B") && tinted("body") && tinted("B1") && tinted("sub"));
        assert!(!tinted("before") && !tinted("C") && !tinted("after"));
    }

    /// Esc leaves no section highlighted.
    #[test]
    fn escaping_the_outline_popup_clears_the_highlight() {
        let mut app = popup_app_with("# A\n\na\n\n# B\n\nb\n");
        draw(&mut app, 80, 30);
        app.execute_action(Action::ToggleOutline);
        app.execute_action(Action::Next);
        draw(&mut app, 80, 30);
        assert!(app.section_highlight_rows().is_some());
        app.execute_action(Action::ExitMode);
        draw(&mut app, 80, 30);
        assert!(app.section_highlight_rows().is_none());
    }

    fn long_paragraph(words: usize) -> String {
        (0..words).map(|i| format!("word{i} ")).collect()
    }

    /// The selection was placed by counting a paragraph as one line, so a
    /// link below a paragraph that wraps onto many rows was thought to be
    /// on screen and never scrolled to.
    #[test]
    fn a_selection_below_a_wrapped_paragraph_is_scrolled_into_view() {
        let md = format!(
            "# T\n\n{}\n\n[target link](https://example.com)\n",
            long_paragraph(400)
        );
        let mut app = app_with(&md);
        draw(&mut app, 80, 20);
        app.enter_interactive_mode();
        app.scroll_to_interactive_element(app.content_viewport_height);
        let screen = draw(&mut app, 80, 20).join("\n");
        assert!(screen.contains("target link"), "{screen}");
        let resized = draw(&mut app, 52, 14);
        assert!(
            resized
                .iter()
                .any(|line| line.contains("target link") && line.contains('┃'))
        );
    }

    /// With frontmatter hidden, the index parsed the unfiltered section while
    /// the renderer drew the filtered one, so the pointer marked a different
    /// link from the one Enter followed.
    #[test]
    fn with_frontmatter_hidden_the_pointer_marks_the_selected_link() {
        let md = "---\ntitle: x\nother: y\n---\n\n[one](https://a.example)\n\n[two](https://b.example)\n";
        let mut app = app_with(md);
        draw(&mut app, 80, 20);
        app.enter_interactive_mode();
        let selected = match &app
            .interactive_state
            .current_element()
            .unwrap()
            .element_type
        {
            crate::tui::interactive::ElementType::Link { link, .. } => link.text.clone(),
            other => panic!("expected a link, got {other:?}"),
        };
        let screen = draw(&mut app, 80, 20);
        let pointed: Vec<_> = screen.iter().filter(|row| row.contains('▸')).collect();
        assert_eq!(pointed.len(), 1, "{screen:#?}");
        assert!(
            pointed[0].contains(&selected),
            "selected {selected:?}: {pointed:?}"
        );
    }

    /// A frame that changes nothing reuses the laid-out section instead of
    /// rendering and wrapping it again.
    #[test]
    fn an_unchanged_frame_reuses_the_layout() {
        let mut app = app_with(&format!("# T\n\n{}\n", long_paragraph(50)));
        draw(&mut app, 80, 20);
        let first = std::sync::Arc::clone(&app.content_view);
        app.content_scroll = 1;
        draw(&mut app, 80, 20);
        assert!(std::sync::Arc::ptr_eq(&first, &app.content_view));
        // A different width is a different layout.
        draw(&mut app, 60, 20);
        assert!(!std::sync::Arc::ptr_eq(&first, &app.content_view));
    }

    /// The scroll offset was a u16, so nothing past row 65,535 could be
    /// reached.
    #[test]
    fn content_past_row_65535_is_reachable() {
        let body: String = (0..70_000).map(|i| format!("row {i}\n")).collect();
        let mut app = app_with(&format!("# T\n\n```\n{body}```\n"));
        draw(&mut app, 80, 20);
        app.content_scroll = usize::MAX;
        let screen = draw(&mut app, 80, 20).join("\n");
        assert!(app.content_scroll > 65_535);
        assert!(screen.contains("row 69999"), "{screen}");
    }

    /// Frame cost on a large section, first frame and then a scroll. Run with
    /// `cargo test --release frame_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn frame_cost_on_a_large_document() {
        let mut md = String::from("# Big\n\n");
        for i in 0..3_500 {
            md.push_str(&format!(
                "Paragraph {i} with **bold**, `code` and a [link](https://x.example/{i}) and $x^2$.\n\n```rust\nfn f{i}() {{ let v = {i}; }}\n```\n\n"
            ));
        }
        let mut app = app_with(&md);
        let start = std::time::Instant::now();
        draw(&mut app, 120, 40);
        let first = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..20 {
            app.content_scroll += 1;
            draw(&mut app, 120, 40);
        }
        let scroll = start.elapsed() / 20;
        println!(
            "{} lines: first frame {first:?}, scroll frame {scroll:?}",
            md.lines().count()
        );
    }

    /// The palette drew every command in one paragraph, so on a small
    /// terminal the selection moved out of sight after a few steps.
    #[test]
    fn the_command_palette_keeps_its_selection_in_view() {
        let mut app = app_with("# T\n");
        app.open_command_palette();
        let count = app.command_palette.filtered.len();
        assert!(count > 10, "need more commands than fit: {count}");
        for _ in 1..count {
            app.command_palette_next();
        }
        let selected = &crate::tui::app::PALETTE_COMMANDS
            [app.command_palette.filtered[app.command_palette.selected]];
        let screen = draw(&mut app, 80, 24).join("\n");
        assert!(
            screen.contains(&format!("▶ {}", selected.name)),
            "{} not on screen:\n{screen}",
            selected.name
        );
    }

    /// The link picker scrolled by lines while it wrapped them, so with long
    /// links above it the selection was scrolled past.
    #[test]
    fn the_link_picker_keeps_a_selection_below_long_links_in_view() {
        let mut md = String::from("# T\n\n");
        for i in 0..20 {
            md.push_str(&format!(
                "[{} {i}](https://example.com/{i})\n\n",
                "a long link label that wraps ".repeat(8)
            ));
        }
        md.push_str("[last one](https://example.com/last)\n");
        let mut app = app_with(&md);
        draw(&mut app, 80, 24);
        app.enter_link_follow_mode();
        for _ in 0..20 {
            app.next_link();
        }
        // The selection marker is the popup's own; the content pane behind
        // it can show the same text.
        let screen = draw(&mut app, 80, 24);
        assert!(
            screen
                .iter()
                .any(|row| row.contains('▶') && row.contains("last one")),
            "{screen:#?}"
        );
    }

    /// Rows were reserved for every image and diagram, drawn or not. A
    /// paragraph that was only a badge left thirteen blank rows, and with
    /// no pictures a mermaid block was a header over a hundred more, its
    /// source nowhere to be read.
    #[test]
    fn a_picture_that_is_not_drawn_takes_no_rows_and_is_named() {
        let mut app = app_with(
            "# A\n\n![build status](missing-badge.svg)\n\nafter the badge\n\n\
             text ![inline](missing.png) more\n\n```mermaid\ngraph TD\n  A --> B\n```\n",
        );
        let screen = draw(&mut app, 80, 24);
        let row = |text: &str| {
            screen
                .iter()
                .position(|row| row.contains(text))
                .unwrap_or_else(|| panic!("{text:?} is not on screen:\n{}", screen.join("\n")))
        };
        assert_eq!(row("after the badge"), row("build status") + 2);
        assert_eq!(row("inline"), row("after the badge") + 2);
        assert_eq!(row("```mermaid"), row("inline") + 2);
        assert_eq!(row("graph TD"), row("```mermaid") + 1);
    }

    /// The matches were found once, as the query was typed. After the
    /// selection moved to another heading, `n` went to where a match had
    /// been in the section before, and the count was that section's.
    #[test]
    fn a_search_follows_the_section_on_screen() {
        let mut app =
            app_with("# A\n\nneedle one\n\nneedle two\n\n# B\n\nplain\n\nplain\n\nneedle\n");
        draw(&mut app, 80, 24);
        let _ = app.execute_action(Action::EnterDocSearch);
        app.doc_search.query = "needle".to_string();
        app.update_doc_search_matches();
        let _ = app.execute_action(Action::ConfirmAction);
        assert_eq!(app.doc_search.matches.len(), 2);

        // Another heading, as a click on the outline or the wheel over it
        // selects one.
        app.outline_step(true);
        assert_eq!(app.selected_heading_text(), Some("B"));
        let screen = draw(&mut app, 80, 24);
        assert_eq!(app.doc_search.matches.len(), 1);
        assert_eq!(app.doc_search.current_idx, Some(0));
        assert!(screen.iter().any(|row| row.contains("1/1")), "{screen:#?}");
        // The one match is on the fifth line of B's text, not where A's were.
        assert_eq!(app.doc_search.matches[0].line, 4);
    }

    /// In a terminal too narrow for the outline, the keys still moved
    /// through it, unseen, changing section where the text should scroll.
    #[test]
    fn a_terminal_too_narrow_for_the_outline_gives_the_keys_to_the_text() {
        let body: String = (0..40).map(|i| format!("line {i}\n\n")).collect();
        let mut app = app_with(&format!("# A\n\n{body}# B\n"));
        assert_eq!(app.focus, Focus::Outline);
        draw(&mut app, 50, 20);
        assert_eq!(app.focus, Focus::Content);
        let _ = app.execute_action(Action::Next);
        assert_eq!(app.selected_heading_text(), Some("A"));
        assert_eq!(app.content_scroll, 1);
    }

    #[test]
    fn a_long_cell_is_edited_where_its_end_is() {
        let mut app = app_with("# T\n\n| Description | Owner |\n|---|---|\n| original | Ada |\n");
        draw(&mut app, 80, 24);
        app.enter_interactive_mode();
        app.execute_action(Action::InteractiveActivate);
        app.execute_action(Action::InteractiveNext);
        app.execute_action(Action::InteractiveActivate);
        assert_eq!(app.mode, AppMode::CellEdit);
        app.apply_text_input_paste(&format!("{} the end", "start of a long cell ".repeat(6)));
        let screen = draw(&mut app, 80, 24);
        let row = screen
            .iter()
            .find(|row| row.contains("the end"))
            .unwrap_or_else(|| panic!("the end of the cell is not shown:\n{}", screen.join("\n")));
        assert!(row.contains('…') && row.contains("Ada"), "{row}");

        assert_eq!(util::tail_with_ellipsis("short", 10), "short");
        assert_eq!(util::tail_with_ellipsis("0123456789", 5), "…6789");
        assert_eq!(util::tail_with_ellipsis("日本語日本語", 5), "…本語");
    }

    #[test]
    fn gallery_formulas_match_with_either_latex_setting() {
        let gallery = include_str!("../../../tests/docs/test_math.md");
        let section = |title: &str, legacy: bool| {
            let body = gallery.split("## ").find(|s| s.starts_with(title)).unwrap();
            // A display equation elsewhere activates the legacy document filter.
            let md = format!("# {body}\n\n$$x^2$$");
            let mut config = crate::Config::default();
            config.content.hide_latex = legacy;
            App::new(
                crate::parser::parse_markdown(&md),
                "t.md".into(),
                std::path::PathBuf::from("<stdin>"),
                config,
                ColorMode::Rgb,
                false,
            )
        };
        for legacy in [false, true] {
            let mut app = section("GitHub syntax", legacy);
            let screen = draw(&mut app, 120, 32).join("\n");
            assert_eq!(screen.matches("√(3x-1)+(1+x)²").count(), 2, "{screen}");
            let title = screen.lines().find(|row| row.contains("Cauchy")).unwrap();
            assert!(!title.contains('\\'), "{title}");
            let mut app = section("Table cells", legacy);
            assert_eq!(app.latex_filter_active(), legacy);
            draw(&mut app, 110, 28);
            app.open_inline_table(app.content_view.tables[0].1);
            let screen = draw(&mut app, 110, 28);
            assert!(
                screen
                    .iter()
                    .any(|row| row.contains("Hypotenuse") && row.contains("√(a²+b²)")),
                "{screen:#?}"
            );
        }
    }

    #[test]
    fn cell_edits_keep_the_explorer_and_track_the_sorted_source() {
        use crate::tui::app::TextInputEdit;
        for inline in [true, false] {
            let mut app = app_with(
                "# T\n\n| Person | Points |\n|---|---|\n| Amy | 10 |\n| Ali | 4 |\n| Bob | 8 |\n",
            );
            draw(&mut app, 100, 28);
            if inline {
                app.open_inline_table(app.content_view.tables[0].1);
            } else {
                app.open_command_palette();
                app.apply_text_input_paste("table");
                app.execute_selected_command();
            }
            app.execute_action(Action::EnterSearchMode);
            app.apply_text_input_paste("A");
            app.execute_action(Action::ConfirmAction);
            app.tools.inspector.column = 1;
            app.command_palette_autocomplete();
            assert_eq!(app.command_palette.filtered, [1, 0]);
            app.execute_action(Action::ConfirmAction);
            app.poll_tools();
            assert!(app.editing_explorer());
            app.apply_text_input_edit(TextInputEdit::Clear);
            app.apply_text_input_paste("3");
            let screen = draw(&mut app, 100, 28);
            assert!(
                screen.iter().any(|r| r.contains("Amy") && r.contains('3')),
                "{screen:#?}"
            );
            assert!(!screen.iter().any(|r| r.contains("Edit cell")));
            assert_eq!(screen.iter().any(|r| r.contains("Table explorer")), !inline);
            app.execute_action(Action::ConfirmAction);
            app.poll_tools();
            assert_eq!(app.mode, AppMode::CommandPalette);
            assert_eq!(app.tools.inspector.inline, inline);
            assert_eq!(app.command_palette.query, "A");
            assert_eq!(app.command_palette.filtered, [0, 1]);
            assert_eq!(app.command_palette.selected, 0);
            assert_eq!(app.tools.inspector.rows[0][1], "3");
            assert!(app.document.content.contains("| Amy | 3 |"));
            app.execute_action(Action::ConfirmAction);
            app.apply_text_input_paste("99");
            app.execute_action(Action::CancelAction);
            assert_eq!(app.mode, AppMode::CommandPalette);
            assert_eq!(app.pending_edits.len(), 1);
            assert_eq!(app.tools.inspector.rows[0][1], "3");
            app.tools.inspector.column = 0;
            app.execute_action(Action::ConfirmAction);
            app.apply_text_input_edit(TextInputEdit::Clear);
            app.apply_text_input_paste("Zoe");
            app.execute_action(Action::ConfirmAction);
            assert_eq!(app.command_palette.filtered, [1]);
            assert_eq!(app.command_palette.selected, 0);
        }
    }

    /// In a table taller than the screen the cursor walked off the bottom:
    /// the view followed the table as a whole, which is its top.
    #[test]
    fn the_view_follows_the_cursor_down_a_tall_table() {
        let rows: String = (0..60).map(|i| format!("| row {i} | x |\n")).collect();
        let mut app = app_with(&format!("# T\n\n| a | b |\n|---|---|\n{rows}"));
        draw(&mut app, 80, 24);
        app.enter_interactive_mode();
        let _ = app.execute_action(Action::InteractiveActivate);
        assert!(app.table_open());
        for _ in 0..40 {
            let _ = app.execute_action(Action::InteractiveNext);
        }
        let screen = draw(&mut app, 80, 24);
        assert_eq!(app.command_palette.selected, 40);
        assert!(
            screen
                .iter()
                .any(|row| row.contains("›") && row.contains("row 40")),
            "{screen:#?}"
        );
    }

    /// Help scrolled by unwrapped lines and paged by the content pane's
    /// height, so it could stop before its last rows or run past them.
    #[test]
    fn help_scrolls_exactly_to_its_last_row() {
        let mut app = app_with("# T\n");
        app.toggle_help();
        draw(&mut app, 80, 24);
        for _ in 0..1000 {
            app.scroll_help_down();
        }
        let max = app.help_max_scroll;
        assert!(max > 0 && max < u16::MAX, "{max}");
        assert_eq!(app.help_scroll, max);
        // At the end, the last row is drawn and nothing after it is blank.
        let screen = draw(&mut app, 80, 24);
        let popup_bottom = screen
            .iter()
            .rposition(|row| row.contains('└') || row.contains('╰'))
            .unwrap();
        assert!(
            !screen[popup_bottom - 1]
                .trim_matches(|c| c == ' ' || c == '│' || c == '┃')
                .is_empty(),
            "the popup ends in blank rows:\n{}",
            screen.join("\n")
        );
    }

    /// Search matched a plain-text conversion of the source and scrolled to
    /// that line's number, so a match late in a wrapped paragraph stayed off
    /// screen.
    #[test]
    fn search_scrolls_to_the_row_a_match_is_drawn_on() {
        let md = format!("# T\n\n{} needle\n", long_paragraph(400));
        let mut app = app_with(&md);
        draw(&mut app, 80, 20);
        app.enter_doc_search();
        for c in "needle".chars() {
            app.apply_text_input_edit(crate::tui::app::TextInputEdit::Insert(c));
        }
        let screen = draw(&mut app, 80, 20).join("\n");
        assert_eq!(app.doc_search.matches.len(), 1);
        assert!(screen.contains("needle"), "{screen}");
    }
}
